use crate::config::AppConfig;
use crate::python_bridge::{hide_console, run_python_blocking, spawn_python_stream, CancelHandle};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct BinFileStatus {
    pub exists: bool,
    pub size: i64,
    pub mtime: String,
    pub writable: bool,
    pub touched: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PendingExcelCl {
    pub cl: String,
    pub description: String,
    pub big_excels: Vec<String>,
    pub small_excels: Vec<String>,
    pub other_count: i32,
    pub has_data_bytes: bool,
    pub total_files: i32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SheetInfo {
    pub sheet_name: String,
    pub table_name: String,
    pub small_path: String,
    pub small_exists: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct WorkbookInfo {
    pub name: String,
    pub path: String,
    pub rel_path: String,
    pub category: String,
    pub sheets: Vec<SheetInfo>,
    pub checked_out: Option<bool>,
    pub checked_out_cl: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ExporterScanResult {
    pub env: HashMap<String, String>,
    pub bincmd_ready: bool,
    pub bincmd_status: String,
    pub bin_files: HashMap<String, BinFileStatus>,
    pub pending_cls: Vec<PendingExcelCl>,
    pub workbooks: Vec<WorkbookInfo>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SyncItem {
    #[serde(rename = "depotFile")]
    pub depot_file: String,
    #[serde(rename = "clientFile")]
    pub client_file: String,
    #[serde(rename = "haveRev")]
    pub have_rev: String,
    #[serde(rename = "headRev")]
    pub head_rev: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SyncCheckResult {
    pub up_to_date: Vec<SyncItem>,
    pub stale: Vec<SyncItem>,
    pub untracked: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct BinToolsResult {
    pub success: bool,
    pub returncode: i32,
    pub fatal_errors: Vec<String>,
    pub check_errors: Vec<String>,
    pub check_error_details: Vec<String>,
    pub warnings: Option<Vec<String>>,
    pub generated_bytes: HashMap<String, BinFileStatus>,
    pub elapsed: f64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ExporterRunResult {
    pub success: bool,
    pub cl: Option<String>,
    pub sync_check: SyncCheckResult,
    pub bintools: Option<BinToolsResult>,
    pub checked_out_cl: Option<String>,
    pub fatal_errors: Vec<String>,
    pub elapsed: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BinToolsDiagnostic {
    pub category: String,
    pub table_name: String,
    pub detail: String,
    pub is_error: bool,
}

impl BinToolsDiagnostic {
    pub fn formatted_line(&self) -> String {
        format!("[{}] {} → {}", self.category, self.table_name, self.detail)
    }
}

/// Port of Swift `BinToolsLogParser`: parses `BinCmd --watch` / `BinCmd` stdout into structured diagnostics.
#[derive(Debug, Default)]
pub struct BinToolsLogParser {
    in_build_log: bool,
    current_cat: String,
    pending_file: String,
    pending_tag: String,
    last_table: String,
    seen: HashSet<String>,
    pub diagnostics: Vec<BinToolsDiagnostic>,
}

const FATAL_MARKERS: &[&str] = &[
    "无法创建文件",
    "无法写入",
    "Can't Open Config File",
    "Unhandled exception",
    "Fatal error",
    "生成client bianray bin遇到错误",
];

impl BinToolsLogParser {
    pub fn reset(&mut self) {
        self.in_build_log = false;
        self.current_cat.clear();
        self.pending_file.clear();
        self.pending_tag.clear();
        self.last_table.clear();
        self.seen.clear();
        self.diagnostics.clear();
    }

    pub fn feed_line(&mut self, raw: &str) {
        let mut s = raw.trim_end_matches(&['\r', '\n'][..]);
        // Strip outer `xyy_exporter.py` stream wrapper ("  | ") without erasing inner tree indentation.
        if let Some(rest) = s.strip_prefix("  | ") {
            s = rest;
        }
        let trimmed = s.trim();
        if trimmed == "bat Error" || trimmed == "| bat Error" {
            return;
        }

        if !self.in_build_log {
            if trimmed == "构建日志:" {
                self.in_build_log = true;
                self.current_cat.clear();
                self.pending_file.clear();
                self.pending_tag.clear();
                self.last_table.clear();
                return;
            }
            for marker in FATAL_MARKERS {
                if s.contains(marker) {
                    let table = s
                        .split_once("table name = ")
                        .map(|(_, r)| r.split_whitespace().next().unwrap_or("BinTools").to_string())
                        .unwrap_or_else(|| "BinTools".to_string());
                    self.push_diag("致命错误", &table, trimmed, true);
                    return;
                }
            }
            return;
        }

        if trimmed.is_empty() || trimmed.starts_with("Time Cost[") || trimmed.starts_with("Last MakeBin") {
            self.flush_pending("");
            self.in_build_log = false;
            return;
        }

        if let Some(pos) = s.find("| ") {
            let prefix = &s[..pos];
            if prefix.bytes().all(|b| b == b' ') {
                let indent = prefix.len();
                let text = s[pos + 2..].trim();
                if indent < 4 {
                    self.flush_pending("");
                    self.last_table.clear();
                    self.current_cat = text
                        .split_once('(')
                        .map(|(l, _)| l.trim())
                        .unwrap_or(text)
                        .to_string();
                } else if indent < 8 {
                    self.flush_pending("");
                    self.last_table.clear();
                    if looks_like_path(text) {
                        self.pending_file = text.to_string();
                    } else {
                        self.pending_tag = text.to_string();
                    }
                } else {
                    if !self.pending_file.is_empty() {
                        self.flush_pending(text);
                    } else if looks_like_path(text) {
                        self.pending_file = text.to_string();
                    } else {
                        let table_part = if !self.pending_tag.is_empty() {
                            self.pending_tag.clone()
                        } else if !self.last_table.is_empty() {
                            self.last_table.clone()
                        } else {
                            "表检查".to_string()
                        };
                        self.last_table = table_part.clone();
                        let cat = if self.current_cat.is_empty() {
                            "校验".to_string()
                        } else {
                            self.current_cat.clone()
                        };
                        let is_err = !cat.contains("警告") && !cat.to_ascii_lowercase().contains("warn");
                        self.push_diag(&cat, &table_part, text, is_err);
                    }
                }
                return;
            }
        }

        self.flush_pending(trimmed);
    }

    pub fn finish(&mut self) {
        self.flush_pending("");
        self.in_build_log = false;
    }

    fn flush_pending(&mut self, detail: &str) {
        if self.pending_file.is_empty() && self.pending_tag.is_empty() {
            return;
        }
        let table = if !self.pending_file.is_empty() {
            Path::new(&self.pending_file)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&self.pending_file)
                .to_string()
        } else {
            self.pending_tag.clone()
        };
        if !detail.is_empty() {
            self.last_table = table.clone();
            let cat = if self.current_cat.is_empty() {
                "校验".to_string()
            } else {
                self.current_cat.clone()
            };
            let is_err = !cat.contains("警告") && !cat.to_ascii_lowercase().contains("warn");
            self.push_diag(&cat, &table, detail, is_err);
        }
        self.pending_file.clear();
        self.pending_tag.clear();
    }

    fn push_diag(&mut self, cat: &str, table: &str, detail: &str, is_error: bool) {
        let diag = BinToolsDiagnostic {
            category: cat.to_string(),
            table_name: table.to_string(),
            detail: detail.to_string(),
            is_error,
        };
        let key = diag.formatted_line();
        if self.seen.insert(key) {
            self.diagnostics.push(diag);
        }
    }
}

fn looks_like_path(s: &str) -> bool {
    let low = s.to_ascii_lowercase();
    low.contains(".xlsx") || low.contains(".xls") || low.contains(".xml") || s.contains('/') || s.contains('\\')
}

/// Parse preformatted `"[cat] table → detail"` strings emitted by `xyy_exporter.py`.
pub fn parse_preformatted_diag(line: &str, is_error: bool) -> BinToolsDiagnostic {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((cat, after)) = rest.split_once(']') {
            let after = after.trim();
            if let Some((tbl, det)) = after.split_once('→') {
                return BinToolsDiagnostic {
                    category: cat.trim().to_string(),
                    table_name: tbl.trim().to_string(),
                    detail: det.trim().to_string(),
                    is_error,
                };
            }
            return BinToolsDiagnostic {
                category: cat.trim().to_string(),
                table_name: "BinTools".to_string(),
                detail: after.to_string(),
                is_error,
            };
        }
    }
    BinToolsDiagnostic {
        category: if is_error { "错误" } else { "警告" }.to_string(),
        table_name: "BinTools".to_string(),
        detail: trimmed.to_string(),
        is_error,
    }
}

pub enum ExporterEvent {
    ScanDone(Result<ExporterScanResult, String>),
    Log(String),
    PipelineDone(Result<ExporterRunResult, String>),
    BinToolsDone(Result<BinToolsResult, String>),
    WatchState(WatchState),
    WatchLog(String),
    WatchDiags(Vec<BinToolsDiagnostic>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WatchState {
    Stopped,
    Starting,
    Watching,
    Building,
}

/// Live `BinCmd.exe --watch` service controller.
#[derive(Default)]
pub struct BinToolsWatchHandle {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    pid: Arc<Mutex<Option<u32>>>,
}

impl BinToolsWatchHandle {
    pub fn start(&self, bincmd_exe: String, tx: Sender<ExporterEvent>) -> Result<(), String> {
        let exe_path = Path::new(&bincmd_exe);
        if !exe_path.is_file() {
            return Err(format!("未找到 BinCmd 可执行文件: {bincmd_exe}"));
        }
        let dir = exe_path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut cmd = Command::new(exe_path);
        cmd.arg("--watch")
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_console(&mut cmd);

        let mut child = cmd.spawn().map_err(|e| format!("启动 BinCmd --watch 失败: {e}"))?;
        let pid = child.id();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();

        if let Ok(mut g) = self.stdin.lock() {
            *g = stdin;
        }
        if let Ok(mut g) = self.pid.lock() {
            *g = Some(pid);
        }

        let _ = tx.send(ExporterEvent::WatchState(WatchState::Starting));
        let stdin_ref = Arc::clone(&self.stdin);
        let pid_ref = Arc::clone(&self.pid);

        thread::spawn(move || {
            let mut parser = BinToolsLogParser::default();
            if let Some(out) = stdout {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    if line.contains("[WATCH_READY]") {
                        let _ = tx.send(ExporterEvent::WatchState(WatchState::Watching));
                        let _ = tx.send(ExporterEvent::WatchLog("[OK] BinTools 监听已就绪".into()));
                    } else if line.contains("[WATCH_BUILD_START]") {
                        parser.reset();
                        let _ = tx.send(ExporterEvent::WatchState(WatchState::Building));
                        let _ = tx.send(ExporterEvent::WatchLog("[...] 检测到改表，正在自动构建...".into()));
                    } else if line.contains("[WATCH_BUILD_DONE]") {
                        parser.finish();
                        let diags = parser.diagnostics.clone();
                        let errs = diags.iter().filter(|d| d.is_error).count();
                        let _ = tx.send(ExporterEvent::WatchDiags(diags));
                        let _ = tx.send(ExporterEvent::WatchState(WatchState::Watching));
                        let _ = tx.send(ExporterEvent::WatchLog(if errs == 0 {
                            "[OK] 自动导表完成，零错误".into()
                        } else {
                            format!("[FAIL] 自动导表完成，发现 {errs} 项错误")
                        }));
                    } else {
                        parser.feed_line(&line);
                        if !line.trim().is_empty() && line.trim() != "| bat Error" {
                            let _ = tx.send(ExporterEvent::WatchLog(line));
                        }
                    }
                }
            }
            let _ = child.wait();
            if let Ok(mut g) = stdin_ref.lock() {
                *g = None;
            }
            if let Ok(mut g) = pid_ref.lock() {
                *g = None;
            }
            let _ = tx.send(ExporterEvent::WatchState(WatchState::Stopped));
        });
        Ok(())
    }

    pub fn trigger_run(&self) {
        if let Ok(mut g) = self.stdin.lock() {
            if let Some(s) = g.as_mut() {
                let _ = s.write_all(b"run\n");
                let _ = s.flush();
            }
        }
    }

    pub fn stop(&self) {
        if let Ok(mut g) = self.stdin.lock() {
            if let Some(mut s) = g.take() {
                let _ = s.write_all(b"quit\n");
                let _ = s.flush();
            }
        }
        if let Ok(mut g) = self.pid.lock() {
            if let Some(pid) = g.take() {
                thread::spawn(move || {
                    thread::sleep(std::time::Duration::from_millis(800));
                    crate::python_bridge::terminate_pid(pid);
                });
            }
        }
    }
}

pub fn spawn_scan(cfg: AppConfig, tx: Sender<ExporterEvent>) {
    thread::spawn(move || {
        let mut args = Vec::new();
        let ws = cfg.workspace_root();
        if !ws.is_empty() {
            args.extend(["--workspace".into(), ws]);
        }
        args.extend(["scan".into(), "--json".into()]);
        let res = run_python_blocking(&cfg, "exporter/xyy_exporter.py", &args).and_then(|(_c, out, err)| {
            serde_json::from_str::<ExporterScanResult>(out.trim())
                .map_err(|e| format!("解析导表扫描结果失败: {e} | {err}"))
        });
        let _ = tx.send(ExporterEvent::ScanDone(res));
    });
}

pub fn spawn_pipeline(
    cfg: AppConfig,
    tables: BTreeMap<String, Vec<String>>,
    skip_bintools: bool,
    checkout_cl: Option<String>,
    cl_desc: String,
    ignore_stale: bool,
    cancel: CancelHandle,
    tx: Sender<ExporterEvent>,
) {
    let mut args = Vec::new();
    let ws = cfg.workspace_root();
    if !ws.is_empty() {
        args.extend(["--workspace".into(), ws]);
    }
    args.push("run-pipeline".into());
    if !tables.is_empty() {
        if let Ok(json_str) = serde_json::to_string(&tables) {
            args.extend(["--tables-json".into(), json_str]);
        }
    } else {
        args.push("--bintools-only".into());
    }
    if skip_bintools {
        args.push("--skip-bintools".into());
    }
    if let Some(cl) = checkout_cl {
        if !cl.trim().is_empty() {
            args.extend(["--checkout-cl".into(), cl]);
            if !cl_desc.trim().is_empty() {
                args.extend(["--cl-desc".into(), cl_desc]);
            }
        }
    }
    if ignore_stale {
        args.push("--ignore-stale".into());
    }
    args.extend(["--stream".into(), "--json".into()]);

    let result_slot: Arc<Mutex<Option<ExporterRunResult>>> = Arc::new(Mutex::new(None));
    let slot_cb = Arc::clone(&result_slot);
    let tx_line = tx.clone();

    spawn_python_stream(
        cfg,
        "exporter/xyy_exporter.py".into(),
        args,
        false,
        cancel,
        move |line| {
            if let Some(json_part) = line.strip_prefix("__JSON_RESULT__=") {
                if let Ok(parsed) = serde_json::from_str::<ExporterRunResult>(json_part) {
                    if let Ok(mut g) = slot_cb.lock() {
                        *g = Some(parsed);
                    }
                }
            } else {
                let _ = tx_line.send(ExporterEvent::Log(line));
            }
        },
        move |exit_res| {
            let final_res = match exit_res {
                Ok(_code) => result_slot
                    .lock()
                    .ok()
                    .and_then(|mut g| g.take())
                    .ok_or_else(|| "未收到导表结构化结果".to_string()),
                Err(e) => Err(e),
            };
            let _ = tx.send(ExporterEvent::PipelineDone(final_res));
        },
    );
}

pub fn spawn_bintools_only(cfg: AppConfig, server_mode: bool, cancel: CancelHandle, tx: Sender<ExporterEvent>) {
    let mut args = Vec::new();
    let ws = cfg.workspace_root();
    if !ws.is_empty() {
        args.extend(["--workspace".into(), ws]);
    }
    args.push("run-bintools".into());
    if server_mode {
        args.push("--server".into());
    }
    args.extend(["--stream".into(), "--json".into()]);

    let result_slot: Arc<Mutex<Option<BinToolsResult>>> = Arc::new(Mutex::new(None));
    let slot_cb = Arc::clone(&result_slot);
    let tx_line = tx.clone();

    spawn_python_stream(
        cfg,
        "exporter/xyy_exporter.py".into(),
        args,
        false,
        cancel,
        move |line| {
            if let Some(json_part) = line.strip_prefix("__JSON_RESULT__=") {
                if let Ok(parsed) = serde_json::from_str::<BinToolsResult>(json_part) {
                    if let Ok(mut g) = slot_cb.lock() {
                        *g = Some(parsed);
                    }
                }
            } else {
                let _ = tx_line.send(ExporterEvent::Log(line));
            }
        },
        move |exit_res| {
            let final_res = match exit_res {
                Ok(_code) => result_slot
                    .lock()
                    .ok()
                    .and_then(|mut g| g.take())
                    .ok_or_else(|| "未收到 BinTools 结果".to_string()),
                Err(e) => Err(e),
            };
            let _ = tx.send(ExporterEvent::BinToolsDone(final_res));
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bintools_parser_extracts_errors_and_fatal() {
        let mut p = BinToolsLogParser::default();
        p.feed_line("  | 构建日志:");
        p.feed_line("  | | 检查错误(1)");
        p.feed_line("  |     | ResSpellNew.xlsx");
        p.feed_line("  |         | [Sheet:ResSpellNew] Row 12: invalid id");
        p.feed_line("  | Time Cost[1.2s]");
        p.feed_line("Fatal error table name = ResBuff");
        p.finish();
        assert_eq!(p.diagnostics.len(), 2);
        assert_eq!(p.diagnostics[0].category, "检查错误");
        assert_eq!(p.diagnostics[1].category, "致命错误");
        assert_eq!(p.diagnostics[1].table_name, "ResBuff");
    }
}
