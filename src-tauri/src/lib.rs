pub mod clients;
pub mod config;
pub mod platform_win;
pub mod python_bridge;

use clients::exporter::{self, BinToolsWatchHandle, ExporterEvent};
use clients::launcher::{self, LauncherEvent};
use clients::psp::{self, PspEvent};
use clients::qagm::{self, ComplexPreset, QagmSettings, TeleportMap, TeleportPoint};
use clients::skill_test::{self, SkillTestEvent};
use clients::submit::{self, SubmitEvent};
use clients::tapd::{self, TapdCache, TapdConfig, TapdItem};
use clients::unity_mcp;
use clients::updater;
use config::{AppConfig, APP_VERSION};
use platform_win::{LingshuToolDef, LINGSHU_TOOLS};
use python_bridge::CancelHandle;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{mpsc, Mutex};
use std::thread;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

pub struct SharedState {
    pub cfg: Mutex<AppConfig>,
    pub exporter_cancel: CancelHandle,
    pub exporter_watch: BinToolsWatchHandle,
    pub submit_cancel: CancelHandle,
    pub psp_cancel: CancelHandle,
    pub launcher_cancel: CancelHandle,
    pub skill_test_cancel: CancelHandle,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            cfg: Mutex::new(AppConfig::load()),
            exporter_cancel: CancelHandle::new(),
            exporter_watch: BinToolsWatchHandle::default(),
            submit_cancel: CancelHandle::new(),
            psp_cancel: CancelHandle::new(),
            launcher_cancel: CancelHandle::new(),
            skill_test_cancel: CancelHandle::new(),
        }
    }
}

fn snap_cfg(state: &State<'_, SharedState>) -> AppConfig {
    state.cfg.lock().map(|g| g.clone()).unwrap_or_default()
}

// ── Config & Platform Commands ────────────────────────────────

#[derive(Serialize)]
struct AppMeta {
    version: String,
    config_path: String,
    app_data_dir: String,
    workspace_root: String,
    unity_project_dir: String,
    config: AppConfig,
}

#[tauri::command]
fn get_app_meta(state: State<'_, SharedState>) -> AppMeta {
    let cfg = snap_cfg(&state);
    AppMeta {
        version: APP_VERSION.to_string(),
        config_path: AppConfig::config_path().to_string_lossy().to_string(),
        app_data_dir: AppConfig::app_data_dir().to_string_lossy().to_string(),
        workspace_root: cfg.workspace_root(),
        unity_project_dir: cfg.unity_project_dir(),
        config: cfg,
    }
}

fn apply_window_theme(app: &AppHandle, dark_mode: bool) {
    let theme = if dark_mode {
        tauri::Theme::Dark
    } else {
        tauri::Theme::Light
    };
    for (_, win) in app.webview_windows() {
        let _ = win.set_theme(Some(theme));
    }
}

#[tauri::command]
fn save_app_config(app: AppHandle, state: State<'_, SharedState>, cfg: AppConfig) -> Result<AppMeta, String> {
    cfg.save()?;
    if let Ok(mut g) = state.cfg.lock() {
        *g = cfg.clone();
    }
    apply_window_theme(&app, cfg.dark_mode);
    let _ = app.emit("app://theme", cfg.dark_mode);
    Ok(AppMeta {
        version: APP_VERSION.to_string(),
        config_path: AppConfig::config_path().to_string_lossy().to_string(),
        app_data_dir: AppConfig::app_data_dir().to_string_lossy().to_string(),
        workspace_root: cfg.workspace_root(),
        unity_project_dir: cfg.unity_project_dir(),
        config: cfg,
    })
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    platform_win::reveal_in_explorer(&path)
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    platform_win::open_external(&url)
}

