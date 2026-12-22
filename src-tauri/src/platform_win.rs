#[cfg(windows)]
use crate::python_bridge::hide_console;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Debug, Clone, Serialize)]
pub struct UnityProcessInfo {
    pub pid: u32,
    pub command_line: String,
}

#[derive(Debug, Clone)]
pub struct LingshuToolDef {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub exe_name: &'static str,
    pub rel_dir: &'static str,
}

pub const LINGSHU_TOOLS: &[LingshuToolDef] = &[
    LingshuToolDef {
        title: "QA 御令台 (原版)",
        subtitle: "GM 指令 · NPC 调试 · 实时监控",
        exe_name: "QAGMPanel.exe",
        rel_dir: "client/dev/tools/qagm/Build",
    },
    LingshuToolDef {
        title: "PSP 打版本 (原版)",
        subtitle: "服务器版本构建 · 资源检查",
        exe_name: "PSP_CS.exe",
        rel_dir: "client/dev/design/tools/psp_cs",
    },
];

/// Reveal a file or directory in Windows Explorer (or Finder on macOS).
pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err(format!("路径不存在: {path}"));
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("explorer");
        if p.is_file() {
            cmd.arg(format!("/select,{}", path));
        } else {
            cmd.arg(path);
        }
        cmd.spawn().map_err(|e| format!("打开资源管理器失败: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        if p.is_file() {
            cmd.arg("-R").arg(path);
        } else {
            cmd.arg(path);
        }
        cmd.spawn().map_err(|e| format!("打开访达失败: {e}"))?;
        Ok(())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        open::that(path).map_err(|e| format!("打开目录失败: {e}"))
    }
}

/// Open a URL or file with the OS default handler.
pub fn open_external(target: &str) -> Result<(), String> {
    open::that(target).map_err(|e| format!("打开失败: {e}"))
}

/// Redact sensitive CLI tokens (e.g. `-accessToken`, `-hubSessionId`) and extract readable summary.
fn sanitize_unity_cmdline(raw: &str) -> String {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    let mut role = "Unity Editor";
    let mut project = String::new();
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i];
        if t.eq_ignore_ascii_case("-name") && i + 1 < tokens.len() {
            role = tokens[i + 1];
            i += 2;
            continue;
        }
        if t.eq_ignore_ascii_case("-projectpath") && i + 1 < tokens.len() {
            project = tokens[i + 1].to_string();
            i += 2;
            continue;
        }
        i += 1;
    }
    if !project.is_empty() {
        format!("[{role}] {project}")
    } else {
        format!("[{role}]")
    }
}

/// List running Unity.exe editor processes on Windows (or Unity on macOS dev).
pub fn list_unity_processes() -> Vec<UnityProcessInfo> {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_Process -Filter \"Name='Unity.exe'\" | ForEach-Object { \"$($_.ProcessId)`t$($_.CommandLine)\" }",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        hide_console(&mut cmd);
        if let Ok(out) = cmd.output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut list = Vec::new();
            for line in text.lines() {
                if let Some((pid_s, cmdline)) = line.split_once('\t') {
                    let cmd_trim = cmdline.trim();
                    let low = cmd_trim.to_ascii_lowercase();
                    if low.contains("-batchmode") || low.contains("assetimportworker") {
                        continue;
                    }
                    if let Ok(pid) = pid_s.trim().parse::<u32>() {
                        list.push(UnityProcessInfo {
                            pid,
                            command_line: sanitize_unity_cmdline(cmd_trim),
                        });
                    }
                }
            }
            return list;
        }
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("ps");
        cmd.args(["-axo", "pid=,command="])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Ok(out) = cmd.output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut list = Vec::new();
            for line in text.lines() {
                let s = line.trim();
                let is_editor = (s.contains("/Contents/MacOS/Unity ") || s.ends_with("/Contents/MacOS/Unity"))
                    && !s.contains("Unity Hub")
                    && !s.contains("Licensing")
                    && !s.contains("-batchmode")
                    && !s.contains("AssetImportWorker");
                if is_editor {
                    let mut it = s.splitn(2, char::is_whitespace);
                    if let (Some(pid_s), Some(rest)) = (it.next(), it.next()) {
                        if let Ok(pid) = pid_s.trim().parse::<u32>() {
                            list.push(UnityProcessInfo {
                                pid,
                                command_line: sanitize_unity_cmdline(rest.trim()),
                            });
                        }
                    }
                }
            }
            return list;
        }
        Vec::new()
    }
}

