use crate::config::AppConfig;
use crate::python_bridge::run_python_blocking;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct UnityMcpLocalSettings {
    pub path: String,
    pub exists: bool,
    #[serde(rename = "autoStartServer")]
    pub auto_start_server: bool,
    #[serde(rename = "autoConnectExternalServer")]
    pub auto_connect_external_server: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct UnityMcpDeployment {
    pub id: String,
    pub label: String,
    pub path: String,
    pub config_exists: bool,
    pub registered: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct UnityMcpStatus {
    pub success: bool,
    pub workspace_root: String,
    pub unity_project: String,
    pub server_dll_exists: bool,
    pub dotnet_path: Option<String>,
    pub bridge_port: i32,
    pub http_port: i32,
    pub http_url: String,
    pub unity_running: bool,
    pub server_running: bool,
    pub server_pid: Option<i32>,
    pub editor_connected: bool,
    pub is_compiling: bool,
    pub ready_for_tools: bool,
    pub probe_error: Option<String>,
    pub local_settings: UnityMcpLocalSettings,
    pub deployments: Vec<UnityMcpDeployment>,
    pub message: Option<String>,
    pub error: Option<String>,
}

fn base_args(cfg: &AppConfig) -> Vec<String> {
    let mut args = Vec::new();
    let ws = cfg.workspace_root();
    if !ws.is_empty() {
        args.push("--workspace".into());
        args.push(ws);
    }
    let up = cfg.unity_project_dir();
    if !up.is_empty() {
        args.push("--unity-project".into());
        args.push(up);
    }
    args
}

pub fn fetch_status(cfg: &AppConfig) -> Result<UnityMcpStatus, String> {
    let mut args = base_args(cfg);
    args.extend(["status".into(), "--json".into()]);
    let (_code, stdout, stderr) = run_python_blocking(cfg, "unity_mcp/xyy_unity_mcp.py", &args)?;
    serde_json::from_str::<UnityMcpStatus>(stdout.trim())
        .map_err(|e| format!("解析 Unity MCP 状态失败: {e} | {stderr}"))
}

pub fn ensure(cfg: &AppConfig, targets: &[String], open_unity: bool) -> Result<UnityMcpStatus, String> {
    let mut args = base_args(cfg);
    args.push("ensure".into());
    for t in targets {
        args.push("--targets".into());
        args.push(t.clone());
    }
    if open_unity {
        args.push("--open-unity".into());
    }
    args.extend(["--wait-sec".into(), "10".into(), "--json".into()]);
    let (_code, stdout, stderr) = run_python_blocking(cfg, "unity_mcp/xyy_unity_mcp.py", &args)?;
    serde_json::from_str::<UnityMcpStatus>(stdout.trim())
        .map_err(|e| format!("解析 Unity MCP ensure 结果失败: {e} | {stderr}"))
}

pub fn deploy(cfg: &AppConfig, targets: &[String]) -> Result<String, String> {
    let mut args = base_args(cfg);
    args.push("deploy".into());
    for t in targets {
        args.push("--targets".into());
        args.push(t.clone());
    }
    args.push("--json".into());
    let (_code, stdout, stderr) = run_python_blocking(cfg, "unity_mcp/xyy_unity_mcp.py", &args)?;
    let v: serde_json::Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("解析 deploy 结果失败: {e} | {stderr}"))?;
    if v.get("success").and_then(|x| x.as_bool()).unwrap_or(false) {
        Ok(v.get("message").and_then(|x| x.as_str()).unwrap_or("已部署").to_string())
    } else {
        Err(v.get("error").or_else(|| v.get("message")).and_then(|x| x.as_str()).unwrap_or("部署失败").to_string())
    }
}

pub fn stop(cfg: &AppConfig) -> Result<String, String> {
    let mut args = base_args(cfg);
    args.extend(["stop".into(), "--json".into()]);
    let (_code, stdout, stderr) = run_python_blocking(cfg, "unity_mcp/xyy_unity_mcp.py", &args)?;
    let v: serde_json::Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("解析 stop 结果失败: {e} | {stderr}"))?;
    if v.get("success").and_then(|x| x.as_bool()).unwrap_or(false) {
        Ok(v.get("message").and_then(|x| x.as_str()).unwrap_or("已停止").to_string())
    } else {
        Err(v.get("error").or_else(|| v.get("message")).and_then(|x| x.as_str()).unwrap_or("停止失败").to_string())
    }
}
