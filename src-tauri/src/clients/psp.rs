use crate::config::AppConfig;
use crate::python_bridge::{run_python_blocking, spawn_python_stream, CancelHandle};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::Sender;
use std::thread;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PspServerDef {
    pub name: String,
    pub ssh_ip: String,
    pub ssh_port: i32,
    pub ssh_user: String,
    pub ssh_home: String,
    pub service_ip: String,
    pub service_port: i32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PspButtonDef {
    pub text: String,
    pub command: String,
    pub row: i32,
    pub needs_para: bool,
    pub use_stream: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PspConfigResult {
    pub success: bool,
    pub psp_dir: String,
    pub psp_dir_exists: bool,
    pub project_name: String,
    pub cur_version: String,
    pub local_content_commit: Option<String>,
    pub lock_user: String,
    pub last_server: String,
    pub servers: Vec<PspServerDef>,
    pub buttons: Vec<PspButtonDef>,
    pub res_paths_count: i32,
    pub commands_count: i32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PspStatusSnapshot {
    pub success: bool,
    pub server: String,
    pub connected: bool,
    pub locked: bool,
    pub lock_owner: String,
    pub lock_message: String,
    pub service_state: String,
    pub stopped_services: Vec<String>,
    pub version_summary: String,
    pub res_uploaded: Option<bool>,
    pub local_cur_version: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PspVersionItem {
    pub name: String,
    pub category: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PspVersionsResult {
    pub success: bool,
    pub items: Vec<PspVersionItem>,
    pub count: i32,
    pub local_content_commit: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PspLockRenewResult {
    pub success: bool,
    pub locked: bool,
    pub lock_owner: String,
    pub lock_user: String,
    pub lock_message: String,
}

pub enum PspEvent {
    ConfigDone(Result<PspConfigResult, String>),
    VersionsDone(Result<PspVersionsResult, String>),
    LockRenewDone(Result<PspLockRenewResult, String>),
    StreamLog(String),
    StatusUpdate(PspStatusSnapshot),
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

pub fn spawn_config(cfg: AppConfig, tx: Sender<PspEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["config".into(), "--json".into()]);
        let res = run_python_blocking(&cfg, "psp/xyy_psp.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<PspConfigResult>(out.trim())
                .map_err(|e| format!("解析 PSP 配置失败: {e} | {err}"))
        });
        let _ = tx.send(PspEvent::ConfigDone(res));
    });
}

pub fn spawn_versions(cfg: AppConfig, server: String, tx: Sender<PspEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["versions-list".into(), "--server".into(), server, "--json".into()]);
        let res = run_python_blocking(&cfg, "psp/xyy_psp.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<PspVersionsResult>(out.trim())
                .map_err(|e| format!("获取版本列表失败: {e} | {err}"))
        });
        let _ = tx.send(PspEvent::VersionsDone(res));
    });
}

pub fn spawn_lock_renew(cfg: AppConfig, server: String, tx: Sender<PspEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["lock-renew".into(), "--server".into(), server, "--json".into()]);
        let res = run_python_blocking(&cfg, "psp/xyy_psp.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<PspLockRenewResult>(out.trim())
                .map_err(|e| format!("锁续租失败: {e} | {err}"))
        });
        let _ = tx.send(PspEvent::LockRenewDone(res));
    });
}

pub fn spawn_disconnect(cfg: AppConfig, server: String) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["disconnect".into(), "--server".into(), server, "--json".into()]);
        let _ = run_python_blocking(&cfg, "psp/xyy_psp.py", &args);
    });
}

pub fn spawn_stream_cmd(cfg: AppConfig, sub_args: Vec<String>, cancel: CancelHandle, tx: Sender<PspEvent>) {
    let mut args = base_args(&cfg);
    args.extend(sub_args);
    args.push("--stream".into());

    let last_msg: std::sync::Arc<std::sync::Mutex<Result<String, String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Ok("完成".into())));
    let msg_cb = std::sync::Arc::clone(&last_msg);
    let tx_line = tx.clone();

    spawn_python_stream(
        cfg,
        "psp/xyy_psp.py".into(),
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
                        let _ = tx_line.send(PspEvent::StreamLog(format!("[{ts}] [{lvl}] {msg}")));
                    }
                    "status" => {
                        if let Ok(snap) = serde_json::from_value::<PspStatusSnapshot>(v) {
                            let _ = tx_line.send(PspEvent::StatusUpdate(snap));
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
                        if let Ok(mut g) = msg_cb.lock() {
                            *g = if ok { Ok(msg) } else { Err(msg) };
                        }
                    }
                    _ => {
                        let _ = tx_line.send(PspEvent::StreamLog(line));
                    }
                }
            } else if !line.trim().is_empty() {
                let _ = tx_line.send(PspEvent::StreamLog(line));
            }
        },
        move |exit_res| {
            let out = match exit_res {
                Ok(_) => last_msg.lock().ok().map(|g| g.clone()).unwrap_or(Ok("完成".into())),
                Err(e) => Err(e),
            };
            let _ = tx.send(PspEvent::StreamDone(out));
        },
    );
}