#[tauri::command]
async fn list_unity_procs() -> Result<Vec<platform_win::UnityProcessInfo>, String> {
    tauri::async_runtime::spawn_blocking(platform_win::list_unity_processes)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn kill_unity_proc(pid: u32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || platform_win::kill_process(pid))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn launch_unity(state: State<'_, SharedState>) -> Result<String, String> {
    let cfg = snap_cfg(&state);
    tauri::async_runtime::spawn_blocking(move || {
        platform_win::launch_unity_editor(&cfg.unity_project_dir(), &cfg.unity_editor_binary)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clean_unity_temp_cmd(state: State<'_, SharedState>) -> Result<String, String> {
    let cfg = snap_cfg(&state);
    tauri::async_runtime::spawn_blocking(move || platform_win::clean_unity_temp(&cfg.unity_project_dir()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn detect_unity_bin(state: State<'_, SharedState>) -> Option<String> {
    let cfg = snap_cfg(&state);
    platform_win::detect_unity_editor_binary(&cfg.unity_project_dir())
}

#[derive(Serialize)]
struct LingshuToolStatus {
    title: String,
    subtitle: String,
    exe_name: String,
    path: String,
    exists: bool,
}

#[tauri::command]
fn list_lingshu_tools(state: State<'_, SharedState>) -> Vec<LingshuToolStatus> {
    let ws = snap_cfg(&state).workspace_root();
    LINGSHU_TOOLS
        .iter()
        .map(|t| {
            let p = platform_win::lingshu_tool_path(&ws, t);
            LingshuToolStatus {
                title: t.title.to_string(),
                subtitle: t.subtitle.to_string(),
                exe_name: t.exe_name.to_string(),
                exists: !ws.is_empty() && p.is_file(),
                path: p.to_string_lossy().to_string(),
            }
        })
        .collect()
}

#[tauri::command]
fn launch_lingshu_tool_cmd(state: State<'_, SharedState>, exe_name: String) -> Result<String, String> {
    let ws = snap_cfg(&state).workspace_root();
    let tool: &LingshuToolDef = LINGSHU_TOOLS
        .iter()
        .find(|t| t.exe_name.eq_ignore_ascii_case(&exe_name))
        .ok_or_else(|| format!("未知工具: {exe_name}"))?;
    platform_win::launch_lingshu_tool(&ws, tool)
}

// ── Updater ───────────────────────────────────────────────────

#[tauri::command]
async fn check_update(state: State<'_, SharedState>) -> Result<Option<updater::ReleaseInfo>, String> {
    let cfg = snap_cfg(&state);
    tauri::async_runtime::spawn_blocking(move || updater::check_latest_release(&cfg.github_repo, &cfg.github_token))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn download_update(url: String, asset_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = updater::download_release_zip(&url, &asset_name)?;
        let s = p.to_string_lossy().to_string();
        let _ = platform_win::reveal_in_explorer(&s);
        Ok(s)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ── Unity MCP ─────────────────────────────────────────────────

#[tauri::command]
async fn unity_mcp_status(state: State<'_, SharedState>) -> Result<unity_mcp::UnityMcpStatus, String> {
    let cfg = snap_cfg(&state);
    tauri::async_runtime::spawn_blocking(move || unity_mcp::fetch_status(&cfg))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn unity_mcp_ensure(
    state: State<'_, SharedState>,
    targets: Vec<String>,
    open_unity: bool,
) -> Result<unity_mcp::UnityMcpStatus, String> {
    let cfg = snap_cfg(&state);
    tauri::async_runtime::spawn_blocking(move || unity_mcp::ensure(&cfg, &targets, open_unity))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn unity_mcp_deploy(state: State<'_, SharedState>, targets: Vec<String>) -> Result<String, String> {
    let cfg = snap_cfg(&state);
    tauri::async_runtime::spawn_blocking(move || unity_mcp::deploy(&cfg, &targets))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn unity_mcp_stop(state: State<'_, SharedState>) -> Result<String, String> {
    let cfg = snap_cfg(&state);
    tauri::async_runtime::spawn_blocking(move || unity_mcp::stop(&cfg))
        .await
        .map_err(|e| e.to_string())?
}

// ── Exporter ──────────────────────────────────────────────────

fn forward_exporter_events(app: AppHandle, rx: mpsc::Receiver<ExporterEvent>) {
    thread::spawn(move || {
        while let Ok(ev) = rx.recv() {
            let payload = match ev {
                ExporterEvent::ScanDone(Ok(v)) => json!({"type": "scan", "ok": true, "data": v}),
                ExporterEvent::ScanDone(Err(e)) => json!({"type": "scan", "ok": false, "error": e}),
                ExporterEvent::Log(l) => json!({"type": "log", "line": l}),
                ExporterEvent::PipelineDone(Ok(v)) => json!({"type": "pipeline_done", "ok": true, "data": v}),
                ExporterEvent::PipelineDone(Err(e)) => json!({"type": "pipeline_done", "ok": false, "error": e}),
                ExporterEvent::BinToolsDone(Ok(v)) => json!({"type": "bintools_done", "ok": true, "data": v}),
                ExporterEvent::BinToolsDone(Err(e)) => json!({"type": "bintools_done", "ok": false, "error": e}),
                ExporterEvent::WatchState(s) => json!({"type": "watch_state", "state": s}),
                ExporterEvent::WatchLog(l) => json!({"type": "log", "line": l}),
                ExporterEvent::WatchDiags(d) => json!({"type": "watch_diags", "diags": d}),
            };
            let _ = app.emit("exporter://event", payload);
        }
    });
}

#[tauri::command]
fn exporter_scan(app: AppHandle, state: State<'_, SharedState>) {
    let (tx, rx) = mpsc::channel();
    forward_exporter_events(app, rx);
    exporter::spawn_scan(snap_cfg(&state), tx);
}

#[tauri::command]
fn exporter_run_pipeline(
    app: AppHandle,
    state: State<'_, SharedState>,
    tables: BTreeMap<String, Vec<String>>,
    skip_bintools: bool,
    checkout_cl: Option<String>,
    cl_desc: String,
    ignore_stale: bool,
) {
    let (tx, rx) = mpsc::channel();
    forward_exporter_events(app, rx);
    exporter::spawn_pipeline(
        snap_cfg(&state),
        tables,
        skip_bintools,
        checkout_cl,
        cl_desc,
        ignore_stale,
        state.exporter_cancel.clone(),
        tx,
    );
}

#[tauri::command]
fn exporter_run_bintools(app: AppHandle, state: State<'_, SharedState>, server_mode: bool) {
    let (tx, rx) = mpsc::channel();
    forward_exporter_events(app, rx);
    exporter::spawn_bintools_only(snap_cfg(&state), server_mode, state.exporter_cancel.clone(), tx);
}

#[tauri::command]
fn exporter_cancel(state: State<'_, SharedState>) {
    state.exporter_cancel.cancel(false);
}

#[tauri::command]
fn exporter_watch_start(app: AppHandle, state: State<'_, SharedState>, bincmd_exe: String) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    forward_exporter_events(app, rx);
    state.exporter_watch.start(bincmd_exe, tx)
}

#[tauri::command]
fn exporter_watch_trigger(state: State<'_, SharedState>) {
    state.exporter_watch.trigger_run();
}

#[tauri::command]
fn exporter_watch_stop(state: State<'_, SharedState>) {
    state.exporter_watch.stop();
}

// ── SubmitTool ────────────────────────────────────────────────

fn forward_submit_events(app: AppHandle, rx: mpsc::Receiver<SubmitEvent>) {
    thread::spawn(move || {
        while let Ok(ev) = rx.recv() {
            let payload = match ev {
                SubmitEvent::InfoDone(Ok(v)) => json!({"type": "info", "ok": true, "data": v}),
                SubmitEvent::InfoDone(Err(e)) => json!({"type": "info", "ok": false, "error": e}),
                SubmitEvent::ClsDone(Ok(v)) => json!({"type": "cls", "ok": true, "data": v}),
                SubmitEvent::ClsDone(Err(e)) => json!({"type": "cls", "ok": false, "error": e}),
                SubmitEvent::DetailDone(Ok(v)) => json!({"type": "detail", "ok": true, "data": v}),
                SubmitEvent::DetailDone(Err(e)) => json!({"type": "detail", "ok": false, "error": e}),
                SubmitEvent::ActionDone(lbl, Ok(v)) => json!({"type": "action", "label": lbl, "ok": true, "data": v}),
                SubmitEvent::ActionDone(lbl, Err(e)) => json!({"type": "action", "label": lbl, "ok": false, "error": e}),
                SubmitEvent::ReconcilePreviewDone(Ok(v)) => json!({"type": "reconcile_preview", "ok": true, "data": v}),
                SubmitEvent::ReconcilePreviewDone(Err(e)) => json!({"type": "reconcile_preview", "ok": false, "error": e}),
                SubmitEvent::StreamLog(l) => json!({"type": "log", "line": l}),
                SubmitEvent::StreamPhase(p, c) => json!({"type": "phase", "phase": p, "can_cancel": c}),
                SubmitEvent::StreamQueue(tot, pos) => json!({"type": "queue", "total": tot, "position": pos}),
                SubmitEvent::StreamChecks(c, s) => json!({"type": "checks", "checks": c, "submits": s}),
                SubmitEvent::StreamSyncConflicts(list, cnt) => json!({"type": "sync_conflicts", "conflicts": list, "updated_count": cnt}),
                SubmitEvent::StreamDone(Ok(v)) => json!({"type": "stream_done", "ok": true, "data": v}),
                SubmitEvent::StreamDone(Err(e)) => json!({"type": "stream_done", "ok": false, "error": e}),
            };
            let _ = app.emit("submit://event", payload);
        }
    });
}

#[tauri::command]
fn submit_refresh(app: AppHandle, state: State<'_, SharedState>) {
    let (tx, rx) = mpsc::channel();
    forward_submit_events(app, rx);
    let cfg = snap_cfg(&state);
    submit::spawn_info(cfg.clone(), tx.clone());
    submit::spawn_list_cls(cfg, tx);
}

#[tauri::command]
fn submit_cl_detail(app: AppHandle, state: State<'_, SharedState>, cl: String) {
    let (tx, rx) = mpsc::channel();
    forward_submit_events(app, rx);
    submit::spawn_cl_detail(snap_cfg(&state), cl, tx);
}

#[tauri::command]
fn submit_simple_action(app: AppHandle, state: State<'_, SharedState>, label: String, args: Vec<String>) {
    let (tx, rx) = mpsc::channel();
    forward_submit_events(app, rx);
    let leaked: &'static str = Box::leak(label.into_boxed_str());
    submit::spawn_simple_action(snap_cfg(&state), leaked, args, tx);
}

#[tauri::command]
fn submit_files_action(
    app: AppHandle,
    state: State<'_, SharedState>,
    label: String,
    args: Vec<String>,
    payload: Value,
) {
    let (tx, rx) = mpsc::channel();
    forward_submit_events(app, rx);
    let leaked: &'static str = Box::leak(label.into_boxed_str());
    submit::spawn_files_action(snap_cfg(&state), leaked, args, payload, tx);
}

#[tauri::command]
fn submit_reconcile_preview(app: AppHandle, state: State<'_, SharedState>, preset: String) {
    let (tx, rx) = mpsc::channel();
    forward_submit_events(app, rx);
    submit::spawn_reconcile_preview(snap_cfg(&state), preset, tx);
}

#[tauri::command]
fn submit_stream_op(app: AppHandle, state: State<'_, SharedState>, args: Vec<String>) {
    let (tx, rx) = mpsc::channel();
    forward_submit_events(app, rx);
    submit::spawn_stream_op(snap_cfg(&state), args, state.submit_cancel.clone(), tx);
}

#[tauri::command]
fn submit_files_stream_op(
    app: AppHandle,
    state: State<'_, SharedState>,
    args: Vec<String>,
    payload: Value,
) {
    let (tx, rx) = mpsc::channel();
    forward_submit_events(app, rx);
    submit::spawn_files_stream_op(snap_cfg(&state), args, payload, state.submit_cancel.clone(), tx);
}

#[tauri::command]
fn submit_cancel(app: AppHandle, state: State<'_, SharedState>, graceful: bool) {
    if !state.submit_cancel.cancel(graceful) {
        let _ = app.emit(
            "submit://event",
            json!({"type": "stream_done", "ok": false, "error": "任务已取消或后台进程已退出"}),
        );
    }
}

// ── TAPD + Floating Widget Window ─────────────────────────────

#[derive(Serialize)]
struct TapdStatePayload {
    config: TapdConfig,
    cache: TapdCache,
    authorized: bool,
}

#[tauri::command]
fn tapd_load() -> TapdStatePayload {
    let config = tapd::load_config();
    let cache = tapd::load_cache();
    let authorized = config.mcp.as_ref().map(|m| !m.access_token.is_empty()).unwrap_or(false);
    TapdStatePayload { config, cache, authorized }
}

#[tauri::command]
fn tapd_save_config(mut config: TapdConfig) -> TapdConfig {
    // Preserve existing token if caller omitted mcp
    if config.mcp.is_none() {
        config.mcp = tapd::load_config().mcp;
    }
    tapd::save_config(&config);
    config
}

#[tauri::command]
async fn tapd_authorize(app: AppHandle) -> Result<TapdStatePayload, String> {
    let payload = tauri::async_runtime::spawn_blocking(|| {
        let mut cfg = tapd::load_config();
        tapd::authorize_oauth_flow(&mut cfg)?;
        let cache = tapd::fetch_all_workitems(&mut cfg)?;
        let authorized = cfg.mcp.as_ref().map(|m| !m.access_token.is_empty()).unwrap_or(false);
        Ok::<_, String>(TapdStatePayload { config: cfg, cache, authorized })
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("tapd://updated", ());
    Ok(payload)
}

#[tauri::command]
async fn tapd_sync(app: AppHandle) -> Result<TapdStatePayload, String> {
    let payload = tauri::async_runtime::spawn_blocking(|| {
        let mut cfg = tapd::load_config();
        let cache = tapd::fetch_all_workitems(&mut cfg)?;
        let authorized = cfg.mcp.as_ref().map(|m| !m.access_token.is_empty()).unwrap_or(false);
        Ok::<_, String>(TapdStatePayload { config: cfg, cache, authorized })
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("tapd://updated", ());
    Ok(payload)
}

#[tauri::command]
async fn tapd_detect_profile(app: AppHandle) -> Result<TapdStatePayload, String> {
    let payload = tauri::async_runtime::spawn_blocking(|| {
        let mut cfg = tapd::load_config();
        tapd::detect_user_profile(&mut cfg)?;
        let cache = tapd::fetch_all_workitems(&mut cfg)?;
        let authorized = cfg.mcp.as_ref().map(|m| !m.access_token.is_empty()).unwrap_or(false);
        Ok::<_, String>(TapdStatePayload { config: cfg, cache, authorized })
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("tapd://updated", ());
    Ok(payload)
}

#[tauri::command]
async fn tapd_transition(app: AppHandle, item: TapdItem) -> Result<String, String> {
    let new_st = tauri::async_runtime::spawn_blocking(move || {
        let mut cfg = tapd::load_config();
        let st = tapd::transition_item_status(&mut cfg, &item)?;
        let mut cache = tapd::load_cache();
        if let Some(found) = cache.items.iter_mut().find(|x| x.id == item.id) {
            found.status = st.clone();
        }
        tapd::save_cache(&cache);
        Ok::<_, String>(st)
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("tapd://updated", ());
    Ok(new_st)
}

#[tauri::command]
fn tapd_format_p4(item: TapdItem, workspace_id: String) -> String {
    tapd::format_p4_commit_text(&item, &workspace_id)
}

/// Compute physical-pixel `(x, y)` to anchor a secondary window to the right of the main window
/// while staying strictly on the same monitor (supports multi-monitor & negative coordinates).
fn compute_side_widget_position(
    main_pos: (i32, i32),
    main_size: (i32, i32),
    widget_size: (i32, i32),
    gap_px: i32,
    monitor_bounds: Option<(i32, i32, i32, i32)>,
) -> (i32, i32) {
    let mut x = main_pos.0 + main_size.0 + gap_px;
    let mut y = main_pos.1;

    if let Some((mon_x, mon_y, mon_w, mon_h)) = monitor_bounds {
        let mon_right = mon_x + mon_w;
        let mon_bottom = mon_y + mon_h;
        if x + widget_size.0 > mon_right {
            let left_cand = main_pos.0 - widget_size.0 - gap_px;
            if left_cand >= mon_x {
                x = left_cand;
            } else {
                x = (mon_right - widget_size.0 - gap_px).max(mon_x);
            }
        }
        let max_y = (mon_bottom - widget_size.1).max(mon_y);
        y = y.clamp(mon_y, max_y);
    }
    (x, y)
}

#[tauri::command]
async fn tapd_toggle_widget(app: AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("tapd_widget") {
        let _ = win.close();
        return Ok(false);
    }
    let cfg = tapd::load_config();
    let logical_w = 400.0;
    let logical_h = if cfg.collapsed { 56.0 } else { 480.0 };

    let mut target_phys: Option<(i32, i32, f64)> = None;
    if let Some(main_win) = app.get_webview_window("main") {
        if let (Ok(pos), Ok(size)) = (main_win.outer_position(), main_win.outer_size()) {
            let scale = main_win.scale_factor().unwrap_or(1.0).max(0.5);
            let mon_bounds = main_win.current_monitor().ok().flatten().map(|m| {
                let mp = m.position();
                let ms = m.size();
                (mp.x, mp.y, ms.width as i32, ms.height as i32)
            });
            let w_px = (logical_w * scale).round() as i32;
            let h_px = (logical_h * scale).round() as i32;
            let gap_px = (12.0 * scale).round() as i32;
            let (tx, ty) = compute_side_widget_position(
                (pos.x, pos.y),
                (size.width as i32, size.height as i32),
                (w_px, h_px),
                gap_px,
                mon_bounds,
            );
            target_phys = Some((tx, ty, scale));
        }
    }

    let mut builder = WebviewWindowBuilder::new(&app, "tapd_widget", WebviewUrl::App("index.html?widget=tapd".into()))
        .title("TAPD 置顶浮窗")
        .inner_size(logical_w, logical_h)
        .min_inner_size(340.0, 52.0)
        .always_on_top(cfg.always_on_top)
        .decorations(false)
        .resizable(true);

    if let Some((tx, ty, scale)) = target_phys {
        builder = builder.position(tx as f64 / scale, ty as f64 / scale);
    }

    let win = builder
        .build()
        .map_err(|e| format!("创建 TAPD 置顶浮窗失败: {e}"))?;

    if let Some(st) = app.try_state::<SharedState>() {
        let dark = st.cfg.lock().map(|g| g.dark_mode).unwrap_or(false);
        let _ = win.set_theme(Some(if dark { tauri::Theme::Dark } else { tauri::Theme::Light }));
    }

    if let Some((tx, ty, _)) = target_phys {
        let _ = win.set_position(tauri::PhysicalPosition::new(tx, ty));
    }
    Ok(true)
}

// ── QAGM ──────────────────────────────────────────────────────

#[derive(Serialize)]
struct QagmBootstrap {
    settings: QagmSettings,
    presets: Vec<ComplexPreset>,
    tp_maps: Vec<TeleportMap>,
    tp_points: Vec<TeleportPoint>,
    account_history: Vec<String>,
}

#[tauri::command]
fn qagm_bootstrap(state: State<'_, SharedState>) -> QagmBootstrap {
    let ws = snap_cfg(&state).workspace_root();
    qagm::seed_from_workspace_if_missing(&ws);
    QagmBootstrap {
        settings: qagm::load_settings(&ws),
        presets: qagm::load_json_vec("complex_presets.json"),
        tp_maps: qagm::load_json_vec("teleport_maps.json"),
        tp_points: qagm::load_json_vec("teleport_points.json"),
        account_history: qagm::load_json_vec("account_history.json"),
    }
}

#[tauri::command]
fn qagm_save_settings(settings: QagmSettings) {
    qagm::save_settings(&settings);
}

#[tauri::command]
fn qagm_save_presets(presets: Vec<ComplexPreset>, push_item: Option<ComplexPreset>, share_url: String) {
    qagm::save_json_vec("complex_presets.json", &presets);
    if let Some(item) = push_item {
        if !share_url.trim().is_empty() {
            thread::spawn(move || {
                let _ = qagm::share_save_preset(&share_url, &item);
            });
        }
    }
}

#[tauri::command]
fn qagm_save_points(points: Vec<TeleportPoint>, push_item: Option<TeleportPoint>, share_url: String) {
    qagm::save_json_vec("teleport_points.json", &points);
    if let Some(item) = push_item {
        if !share_url.trim().is_empty() {
            thread::spawn(move || {
                let _ = qagm::share_save_point(&share_url, &item);
            });
        }
    }
}

#[tauri::command]
fn qagm_save_accounts(accounts: Vec<String>) {
    qagm::save_json_vec("account_history.json", &accounts);
}

#[tauri::command]
fn qagm_import_txt_presets(path: String) -> Result<Vec<ComplexPreset>, String> {
    let txt = std::fs::read_to_string(&path).map_err(|e| format!("读取 TXT 失败: {e}"))?;
    Ok(qagm::parse_txt_presets(&txt))
}

#[tauri::command]
async fn qagm_discover(preferred_url: String) -> Result<(String, qagm::QagmStatus), String> {
    tauri::async_runtime::spawn_blocking(move || qagm::discover_bridge(&preferred_url))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_send_batch(base_url: String, raw: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let lines = qagm::parse_mixed_gm_lines(&raw);
        let mut logs = Vec::new();
        for (k, cmd) in lines {
            let ts = chrono::Local::now().format("%H:%M:%S");
            match qagm::send_gm(&base_url, &k, &cmd) {
                Ok(resp) => {
                    let tag = if resp.succeeded() { "OK" } else { "FAIL" };
                    let line = format!("[{ts}] [{k}] [{tag}] {cmd} // {}", resp.summary());
                    qagm::append_gm_log_file(&line);
                    logs.push(line);
                }
                Err(e) => {
                    let line = format!("[{ts}] [{k}] [FAIL] {cmd} // {e}");
                    qagm::append_gm_log_file(&line);
                    logs.push(line);
                    break;
                }
            }
        }
        Ok(logs)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_combat_state(base_url: String) -> Result<qagm::CombatState, String> {
    tauri::async_runtime::spawn_blocking(move || qagm::fetch_combat_state(&base_url))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_init_pos(base_url: String) -> Result<qagm::InitPosResponse, String> {
    tauri::async_runtime::spawn_blocking(move || qagm::fetch_init_pos(&base_url))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_npc_list(base_url: String, filter: String, self_rid: String) -> Result<Vec<qagm::NpcListItem>, String> {
    tauri::async_runtime::spawn_blocking(move || qagm::fetch_npc_list(&base_url, &filter, &self_rid))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_npc_detail(base_url: String, rid: String, attr_filter: String) -> Result<qagm::NpcDetail, String> {
    tauri::async_runtime::spawn_blocking(move || qagm::fetch_npc_detail(&base_url, &rid, &attr_filter))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_npc_set_attr(
    base_url: String,
    rid: String,
    attr: qagm::NpcAttrItem,
    new_val: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (k, cmd) = qagm::build_npc_setattr_command(&rid, &attr, &new_val);
        let resp = qagm::send_gm(&base_url, &k, &cmd)?;
        Ok(format!("[{k}] {cmd} // {}", resp.summary()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_entities(base_url: String) -> Result<Vec<qagm::EntityItem>, String> {
    tauri::async_runtime::spawn_blocking(move || qagm::fetch_entities(&base_url, 0.0))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_missions(base_url: String) -> Result<(qagm::MissionListResponse, qagm::CutsceneState), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let m = qagm::fetch_missions(&base_url, "")?;
        let cs = qagm::fetch_cutscene(&base_url).unwrap_or_default();
        Ok((m, cs))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_skip_cs(base_url: String) -> Result<qagm::GmResponse, String> {
    tauri::async_runtime::spawn_blocking(move || qagm::skip_cutscene(&base_url))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_fast_forward(base_url: String, seconds: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let resp = qagm::send_gm(&base_url, "server", &format!("fast_forward_by_seconds {}", seconds.trim()))?;
        thread::sleep(std::time::Duration::from_millis(800));
        let _ = qagm::resync_server_time(&base_url);
        Ok(format!("已快进 {seconds}s 并同步时间 ({})", resp.summary()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_monitor(base_url: String, enable: Option<bool>, since: Option<i64>) -> Result<qagm::MonitorResponse, String> {
    tauri::async_runtime::spawn_blocking(move || qagm::fetch_monitor(&base_url, enable, since))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_llm_verbs(base_url: String, after: i64) -> Result<qagm::LlmVerbsResponse, String> {
    tauri::async_runtime::spawn_blocking(move || qagm::fetch_llm_verbs(&base_url, after))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn qagm_share_sync(share_url: String) -> Result<(Vec<ComplexPreset>, Vec<TeleportMap>, Vec<TeleportPoint>), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = qagm::share_fetch_presets(&share_url)?;
        let m = qagm::share_fetch_maps(&share_url)?;
        let pts = qagm::share_fetch_points(&share_url)?;
        qagm::save_json_vec("complex_presets.json", &p);
        qagm::save_json_vec("teleport_maps.json", &m);
        qagm::save_json_vec("teleport_points.json", &pts);
        Ok((p, m, pts))
    })
    .await
    .map_err(|e| e.to_string())?
}

// ── PSP ───────────────────────────────────────────────────────

fn forward_psp_events(app: AppHandle, rx: mpsc::Receiver<PspEvent>) {
    thread::spawn(move || {
        while let Ok(ev) = rx.recv() {
            let payload = match ev {
                PspEvent::ConfigDone(Ok(v)) => json!({"type": "config", "ok": true, "data": v}),
                PspEvent::ConfigDone(Err(e)) => json!({"type": "config", "ok": false, "error": e}),
                PspEvent::VersionsDone(Ok(v)) => json!({"type": "versions", "ok": true, "data": v}),
                PspEvent::VersionsDone(Err(e)) => json!({"type": "versions", "ok": false, "error": e}),
                PspEvent::LockRenewDone(Ok(v)) => json!({"type": "lock_renew", "ok": true, "data": v}),
                PspEvent::LockRenewDone(Err(e)) => json!({"type": "lock_renew", "ok": false, "error": e}),
                PspEvent::StreamLog(l) => json!({"type": "log", "line": l}),
                PspEvent::StatusUpdate(s) => json!({"type": "status", "data": s}),
                PspEvent::StreamDone(Ok(m)) => json!({"type": "done", "ok": true, "message": m}),
                PspEvent::StreamDone(Err(e)) => json!({"type": "done", "ok": false, "error": e}),
            };
            let _ = app.emit("psp://event", payload);
        }
    });
}

#[tauri::command]
fn psp_config(app: AppHandle, state: State<'_, SharedState>) {
    let (tx, rx) = mpsc::channel();
    forward_psp_events(app, rx);
    psp::spawn_config(snap_cfg(&state), tx);
}

#[tauri::command]
fn psp_versions(app: AppHandle, state: State<'_, SharedState>, server: String) {
    let (tx, rx) = mpsc::channel();
    forward_psp_events(app, rx);
    psp::spawn_versions(snap_cfg(&state), server, tx);
}

#[tauri::command]
fn psp_lock_renew(app: AppHandle, state: State<'_, SharedState>, server: String) {
    let (tx, rx) = mpsc::channel();
    forward_psp_events(app, rx);
    psp::spawn_lock_renew(snap_cfg(&state), server, tx);
}

#[tauri::command]
fn psp_disconnect(state: State<'_, SharedState>, server: String) {
    psp::spawn_disconnect(snap_cfg(&state), server);
}

#[tauri::command]
fn psp_stream(app: AppHandle, state: State<'_, SharedState>, args: Vec<String>) {
    let (tx, rx) = mpsc::channel();
    forward_psp_events(app, rx);
    psp::spawn_stream_cmd(snap_cfg(&state), args, state.psp_cancel.clone(), tx);
}

#[tauri::command]
fn psp_cancel(state: State<'_, SharedState>) {
    state.psp_cancel.cancel(false);
}

// ── Launcher + Player.log Console ─────────────────────────────

fn forward_launcher_events(app: AppHandle, rx: mpsc::Receiver<LauncherEvent>) {
    thread::spawn(move || {
        while let Ok(ev) = rx.recv() {
            let payload = match ev {
                LauncherEvent::StatusDone(Ok(v)) => json!({"type": "status", "ok": true, "data": v}),
                LauncherEvent::StatusDone(Err(e)) => json!({"type": "status", "ok": false, "error": e}),
                LauncherEvent::BranchesDone(Ok(v)) => json!({"type": "branches", "ok": true, "data": v}),
                LauncherEvent::BranchesDone(Err(e)) => json!({"type": "branches", "ok": false, "error": e}),
                LauncherEvent::RevisionsDone(Ok(v)) => json!({"type": "revisions", "ok": true, "data": v}),
                LauncherEvent::RevisionsDone(Err(e)) => json!({"type": "revisions", "ok": false, "error": e}),
                LauncherEvent::PlayerLogDone(Ok(v)) => {
                    let entries = platform_win::parse_player_log_entries(&v.content, 300);
                    json!({"type": "player_log", "ok": true, "path": v.path, "entries": entries})
                }
                LauncherEvent::PlayerLogDone(Err(e)) => json!({"type": "player_log", "ok": false, "error": e}),
                LauncherEvent::SimpleDone(Ok(m)) => json!({"type": "simple_done", "ok": true, "message": m}),
                LauncherEvent::SimpleDone(Err(e)) => json!({"type": "simple_done", "ok": false, "error": e}),
                LauncherEvent::StreamLog(l) => json!({"type": "log", "line": l}),
                LauncherEvent::StreamProgress(p) => json!({"type": "progress", "data": p}),
                LauncherEvent::StreamDone(Ok(m)) => json!({"type": "stream_done", "ok": true, "message": m}),
                LauncherEvent::StreamDone(Err(e)) => json!({"type": "stream_done", "ok": false, "error": e}),
            };
            let _ = app.emit("launcher://event", payload);
        }
    });
}

#[tauri::command]
fn launcher_refresh(app: AppHandle, state: State<'_, SharedState>, branch: String) {
    let (tx, rx) = mpsc::channel();
    forward_launcher_events(app, rx);
    let cfg = snap_cfg(&state);
    let br = if branch.trim().is_empty() { cfg.launcher_branch.clone() } else { branch };
    launcher::spawn_status(cfg.clone(), br.clone(), tx.clone());
    launcher::spawn_branches(cfg.clone(), tx.clone());
    launcher::spawn_revisions(cfg.clone(), br, tx.clone());
    launcher::spawn_player_log(cfg, 250, tx);
}

#[tauri::command]
fn launcher_player_log(app: AppHandle, state: State<'_, SharedState>, tail: i32) {
    let (tx, rx) = mpsc::channel();
    forward_launcher_events(app, rx);
    launcher::spawn_player_log(snap_cfg(&state), tail, tx);
}

#[tauri::command]
fn launcher_sync(app: AppHandle, state: State<'_, SharedState>, branch: String, revision: String, fix: bool) {
    let (tx, rx) = mpsc::channel();
    forward_launcher_events(app, rx);
    launcher::spawn_sync(snap_cfg(&state), branch, revision, fix, state.launcher_cancel.clone(), tx);
}

#[tauri::command]
fn launcher_launch(app: AppHandle, state: State<'_, SharedState>, branch: String) {
    let (tx, rx) = mpsc::channel();
    forward_launcher_events(app, rx);
    launcher::spawn_launch(snap_cfg(&state), branch, state.launcher_cancel.clone(), tx);
}

#[tauri::command]
fn launcher_kill(app: AppHandle, state: State<'_, SharedState>) {
    let (tx, rx) = mpsc::channel();
    forward_launcher_events(app, rx);
    launcher::spawn_kill(snap_cfg(&state), tx);
}

#[tauri::command]
fn launcher_purge(app: AppHandle, state: State<'_, SharedState>, branch: String) {
    let (tx, rx) = mpsc::channel();
    forward_launcher_events(app, rx);
    launcher::spawn_purge(snap_cfg(&state), branch, tx);
}

#[tauri::command]
fn launcher_cancel(state: State<'_, SharedState>) {
    state.launcher_cancel.cancel(false);
}

// ── Skill/Fabao Test Behavior Tree ────────────────────────────

fn forward_skill_test_events(app: AppHandle, rx: mpsc::Receiver<SkillTestEvent>) {
    thread::spawn(move || {
        while let Ok(ev) = rx.recv() {
            let payload = match ev {
                SkillTestEvent::StatusDone(Ok(v)) => json!({"type": "status", "ok": true, "data": v}),
                SkillTestEvent::StatusDone(Err(e)) => json!({"type": "status", "ok": false, "error": e}),
                SkillTestEvent::DryRunDone(Ok(v)) => json!({"type": "dry_run", "ok": true, "data": v}),
                SkillTestEvent::DryRunDone(Err(e)) => json!({"type": "dry_run", "ok": false, "error": e}),
                SkillTestEvent::SyncBtDone(Ok(v)) => json!({"type": "sync_bt", "ok": true, "data": v}),
                SkillTestEvent::SyncBtDone(Err(e)) => json!({"type": "sync_bt", "ok": false, "error": e}),
                SkillTestEvent::StreamLog(l) => json!({"type": "log", "line": l}),
                SkillTestEvent::StreamProgress(p) => json!({"type": "progress", "data": p}),
                SkillTestEvent::StreamDone(Ok(m)) => json!({"type": "stream_done", "ok": true, "message": m}),
                SkillTestEvent::StreamDone(Err(e)) => json!({"type": "stream_done", "ok": false, "error": e}),
            };
            let _ = app.emit("skilltest://event", payload);
        }
    });
}

#[tauri::command]
fn skilltest_status(app: AppHandle, state: State<'_, SharedState>, include_p4: Option<bool>) {
    let (tx, rx) = mpsc::channel();
    forward_skill_test_events(app, rx);
    skill_test::spawn_status(snap_cfg(&state), include_p4.unwrap_or(true), tx);
}

#[tauri::command]
fn skilltest_dry_run(app: AppHandle, state: State<'_, SharedState>) {
    let (tx, rx) = mpsc::channel();
    forward_skill_test_events(app, rx);
    skill_test::spawn_dry_run(snap_cfg(&state), tx);
}

#[tauri::command]
fn skilltest_sync_bt(app: AppHandle, state: State<'_, SharedState>) {
    let (tx, rx) = mpsc::channel();
    forward_skill_test_events(app, rx);
    skill_test::spawn_sync_bt(snap_cfg(&state), tx);
}

#[tauri::command]
fn skilltest_apply(
    app: AppHandle,
    state: State<'_, SharedState>,
    sync_first: bool,
    compile_after: bool,
    overwrite_bt: bool,
) {
    let (tx, rx) = mpsc::channel();
    forward_skill_test_events(app, rx);
    skill_test::spawn_apply(
        snap_cfg(&state),
        sync_first,
        compile_after,
        overwrite_bt,
        state.skill_test_cancel.clone(),
        tx,
    );
}

#[tauri::command]
fn skilltest_uninstall(
    app: AppHandle,
    state: State<'_, SharedState>,
    keep_bt: bool,
    delete_empty_cl: bool,
    compile_after: bool,
) {
    let (tx, rx) = mpsc::channel();
    forward_skill_test_events(app, rx);
    skill_test::spawn_uninstall(
        snap_cfg(&state),
        keep_bt,
        delete_empty_cl,
        compile_after,
        state.skill_test_cancel.clone(),
        tx,
    );
}

#[tauri::command]
fn skilltest_cancel(state: State<'_, SharedState>) {
    state.skill_test_cancel.cancel(false);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(SharedState::default())
        .setup(|app| {
            let dark = app
                .try_state::<SharedState>()
                .and_then(|st| st.cfg.lock().ok().map(|g| g.dark_mode))
                .unwrap_or(false);
            apply_window_theme(app.handle(), dark);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_meta,
            save_app_config,
            reveal_path,
            open_url,
            list_unity_procs,
            kill_unity_proc,
            launch_unity,
            clean_unity_temp_cmd,
            detect_unity_bin,
            list_lingshu_tools,
            launch_lingshu_tool_cmd,
            check_update,
            download_update,
            unity_mcp_status,
            unity_mcp_ensure,
            unity_mcp_deploy,
            unity_mcp_stop,
            exporter_scan,
            exporter_run_pipeline,
            exporter_run_bintools,
            exporter_cancel,
            exporter_watch_start,
            exporter_watch_trigger,
            exporter_watch_stop,
            submit_refresh,
            submit_cl_detail,
            submit_simple_action,
            submit_files_action,
            submit_reconcile_preview,
            submit_stream_op,
            submit_files_stream_op,
            submit_cancel,
            tapd_load,
            tapd_save_config,
            tapd_authorize,
            tapd_sync,
            tapd_detect_profile,
            tapd_transition,
            tapd_format_p4,
            tapd_toggle_widget,
            qagm_bootstrap,
            qagm_save_settings,
            qagm_save_presets,
            qagm_save_points,
            qagm_save_accounts,
            qagm_import_txt_presets,
            qagm_discover,
            qagm_send_batch,
            qagm_combat_state,
            qagm_init_pos,
            qagm_npc_list,
            qagm_npc_detail,
            qagm_npc_set_attr,
            qagm_entities,
            qagm_missions,
            qagm_skip_cs,
            qagm_fast_forward,
            qagm_monitor,
            qagm_llm_verbs,
            qagm_share_sync,
            psp_config,
            psp_versions,
            psp_lock_renew,
            psp_disconnect,
            psp_stream,
            psp_cancel,
            launcher_refresh,
            launcher_player_log,
            launcher_sync,
            launcher_launch,
            launcher_kill,
            launcher_purge,
            launcher_cancel,
            skilltest_status,
            skilltest_dry_run,
            skilltest_sync_bt,
            skilltest_apply,
            skilltest_uninstall,
            skilltest_cancel,
        ])
        .on_window_event(|win, event| {
            if win.label() == "main" {
                if let tauri::WindowEvent::Destroyed = event {
                    if let Some(st) = win.try_state::<SharedState>() {
                        st.exporter_watch.stop();
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running XYY_Win_Helper");
}

#[cfg(test)]
mod tests {
    use super::compute_side_widget_position;

    #[test]
    fn opens_to_right_of_main_window_on_secondary_monitor() {
        // Secondary monitor at x = 1920..3840, main window at x = 2000, w = 1240
        let (x, y) = compute_side_widget_position(
            (2000, 100),
            (1240, 800),
            (400, 480),
            12,
            Some((1920, 0, 1920, 1080)),
        );
        assert_eq!((x, y), (3252, 100));
    }

    #[test]
    fn clamps_to_same_negative_monitor_when_main_is_at_right_edge() {
        // Left secondary monitor at x = -1920..0, main window near its right edge (-1250.. -10)
        let (x, y) = compute_side_widget_position(
            (-1250, 80),
            (1240, 800),
            (400, 480),
            12,
            Some((-1920, 0, 1920, 1080)),
        );
        // Should stay on the left monitor (-1920..0), flipping to the left of main window
        assert_eq!((x, y), (-1662, 80));
        assert!(x >= -1920 && x + 400 <= 0);
    }
}
