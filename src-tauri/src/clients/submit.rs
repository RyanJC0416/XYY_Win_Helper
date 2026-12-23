use crate::config::AppConfig;
use crate::python_bridge::{run_python_blocking, spawn_python_stream, CancelHandle};
use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::mpsc::Sender;
use std::thread;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct EnvPreset {
    pub name: String,
    pub p4port: String,
    pub check_server_url: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ReconcilePreset {
    pub name: String,
    #[serde(rename = "descriptionTemplate")]
    pub description_template: String,
    pub include_paths: Vec<String>,
    pub is_custom: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct WorkspaceItem {
    pub name: String,
    pub root: String,
    pub stream: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SubmitInfoResult {
    pub p4_connected: bool,
    pub p4port: String,
    pub p4user: String,
    pub p4client: String,
    pub client_root: String,
    pub client_stream: String,
    pub stream_root: String,
    pub matched_env: String,
    pub check_server_url: String,
    pub check_server_ok: bool,
    pub check_server_error: String,
    pub queue_total: i32,
    pub env_presets: Vec<EnvPreset>,
    pub reconcile_presets: Vec<ReconcilePreset>,
    pub workspaces: Vec<WorkspaceItem>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ClSummary {
    pub cl: String,
    pub description: String,
    pub status: String,
    pub opened_count: i32,
    pub shelved_count: i32,
    pub stale_count: i32,
    pub unresolved_count: i32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct OpenedFile {
    #[serde(rename = "depotFile")]
    pub depot_file: String,
    #[serde(rename = "streamPath")]
    pub stream_path: String,
    #[serde(rename = "clientFile")]
    pub client_file: String,
    pub action: String,
    #[serde(rename = "type")]
    pub file_type: String,
    #[serde(rename = "haveRev")]
    pub have_rev: String,
    #[serde(rename = "headRev")]
    pub head_rev: String,
    pub stale: bool,
    pub unresolved: bool,
    #[serde(rename = "otherOpen")]
    pub other_open: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ShelvedFile {
    #[serde(rename = "depotFile")]
    pub depot_file: String,
    #[serde(rename = "streamPath")]
    pub stream_path: String,
    pub action: String,
    #[serde(rename = "type")]
    pub file_type: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct RuleCheck {
    pub priority: i32,
    pub check_name: String,
    pub matched_count: Option<i32>,
    pub cmd: Option<String>,
    pub jenkins_job: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ConflictCheck {
    pub check_name: String,
    pub trigger_files: Vec<String>,
    pub forbidden_files: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct RulePreview {
    pub local_checks: Vec<RuleCheck>,
    pub server_checks: Vec<RuleCheck>,
    pub auto_submit_checks: Vec<RuleCheck>,
    pub conflict_checks: Vec<ConflictCheck>,
    pub rules_source: Option<String>,
    pub rules_error: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ClDetailResult {
    pub cl: String,
    pub description: String,
    pub opened: Vec<OpenedFile>,
    pub shelved: Vec<ShelvedFile>,
    pub rule_preview: RulePreview,
    pub warnings: Vec<String>,
    pub client_root: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ReconcileItem {
    #[serde(rename = "depotFile")]
    pub depot_file: String,
    #[serde(rename = "streamPath")]
    pub stream_path: String,
    #[serde(rename = "clientFile")]
    pub client_file: String,
    pub action: String,
    #[serde(rename = "type")]
    pub file_type: String,
    pub is_binary_artifact: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ReconcilePreviewResult {
    pub search_paths: Vec<String>,
    pub items: Vec<ReconcileItem>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct CheckJob {
    pub check_name: String,
    pub jenkins_job: String,
    pub status: String,
    pub build_id: Option<String>,
    pub console_url: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SyncConflict {
    #[serde(rename = "depotFile")]
    pub depot_file: String,
    #[serde(rename = "streamPath")]
    pub stream_path: String,
    #[serde(rename = "clientFile")]
    pub client_file: String,
    pub rev: String,
    pub reason: String,
    pub raw_message: String,
    pub is_opened: bool,
    pub opened_action: String,
    pub opened_cl: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SubmitActionResult {
    pub success: bool,
    pub cl: Option<String>,
    pub count: Option<i32>,
    pub updated_count: Option<i32>,
    pub backup_dir: Option<String>,
    pub submitted_cl: Option<String>,
    pub message: Option<String>,
    pub error: Option<String>,
    pub succeeded: Vec<String>,
    pub failed: Vec<serde_json::Value>,
    pub skipped: Vec<String>,
    pub logs: Vec<String>,
}

pub enum SubmitEvent {
    InfoDone(Result<SubmitInfoResult, String>),
    ClsDone(Result<Vec<ClSummary>, String>),
    DetailDone(Result<ClDetailResult, String>),
    ActionDone(String, Result<SubmitActionResult, String>),
    ReconcilePreviewDone(Result<ReconcilePreviewResult, String>),
    StreamLog(String),
    StreamPhase(String, bool),
    StreamQueue(i32, i32),
    StreamChecks(Vec<CheckJob>, Vec<CheckJob>),
    StreamSyncConflicts(Vec<SyncConflict>, i32),
    StreamDone(Result<SubmitActionResult, String>),
}

fn base_args(cfg: &AppConfig) -> Vec<String> {
    let mut args = Vec::new();
    let ws = cfg.workspace_root();
    if !ws.is_empty() {
        args.extend(["--workspace".into(), ws]);
    }
    if !cfg.p4_port.trim().is_empty() {
        args.extend(["--port".into(), cfg.p4_port.trim().to_string()]);
    }
    if !cfg.p4_user.trim().is_empty() {
        args.extend(["--user".into(), cfg.p4_user.trim().to_string()]);
    }
    if !cfg.p4_client.trim().is_empty() {
        args.extend(["--client".into(), cfg.p4_client.trim().to_string()]);
    }
    args
}

fn write_temp_json<T: Serialize>(prefix: &str, data: &T) -> Result<std::path::PathBuf, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!("{prefix}_{nanos}.json"));
    let body = serde_json::to_string(data).map_err(|e| format!("序列化临时文件失败: {e}"))?;
    fs::write(&path, body).map_err(|e| format!("写入临时文件失败: {e}"))?;
    Ok(path)
}

pub fn spawn_info(cfg: AppConfig, tx: Sender<SubmitEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["info".into(), "--json".into()]);
        let res = run_python_blocking(&cfg, "submit/xyy_submit.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<SubmitInfoResult>(out.trim())
                .map_err(|e| format!("解析 Submit info 失败: {e} | {err}"))
        });
        let _ = tx.send(SubmitEvent::InfoDone(res));
    });
}

pub fn spawn_list_cls(cfg: AppConfig, tx: Sender<SubmitEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["list-cls".into(), "--json".into()]);
        let res = run_python_blocking(&cfg, "submit/xyy_submit.py", &args).and_then(|(_, out, err)| {
            let v: serde_json::Value = serde_json::from_str(out.trim())
                .map_err(|e| format!("解析 CL 列表失败: {e} | {err}"))?;
            if let Some(arr) = v.get("cls") {
                serde_json::from_value::<Vec<ClSummary>>(arr.clone()).map_err(|e| e.to_string())
            } else {
                Err(v.get("error").and_then(|x| x.as_str()).unwrap_or("list-cls 失败").to_string())
            }
        });
        let _ = tx.send(SubmitEvent::ClsDone(res));
    });
}

pub fn spawn_cl_detail(cfg: AppConfig, cl: String, tx: Sender<SubmitEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["cl-detail".into(), "--cl".into(), cl, "--json".into()]);
        let res = run_python_blocking(&cfg, "submit/xyy_submit.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<ClDetailResult>(out.trim())
                .map_err(|e| format!("解析 CL 详情失败: {e} | {err}"))
        });
        let _ = tx.send(SubmitEvent::DetailDone(res));
    });
}

pub fn spawn_simple_action(cfg: AppConfig, label: &'static str, sub_args: Vec<String>, tx: Sender<SubmitEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(sub_args);
        args.push("--json".into());
        let res = run_python_blocking(&cfg, "submit/xyy_submit.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<SubmitActionResult>(out.trim())
                .map_err(|e| format!("解析 {label} 结果失败: {e} | {err}"))
        });
        let _ = tx.send(SubmitEvent::ActionDone(label.to_string(), res));
    });
}

