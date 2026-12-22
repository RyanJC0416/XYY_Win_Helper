use crate::config::AppConfig;
use crate::python_bridge::{run_python_blocking, spawn_python_stream, CancelHandle};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::thread;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LocalRepoInfo {
    pub repo_dir: String,
    pub exists: bool,
    pub has_files: Option<bool>,
    pub is_svn: bool,
    pub has_manifest: Option<bool>,
    pub revision: String,
    pub pending_revision: Option<String>,
    pub pending_bytes: Option<i64>,
    pub url: String,
    pub exec_path: String,
    pub exec_exists: bool,
    pub size_mb: i32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LauncherStatusResult {
    pub success: bool,
    pub config_path: String,
    pub config_exists: bool,
    pub remote_url: String,
    pub default_branch: String,
    pub exec_path: String,
    pub concurrency: Option<i32>,
    pub storage_root: String,
    pub branch: String,
    pub local: LocalRepoInfo,
    pub running: bool,
    pub running_pids: Vec<i32>,
    pub player_log_path: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct BranchItem {
    pub name: String,
    pub path: String,
    pub remote_url: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct RevisionItem {
    pub revision: String,
    pub build_type: Option<String>,
    pub changelist: Option<String>,
    pub changelist_time: Option<String>,
    pub tag: Option<String>,
    pub author: String,
    pub date: String,
    pub message: String,
    pub total_bytes: Option<i64>,
    pub delta_bytes: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct RevisionsResult {
    pub success: bool,
    pub branch: String,
    pub latest_revision: Option<String>,
    pub latest_by_type: Option<HashMap<String, String>>,
    pub items: Vec<RevisionItem>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LauncherProgress {
    pub stage: String,
    pub done_files: i32,
    pub total_files: i32,
    pub item_unit: String,
    pub done_bytes: i64,
    pub total_bytes: i64,
    pub fraction: f32,
    pub speed_mb_s: f64,
    pub eta_sec: i32,
    pub current_file: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PlayerLogResult {
    pub success: bool,
    pub path: String,
    pub content: String,
}

pub enum LauncherEvent {
    StatusDone(Result<LauncherStatusResult, String>),
    BranchesDone(Result<Vec<BranchItem>, String>),
    RevisionsDone(Result<RevisionsResult, String>),
    PlayerLogDone(Result<PlayerLogResult, String>),
    SimpleDone(Result<String, String>),
    StreamLog(String),
    StreamProgress(LauncherProgress),
    StreamDone(Result<String, String>),
}

fn base_args(cfg: &AppConfig) -> Vec<String> {
    let ws = cfg.workspace_root();
    if ws.is_empty() {
        Vec::new()
    } else {
        vec!["--workspace".into(), ws]
    }
}

pub fn spawn_status(cfg: AppConfig, branch: String, tx: Sender<LauncherEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["status".into(), "--json".into()]);
        if !branch.trim().is_empty() {
            args.extend(["--branch".into(), branch]);
        }
        if !cfg.launcher_storage_root.trim().is_empty() {
            args.extend(["--storage-root".into(), cfg.launcher_storage_root.trim().to_string()]);
        }
        let res = run_python_blocking(&cfg, "launcher/xyy_launcher.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<LauncherStatusResult>(out.trim())
                .map_err(|e| format!("读取打包版状态失败: {e} | {err}"))
        });
        let _ = tx.send(LauncherEvent::StatusDone(res));
    });
}

pub fn spawn_branches(cfg: AppConfig, tx: Sender<LauncherEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["branches".into(), "--json".into()]);
        let res = run_python_blocking(&cfg, "launcher/xyy_launcher.py", &args).and_then(|(_, out, err)| {
            let v: serde_json::Value = serde_json::from_str(out.trim())
                .map_err(|e| format!("读取分支列表失败: {e} | {err}"))?;
            if let Some(items) = v.get("items") {
                serde_json::from_value::<Vec<BranchItem>>(items.clone()).map_err(|e| e.to_string())
            } else {
                Err(v.get("error").and_then(|x| x.as_str()).unwrap_or("读取分支失败").to_string())
            }
        });
        let _ = tx.send(LauncherEvent::BranchesDone(res));
    });
}

pub fn spawn_revisions(cfg: AppConfig, branch: String, tx: Sender<LauncherEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend([
            "revisions".into(),
            "--branch".into(),
            branch,
            "--limit".into(),
            "80".into(),
            "--json".into(),
        ]);
        let res = run_python_blocking(&cfg, "launcher/xyy_launcher.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<RevisionsResult>(out.trim())
                .map_err(|e| format!("读取版本列表失败: {e} | {err}"))
        });
        let _ = tx.send(LauncherEvent::RevisionsDone(res));
    });
}

pub fn spawn_player_log(cfg: AppConfig, tail: i32, tx: Sender<LauncherEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["player-log".into(), "--tail".into(), tail.to_string(), "--json".into()]);
        let res = run_python_blocking(&cfg, "launcher/xyy_launcher.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<PlayerLogResult>(out.trim())
                .map_err(|e| format!("读取 Player.log 失败: {e} | {err}"))
        });
        let _ = tx.send(LauncherEvent::PlayerLogDone(res));
    });
}

