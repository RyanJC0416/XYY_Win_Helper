use crate::config::AppConfig;
use crate::python_bridge::{run_python_blocking, spawn_python_stream, CancelHandle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::mpsc::Sender;
use std::thread;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SkillTestPatchRow {
    pub rel: String,
    pub name: String,
    pub path: String,
    pub desc: String,
    pub status: String,
    pub detail: String,
    pub have_rev: String,
    pub head_rev: String,
    pub stale: bool,
    pub p4_action: String,
    pub p4_change: String,
    pub in_other_cl: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SkillTestTemplateRow {
    pub rel: String,
    pub name: String,
    pub label: String,
    pub is_bt: bool,
    pub path: String,
    pub status: String,
    pub size: i64,
    pub size_text: String,
    pub p4_action: String,
    pub p4_change: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SkillTestIsolatedCl {
    pub change: String,
    pub description: String,
    pub file_count: i32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SkillTestMcpInfo {
    pub editor_connected: bool,
    pub server_running: bool,
    pub is_compiling: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SkillTestStatus {
    pub ok: bool,
    pub error: String,
    pub unity_root: String,
    pub template_root: String,
    pub template_ready: bool,
    pub overall: String,
    pub stale_count: i32,
    pub conflict_count: i32,
    pub other_cl_files: Vec<String>,
    pub patches: Vec<SkillTestPatchRow>,
    pub templates: Vec<SkillTestTemplateRow>,
    pub isolated_cl: Option<SkillTestIsolatedCl>,
    pub mcp: SkillTestMcpInfo,
    pub bt_modified_in_project: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SkillTestDryRunResult {
    pub ok: bool,
    pub can_apply: bool,
    pub message: String,
    pub status: Option<SkillTestStatus>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SkillTestSyncBtResult {
    pub ok: bool,
    pub message: String,
    pub error: String,
    pub backup_dir: String,
    pub status: Option<SkillTestStatus>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SkillTestProgress {
    pub fraction: f32,
    pub stage: String,
}

pub enum SkillTestEvent {
    StatusDone(Result<SkillTestStatus, String>),
    DryRunDone(Result<SkillTestDryRunResult, String>),
    SyncBtDone(Result<SkillTestSyncBtResult, String>),
    StreamLog(String),
    StreamProgress(SkillTestProgress),
    StreamDone(Result<String, String>),
}

fn base_args(cfg: &AppConfig) -> Vec<String> {
    let mut args = Vec::new();
    let ws = cfg.workspace_root();
    if !ws.is_empty() {
        args.extend(["--workspace".into(), ws]);
    }
    let up = cfg.unity_project_dir();
    if !up.is_empty() {
        args.extend(["--unity-project".into(), up]);
    }
    args
}

pub fn spawn_status(cfg: AppConfig, include_p4: bool, tx: Sender<SkillTestEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.push("status".into());
        if !include_p4 {
            args.push("--no-p4".into());
        }
        args.push("--json".into());
        let res = run_python_blocking(&cfg, "skill_test/xyy_skill_test.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<SkillTestStatus>(out.trim())
                .map_err(|e| format!("解析测试行为树状态失败: {e} | {err}"))
        });
        let _ = tx.send(SkillTestEvent::StatusDone(res));
    });
}

pub fn spawn_dry_run(cfg: AppConfig, tx: Sender<SkillTestEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["dry-run".into(), "--json".into()]);
        let res = run_python_blocking(&cfg, "skill_test/xyy_skill_test.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<SkillTestDryRunResult>(out.trim())
                .map_err(|e| format!("锚点预检解析失败: {e} | {err}"))
        });
        let _ = tx.send(SkillTestEvent::DryRunDone(res));
    });
}

pub fn spawn_sync_bt(cfg: AppConfig, tx: Sender<SkillTestEvent>) {
    thread::spawn(move || {
        let mut args = base_args(&cfg);
        args.extend(["sync-bt".into(), "--json".into()]);
        let res = run_python_blocking(&cfg, "skill_test/xyy_skill_test.py", &args).and_then(|(_, out, err)| {
            serde_json::from_str::<SkillTestSyncBtResult>(out.trim())
                .map_err(|e| format!("同步行为树模板失败: {e} | {err}"))
        });
        let _ = tx.send(SkillTestEvent::SyncBtDone(res));
    });
}

pub fn spawn_apply(
    cfg: AppConfig,
    sync_first: bool,
    compile_after: bool,
    overwrite_bt: bool,
    cancel: CancelHandle,
    tx: Sender<SkillTestEvent>,
) {
    let mut args = base_args(&cfg);
    args.push("apply".into());
    if sync_first {
        args.push("--sync-first".into());
    }
    if !compile_after {
        args.push("--no-compile".into());
    }
    if overwrite_bt {
        args.push("--overwrite-bt".into());
    }
    args.push("--stream".into());
    spawn_stream(cfg, args, cancel, tx);
}

pub fn spawn_uninstall(
    cfg: AppConfig,
    keep_bt: bool,
    delete_empty_cl: bool,
    compile_after: bool,
    cancel: CancelHandle,
    tx: Sender<SkillTestEvent>,
) {
    let mut args = base_args(&cfg);
    args.push("uninstall".into());
    if !keep_bt {
        args.push("--no-keep-bt".into());
    }
    if !delete_empty_cl {
        args.push("--no-delete-cl".into());
    }
    if !compile_after {
        args.push("--no-compile".into());
    }
    args.push("--stream".into());
    spawn_stream(cfg, args, cancel, tx);
}

fn spawn_stream(
    cfg: AppConfig,
    args: Vec<String>,
    cancel: CancelHandle,
    tx: Sender<SkillTestEvent>,
) {
    let last_res: std::sync::Arc<std::sync::Mutex<Result<String, String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Ok("操作完成".into())));
    let res_cb = std::sync::Arc::clone(&last_res);
    let tx_line = tx.clone();

    spawn_python_stream(
        cfg,
        "skill_test/xyy_skill_test.py".into(),
        args,
        false,
        cancel,
        move |line| {
            if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                let ev = v.get("event").and_then(|x| x.as_str()).unwrap_or("");
                match ev {
                    "log" => {
                        let lvl = v.get("level").and_then(|x| x.as_str()).unwrap_or("INFO");
                        let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("");
                        let ts = v.get("ts").and_then(|x| x.as_str()).unwrap_or("");
                        let _ = tx_line.send(SkillTestEvent::StreamLog(format!("[{ts}] [{lvl}] {msg}")));
                    }
                    "progress" => {
                        if let Ok(p) = serde_json::from_value::<SkillTestProgress>(v) {
                            let _ = tx_line.send(SkillTestEvent::StreamProgress(p));
                        }
                    }
                    "result" => {
                        let ok = v
                            .get("success")
                            .or_else(|| v.get("ok"))
                            .and_then(|x| x.as_bool())
                            .unwrap_or(false);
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
                    _ => {
                        let _ = tx_line.send(SkillTestEvent::StreamLog(line));
                    }
                }
            } else if !line.trim().is_empty() {
                let _ = tx_line.send(SkillTestEvent::StreamLog(line));
            }
        },
        move |exit_res| {
            let final_res = match exit_res {
                Ok(_) => last_res.lock().ok().map(|g| g.clone()).unwrap_or(Ok("操作完成".into())),
                Err(e) => Err(e),
            };
            let _ = tx.send(SkillTestEvent::StreamDone(final_res));
        },
    );
}