pub fn spawn_files_action<T: Serialize + Send + 'static>(
    cfg: AppConfig,
    label: &'static str,
    sub_args_prefix: Vec<String>,
    payload: T,
    tx: Sender<SubmitEvent>,
) {
    thread::spawn(move || {
        let tmp = match write_temp_json("xyy_submit_files", &payload) {
            Ok(p) => p,
            Err(e) => {
                let _ = tx.send(SubmitEvent::ActionDone(label.to_string(), Err(e)));
                return;
            }
        };
        let mut args = base_args(&cfg);
        args.extend(sub_args_prefix);
        args.extend(["--files-json".into(), tmp.to_string_lossy().to_string(), "--json".into()]);
        let res = run_python_blocking(&cfg, "submit/xyy_submit.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<SubmitActionResult>(out.trim())
                .map_err(|e| format!("解析 {label} 结果失败: {e} | {err}"))
        });
        let _ = fs::remove_file(&tmp);
        let _ = tx.send(SubmitEvent::ActionDone(label.to_string(), res));
    });
}

pub fn spawn_reconcile_preview(cfg: AppConfig, preset: String, tx: Sender<SubmitEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["reconcile-preview".into(), "--preset".into(), preset, "--json".into()]);
        let res = run_python_blocking(&cfg, "submit/xyy_submit.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<ReconcilePreviewResult>(out.trim())
                .map_err(|e| format!("解析 Reconcile 预览失败: {e} | {err}"))
        });
        let _ = tx.send(SubmitEvent::ReconcilePreviewDone(res));
    });
}