pub fn spawn_kill(cfg: AppConfig, tx: Sender<LauncherEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["kill".into(), "--json".into()]);
        let res = run_python_blocking(&cfg, "launcher/xyy_launcher.py", &args).and_then(|(_, out, err)| {
            let v: serde_json::Value = serde_json::from_str(out.trim())
                .map_err(|e| format!("强杀游戏失败: {e} | {err}"))?;
            Ok(v.get("message").and_then(|x| x.as_str()).unwrap_or("已终止游戏进程").to_string())
        });
        let _ = tx.send(LauncherEvent::SimpleDone(res));
    });
}

pub fn spawn_purge(cfg: AppConfig, branch: String, tx: Sender<LauncherEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["purge".into(), "--branch".into(), branch, "--json".into()]);
        if !cfg.launcher_storage_root.trim().is_empty() {
            args.extend(["--storage-root".into(), cfg.launcher_storage_root.trim().to_string()]);
        }
        let res = run_python_blocking(&cfg, "launcher/xyy_launcher.py", &args).and_then(|(_, out, err)| {
            let v: serde_json::Value = serde_json::from_str(out.trim())
                .map_err(|e| format!("清空本地包体失败: {e} | {err}"))?;
            if v.get("success").and_then(|x| x.as_bool()).unwrap_or(false) {
                Ok(v.get("message").and_then(|x| x.as_str()).unwrap_or("已清空").to_string())
            } else {
                Err(v.get("error").or_else(|| v.get("message")).and_then(|x| x.as_str()).unwrap_or("清空失败").to_string())
            }
        });
        let _ = tx.send(LauncherEvent::SimpleDone(res));
    });
}

pub fn spawn_sync(
    cfg: AppConfig,
    branch: String,
    revision: String,
    fix: bool,
    cancel: CancelHandle,
    tx: Sender<LauncherEvent>,
) {
    let mut args = base_args(&cfg);
    args.extend(["sync".into(), "--branch".into(), branch]);
    if !cfg.launcher_storage_root.trim().is_empty() {
        args.extend(["--storage-root".into(), cfg.launcher_storage_root.trim().to_string()]);
    }
    if !revision.trim().is_empty() {
        args.extend(["--revision".into(), revision]);
    }
    if fix {
        args.push("--fix".into());
    } else if cfg.launcher_auto_clean_others {
        args.push("--clean-others".into());
    } else {
        args.push("--no-clean-others".into());
    }
    args.push("--stream".into());
    spawn_stream(cfg, args, cancel, tx);
}

pub fn spawn_launch(cfg: AppConfig, branch: String, cancel: CancelHandle, tx: Sender<LauncherEvent>) {
    let mut args = base_args(&cfg);
    args.extend([
        "launch".into(),
        "--branch".into(),
        branch,
        "--unity-gfx".into(),
        cfg.launcher_unity_gfx.clone(),
        "--window-mode".into(),
        cfg.launcher_window_mode.clone(),
    ]);
    if !cfg.launcher_storage_root.trim().is_empty() {
        args.extend(["--storage-root".into(), cfg.launcher_storage_root.trim().to_string()]);
    }
    if !cfg.launcher_extra_args.trim().is_empty() {
        args.extend(["--extra-args".into(), cfg.launcher_extra_args.trim().to_string()]);
    }
    args.push("--stream".into());
    spawn_stream(cfg, args, cancel, tx);
}

fn spawn_stream(cfg: AppConfig, args: Vec<String>, cancel: CancelHandle, tx: Sender<LauncherEvent>) {
    let last_res: std::sync::Arc<std::sync::Mutex<Result<String, String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Ok("完成".into())));
    let res_cb = std::sync::Arc::clone(&last_res);
    let tx_line = tx.clone();

    spawn_python_stream(
        cfg,
        "launcher/xyy_launcher.py".into(),
        args,
        false,
        cancel,
        move |line| {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                let ev = v.get("event").and_then(|x| x.as_str()).unwrap_or("");
                match ev {
                    "log" => {
                        let lvl = v.get("level").and_then(|x| x.as_str()).unwrap_or("INFO");
                        let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("");
                        let ts = v.get("ts").and_then(|x| x.as_str()).unwrap_or("");
                        let _ = tx_line.send(LauncherEvent::StreamLog(format!("[{ts}] [{lvl}] {msg}")));
                    }
                    "progress" => {
                        if let Ok(p) = serde_json::from_value::<LauncherProgress>(v) {
                            let _ = tx_line.send(LauncherEvent::StreamProgress(p));
                        }
                    }
                    "result" => {
                        let ok = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                        let msg = v
                            .get("message")
                            .or_else(|| v.get("error"))
                            .and_then(|x| x.as_str())
                            .unwrap_or(if ok { "操作完成" } else { "操作失败" })
                            .to_string();
                        if let Ok(mut g) = res_cb.lock() {
                            *g = if ok { Ok(msg) } else { Err(msg) };
                        }
                    }
                    _ => {}
                }
            } else if !line.trim().is_empty() {
                let _ = tx_line.send(LauncherEvent::StreamLog(line));
            }
        },
        move |exit_res| {
            let final_res = match exit_res {
                Ok(_) => last_res.lock().ok().map(|g| g.clone()).unwrap_or(Ok("完成".into())),
                Err(e) => Err(e),
            };
            let _ = tx.send(LauncherEvent::StreamDone(final_res));
        },
    );
}