pub fn kill_process(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/PID", &pid.to_string(), "/T"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        hide_console(&mut cmd);
        let out = cmd.output().map_err(|e| format!("taskkill 失败: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(not(windows))]
    {
        let out = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output()
            .map_err(|e| format!("kill 失败: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

/// Clean Unity's `Temp` directory (refuses if Unity.exe is currently running).
pub fn clean_unity_temp(unity_project: &str) -> Result<String, String> {
    if unity_project.trim().is_empty() {
        return Err("请先在设置中配置 Unity 工程目录".to_string());
    }
    let procs = list_unity_processes();
    if !procs.is_empty() {
        return Err(format!("检测到 {} 个 Unity 进程仍在运行，请先关闭 Unity 再清理 Temp。", procs.len()));
    }
    let temp_dir = Path::new(unity_project).join("Temp");
    if !temp_dir.exists() {
        return Ok("Temp 目录本就为空，无需清理".to_string());
    }
    fs::remove_dir_all(&temp_dir).map_err(|e| format!("清理 Temp 失败: {e}"))?;
    Ok(format!("已清理 {}", temp_dir.display()))
}

/// Launch a native Windows tool from the workspace Lingshu toolbox.
pub fn launch_lingshu_tool(workspace: &str, tool: &LingshuToolDef) -> Result<String, String> {
    if workspace.trim().is_empty() {
        return Err("请先配置工作区路径".to_string());
    }
    let dir = Path::new(workspace).join(tool.rel_dir);
    let exe = dir.join(tool.exe_name);
    if !exe.is_file() {
        return Err(format!("未找到工具程序: {}", exe.display()));
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new(&exe);
        cmd.current_dir(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x00000008 | 0x00000200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        cmd.spawn().map_err(|e| format!("启动 {} 失败: {e}", tool.exe_name))?;
        Ok(format!("已启动 {}", tool.title))
    }
    #[cfg(not(windows))]
    {
        Err(format!("{} 仅支持在 Windows 原生启动（路径已验证存在：{}）", tool.exe_name, exe.display()))
    }
}

/// Check if a Lingshu tool exe exists under workspace.
pub fn lingshu_tool_path(workspace: &str, tool: &LingshuToolDef) -> PathBuf {
    Path::new(workspace).join(tool.rel_dir).join(tool.exe_name)
}

/// Auto-detect Unity.exe on Windows (matching ProjectVersion.txt if available).
pub fn detect_unity_editor_binary(unity_project: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let mut expected_ver = String::new();
        if !unity_project.trim().is_empty() {
            let ver_file = Path::new(unity_project)
                .join("ProjectSettings")
                .join("ProjectVersion.txt");
            if let Ok(txt) = fs::read_to_string(ver_file) {
                for line in txt.lines() {
                    if let Some(v) = line.strip_prefix("m_EditorVersion:") {
                        expected_ver = v.trim().to_string();
                        break;
                    }
                }
            }
        }

        // 1. Check Unity Hub registry (%APPDATA%\UnityHub\editors-v2.json & secondaryInstallPath.json)
        let mut hub_roots: Vec<PathBuf> = vec![PathBuf::from(r"C:\Program Files\Unity\Hub\Editor")];
        if let Ok(appdata) = std::env::var("APPDATA") {
            let hub_cfg_dir = PathBuf::from(&appdata).join("UnityHub");
            let editors_v2 = hub_cfg_dir.join("editors-v2.json");
            if let Ok(raw) = fs::read_to_string(&editors_v2) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}')) {
                    if let Some(arr) = v.get("data").and_then(|d| d.as_array()) {
                        let mut first_valid: Option<String> = None;
                        for entry in arr {
                            let ver = entry.get("version").and_then(|x| x.as_str()).unwrap_or("");
                            let locs = entry.get("location").and_then(|x| x.as_array());
                            if let Some(locs) = locs {
                                for loc in locs {
                                    if let Some(p_str) = loc.as_str() {
                                        let p = Path::new(p_str);
                                        if p.is_file() {
                                            if !expected_ver.is_empty() && ver.eq_ignore_ascii_case(&expected_ver) {
                                                return Some(p.to_string_lossy().to_string());
                                            }
                                            if first_valid.is_none() {
                                                first_valid = Some(p.to_string_lossy().to_string());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(found) = first_valid {
                            // Keep searching hub roots only if an exact version match might exist there
                            if expected_ver.is_empty() {
                                return Some(found);
                            }
                            let exact_in_default = Path::new(r"C:\Program Files\Unity\Hub\Editor")
                                .join(&expected_ver)
                                .join("Editor")
                                .join("Unity.exe");
                            if exact_in_default.is_file() {
                                return Some(exact_in_default.to_string_lossy().to_string());
                            }
                            return Some(found);
                        }
                    }
                }
            }
            let sec_path = hub_cfg_dir.join("secondaryInstallPath.json");
            if let Ok(raw) = fs::read_to_string(&sec_path) {
                if let Ok(dir) = serde_json::from_str::<String>(raw.trim_start_matches('\u{feff}')) {
                    let trimmed = dir.trim();
                    if !trimmed.is_empty() {
                        hub_roots.insert(0, PathBuf::from(trimmed));
                    }
                }
            }
        }

        // 2. Scan Unity Hub editor roots (exact version first, then newest)
        if !expected_ver.is_empty() {
            for root in &hub_roots {
                let exact = root.join(&expected_ver).join("Editor").join("Unity.exe");
                if exact.is_file() {
                    return Some(exact.to_string_lossy().to_string());
                }
            }
        }
        for root in &hub_roots {
            if let Ok(entries) = fs::read_dir(root) {
                let mut found: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path().join("Editor").join("Unity.exe"))
                    .filter(|p| p.is_file())
                    .collect();
                found.sort();
                if let Some(last) = found.pop() {
                    return Some(last.to_string_lossy().to_string());
                }
            }
        }
        let fallback = Path::new(r"C:\Program Files\Unity\Editor\Unity.exe");
        if fallback.is_file() {
            return Some(fallback.to_string_lossy().to_string());
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = unity_project;
        let mac = Path::new("/Applications/Unity/Unity.app/Contents/MacOS/Unity");
        if mac.is_file() {
            Some(mac.to_string_lossy().to_string())
        } else {
            None
        }
    }
}

/// Launch Unity Editor on the configured project.
pub fn launch_unity_editor(unity_project: &str, unity_binary: &str) -> Result<String, String> {
    if unity_project.trim().is_empty() || !Path::new(unity_project).is_dir() {
        return Err(format!("Unity 工程目录不存在: {unity_project}"));
    }
    let exe = if !unity_binary.trim().is_empty() && Path::new(unity_binary).is_file() {
        unity_binary.to_string()
    } else {
        detect_unity_editor_binary(unity_project)
            .ok_or_else(|| "未找到 Unity.exe，请在设置中手动指定 Unity 编辑器路径".to_string())?
    };

    let mut cmd = Command::new(&exe);
    cmd.args(["-projectPath", unity_project])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(0x00000008 | 0x00000200);
    }
    cmd.spawn().map_err(|e| format!("启动 Unity 失败: {e}"))?;
    Ok(format!("已启动 Unity 打开 {}", unity_project))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerLogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerLogEntry {
    pub level: PlayerLogLevel,
    pub message: String,
    pub detail: String,
}

/// Parse Unity `Player.log` content into structured console entries (grouping stack traces).
pub fn parse_player_log_entries(content: &str, max_entries: usize) -> Vec<PlayerLogEntry> {
    let mut entries: Vec<PlayerLogEntry> = Vec::new();
    for raw in content.lines() {
        let line = raw.trim_end();
        if line.is_empty() {
            continue;
        }
        let is_stack = line.starts_with("  at ")
            || line.starts_with("\tat ")
            || line.starts_with("UnityEngine.")
            || line.starts_with("0x0000")
            || (line.contains("(at ") && line.contains(".cs:"));

        if is_stack {
            if let Some(last) = entries.last_mut() {
                if !last.detail.is_empty() {
                    last.detail.push('\n');
                }
                last.detail.push_str(line);
                continue;
            }
        }

        let low = line.to_ascii_lowercase();
        let level = if low.contains("exception")
            || low.contains("error:")
            || low.contains("[error]")
            || low.contains("nullreference")
            || low.contains("crash")
            || low.contains("assert")
        {
            PlayerLogLevel::Error
        } else if low.contains("warning") || low.contains("[warn]") {
            PlayerLogLevel::Warn
        } else {
            PlayerLogLevel::Info
        };

        entries.push(PlayerLogEntry {
            level,
            message: line.to_string(),
            detail: String::new(),
        });
    }
    if entries.len() > max_entries {
        let drop_n = entries.len() - max_entries;
        entries.drain(0..drop_n);
    }
    entries
}