pub fn spawn_stream_op(
    cfg: AppConfig,
    sub_args: Vec<String>,
    cancel: CancelHandle,
    tx: Sender<SubmitEvent>,
) {
    spawn_stream_op_inner(cfg, sub_args, None, cancel, tx);
}

pub fn spawn_files_stream_op<T: Serialize + Send + 'static>(
    cfg: AppConfig,
    sub_args_prefix: Vec<String>,
    payload: T,
    cancel: CancelHandle,
    tx: Sender<SubmitEvent>,
) {
    let tmp = match write_temp_json("xyy_submit_stream_files", &payload) {
        Ok(p) => p,
        Err(e) => {
            let _ = tx.send(SubmitEvent::StreamDone(Err(e)));
            return;
        }
    };
    let mut sub_args = sub_args_prefix;
    sub_args.extend(["--files-json".into(), tmp.to_string_lossy().to_string()]);
    spawn_stream_op_inner(cfg, sub_args, Some(tmp), cancel, tx);
}

fn spawn_stream_op_inner(
    cfg: AppConfig,
    sub_args: Vec<String>,
    cleanup_file: Option<std::path::PathBuf>,
    cancel: CancelHandle,
    tx: Sender<SubmitEvent>,
) {
    let mut args = base_args(&cfg);
    args.extend(sub_args);
    args.push("--stream".into());

    let last_result: std::sync::Arc<std::sync::Mutex<Option<SubmitActionResult>>> =
        std::sync::Arc::new(std::sync::Mutex::new(None));
    let last_cb = std::sync::Arc::clone(&last_result);
    let tx_line = tx.clone();

    spawn_python_stream(
        cfg,
        "submit/xyy_submit.py".into(),
        args,
        true,
        cancel,
        move |line| {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                let ev = v.get("event").and_then(|x| x.as_str()).unwrap_or("");
                match ev {
                    "log" => {
                        let lvl = v.get("level").and_then(|x| x.as_str()).unwrap_or("INFO");
                        let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("");
                        let ts = v.get("ts").and_then(|x| x.as_str()).unwrap_or("");
                        let formatted = if ts.is_empty() {
                            format!("[{lvl}] {msg}")
                        } else {
                            format!("[{ts}] [{lvl}] {msg}")
                        };
                        let _ = tx_line.send(SubmitEvent::StreamLog(formatted));
                    }
                    "state" => {
                        let phase = v.get("phase").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let can_cancel = v.get("can_cancel").and_then(|x| x.as_bool()).unwrap_or(false);
                        let _ = tx_line.send(SubmitEvent::StreamPhase(phase, can_cancel));
                    }
                    "queue" => {
                        let total = v.get("total").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                        let pos = v.get("position").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                        let _ = tx_line.send(SubmitEvent::StreamQueue(total, pos));
                    }
                    "checks" => {
                        let checks = v
                            .get("checks")
                            .and_then(|x| serde_json::from_value::<Vec<CheckJob>>(x.clone()).ok())
                            .unwrap_or_default();
                        let submits = v
                            .get("submits")
                            .and_then(|x| serde_json::from_value::<Vec<CheckJob>>(x.clone()).ok())
                            .unwrap_or_default();
                        let _ = tx_line.send(SubmitEvent::StreamChecks(checks, submits));
                    }
                    "sync_conflicts" => {
                        let conflicts = v
                            .get("conflict_files")
                            .and_then(|x| serde_json::from_value::<Vec<SyncConflict>>(x.clone()).ok())
                            .unwrap_or_default();
                        let updated = v.get("updated_count").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                        let _ = tx_line.send(SubmitEvent::StreamSyncConflicts(conflicts, updated));
                    }
                    "result" => {
                        if let Ok(parsed) = serde_json::from_value::<SubmitActionResult>(v) {
                            if let Ok(mut g) = last_cb.lock() {
                                *g = Some(parsed);
                            }
                        }
                    }
                    _ => {
                        let _ = tx_line.send(SubmitEvent::StreamLog(line));
                    }
                }
            } else if !line.trim().is_empty() {
                let _ = tx_line.send(SubmitEvent::StreamLog(line));
            }
        },
        move |exit_res| {
            if let Some(p) = cleanup_file {
                let _ = fs::remove_file(&p);
            }
            let final_res = match exit_res {
                Ok(code) => {
                    if let Some(r) = last_result.lock().ok().and_then(|mut g| g.take()) {
                        Ok(r)
                    } else if code == 0 {
                        Ok(SubmitActionResult {
                            success: true,
                            message: Some("操作完成".into()),
                            ..Default::default()
                        })
                    } else {
                        Err(format!("操作退出 (exit={code})"))
                    }
                }
                Err(e) => Err(e),
            };
            let _ = tx.send(SubmitEvent::StreamDone(final_res));
        },
    );
}
