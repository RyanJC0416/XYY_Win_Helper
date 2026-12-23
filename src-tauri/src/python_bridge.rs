use crate::config::AppConfig;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Apply Windows CREATE_NO_WINDOW flag so background CLI tools never flash black cmd windows.
pub fn hide_console(cmd: &mut Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Locate the `resources/` directory next to the executable (or in CWD during `cargo run`).
pub fn resources_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join("resources");
            if beside.is_dir() {
                return beside;
            }
            // In src-tauri/target/debug or target/release during dev
            if let Some(p1) = dir.parent().and_then(|p| p.parent()) {
                let dev_res = p1.join("resources");
                if dev_res.is_dir() {
                    return dev_res;
                }
                if let Some(p2) = p1.parent() {
                    let root_res = p2.join("resources");
                    if root_res.is_dir() {
                        return root_res;
                    }
                }
            }
        }
    }
    PathBuf::from("resources")
}

/// Locate Python executable: user override -> bundled `python/python.exe` -> system PATH.
pub fn find_python_binary(cfg: &AppConfig) -> String {
    let custom = cfg.python_binary.trim();
    if !custom.is_empty() && Path::new(custom).is_file() {
        return custom.to_string();
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in &["python/python.exe", "python/python3", "python/bin/python3"] {
                let cand = dir.join(rel);
                if cand.is_file() {
                    return cand.to_string_lossy().to_string();
                }
            }
        }
    }

    #[cfg(windows)]
    {
        for name in &["python.exe", "python", "py"] {
            if is_cmd_available(name) {
                return (*name).to_string();
            }
        }
        "python.exe".to_string()
    }
    #[cfg(not(windows))]
    {
        "python3".to_string()
    }
}

#[cfg(windows)]
fn is_cmd_available(name: &str) -> bool {
    let mut cmd = Command::new("where");
    cmd.arg(name).stdout(Stdio::null()).stderr(Stdio::null());
    hide_console(&mut cmd);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

/// Build a Python command with UTF-8 stdio + P4 environment variables injected.
pub fn build_python_command(cfg: &AppConfig, script_rel: &str, args: &[String]) -> Result<Command, String> {
    let script_path = resources_dir().join(script_rel);
    if !script_path.is_file() {
        return Err(format!("找不到后端脚本: {}", script_path.display()));
    }
    let py = find_python_binary(cfg);
    let mut cmd = Command::new(&py);
    cmd.arg("-X").arg("utf8").arg("-u").arg(&script_path);
    cmd.args(args);

    cmd.env("PYTHONUTF8", "1");
    cmd.env("PYTHONIOENCODING", "utf-8");
    cmd.env("P4CHARSET", "utf8");

    let ws = cfg.workspace_root();
    if !ws.is_empty() {
        cmd.env("XYY_WORKSPACE", &ws);
    }
    if !cfg.p4_binary.trim().is_empty() {
        cmd.env("XYY_P4_BINARY", cfg.p4_binary.trim());
    }
    if !cfg.p4_port.trim().is_empty() {
        cmd.env("P4PORT", cfg.p4_port.trim());
    }
    if !cfg.p4_client.trim().is_empty() {
        cmd.env("P4CLIENT", cfg.p4_client.trim());
    }
    if !cfg.p4_user.trim().is_empty() {
        cmd.env("P4USER", cfg.p4_user.trim());
    }
    if !cfg.p4_password.trim().is_empty() {
        cmd.env("P4PASSWD", cfg.p4_password.trim());
        let tickets = AppConfig::app_data_dir().join("p4tickets");
        cmd.env("P4TICKETS", tickets);
    }

    hide_console(&mut cmd);
    Ok(cmd)
}

/// Run a Python backend synchronously and return `(exit_code, stdout, stderr)`.
pub fn run_python_blocking(cfg: &AppConfig, script_rel: &str, args: &[String]) -> Result<(i32, String, String), String> {
    let mut cmd = build_python_command(cfg, script_rel, args)?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = cmd.output().map_err(|e| format!("启动 Python 失败 ({e})，请确认已安装或内置 Python 3.9+"))?;
    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((code, stdout, stderr))
}

/// Handle allowing UI code to cancel an in-flight streaming Python task.
#[derive(Clone, Default)]
pub struct CancelHandle {
    inner: Arc<Mutex<Option<ChildHandle>>>,
}

struct ChildHandle {
    pid: u32,
    stdin: Option<std::process::ChildStdin>,
}

impl CancelHandle {
    pub fn new() -> Self {
        Self::default()
    }

    /// Gracefully ask script to cancel via stdin JSON if enabled, then force terminate.
    /// Returns `true` if a running child process was found and signaled/terminated.
    pub fn cancel(&self, send_json_cancel: bool) -> bool {
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(mut handle) = guard.take() {
                if send_json_cancel {
                    if let Some(mut stdin) = handle.stdin.take() {
                        let _ = stdin.write_all(b"{\"action\":\"cancel\"}\n");
                        let _ = stdin.flush();
                    }
                    let pid = handle.pid;
                    thread::spawn(move || {
                        thread::sleep(std::time::Duration::from_millis(3000));
                        terminate_pid(pid);
                    });
                } else {
                    terminate_pid(handle.pid);
                }
                return true;
            }
        }
        false
    }

    fn attach(&self, child: &mut Child, keep_stdin: bool) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = Some(ChildHandle {
                pid: child.id(),
                stdin: if keep_stdin { child.stdin.take() } else { None },
            });
        }
    }

    fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = None;
        }
    }
}

pub fn terminate_pid(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/PID", &pid.to_string(), "/T"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_console(&mut cmd);
        let _ = cmd.status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Spawn a streaming Python script on a background thread, forwarding each stdout line to `on_line`.
pub fn spawn_python_stream<F, D>(
    cfg: AppConfig,
    script_rel: String,
    args: Vec<String>,
    keep_stdin: bool,
    cancel: CancelHandle,
    mut on_line: F,
    on_done: D,
) where
    F: FnMut(String) + Send + 'static,
    D: FnOnce(Result<i32, String>) + Send + 'static,
{
    thread::spawn(move || {
        let mut cmd = match build_python_command(&cfg, &script_rel, &args) {
            Ok(c) => c,
            Err(e) => {
                on_done(Err(e));
                return;
            }
        };
        cmd.stdin(if keep_stdin { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                on_done(Err(format!("启动后端进程失败: {e}")));
                return;
            }
        };
        cancel.attach(&mut child, keep_stdin);

        let stderr_pipe = child.stderr.take();
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        let stderr_clone = Arc::clone(&stderr_buf);
        let stderr_thread = thread::spawn(move || {
            if let Some(err) = stderr_pipe {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut s) = stderr_clone.lock() {
                        if !s.is_empty() {
                            s.push('\n');
                        }
                        s.push_str(&line);
                    }
                }
            }
        });

        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                on_line(line);
            }
        }

        let status = child.wait();
        let _ = stderr_thread.join();
        cancel.clear();

        match status {
            Ok(st) => {
                let code = st.code().unwrap_or(-1);
                if code != 0 {
                    if let Ok(err) = stderr_buf.lock() {
                        if !err.trim().is_empty() {
                            on_line(format!("[stderr] {}", err.trim()));
                        }
                    }
                }
                on_done(Ok(code));
            }
            Err(e) => on_done(Err(format!("等待后端进程异常: {e}"))),
        }
    });
}
