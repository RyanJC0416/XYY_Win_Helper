use crate::config::AppConfig;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{Local, NaiveDate};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TAPD_MCP_URL: &str = "https://websocket.tapd.cn/mcp/mcp";
const TAPD_REGISTER_URL: &str = "https://websocket.tapd.cn/mcp/register";
const TAPD_AUTHORIZE_URL: &str = "https://websocket.tapd.cn/mcp/authorize";
const TAPD_TOKEN_URL: &str = "https://websocket.tapd.cn/mcp/token";

static RPC_ID: AtomicI64 = AtomicI64::new(1);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TapdMcpToken {
    pub client_id: String,
    pub client_secret: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TapdConfig {
    pub workspace_id: String,
    pub owner: String,
    pub only_leaf: bool,
    pub auto_refresh_minutes: i32,
    pub always_on_top: bool,
    pub opacity: f32,
    pub collapsed: bool,
    pub mcp: Option<TapdMcpToken>,
}

impl Default for TapdConfig {
    fn default() -> Self {
        Self {
            workspace_id: String::new(),
            owner: String::new(),
            only_leaf: true,
            auto_refresh_minutes: 10,
            always_on_top: true,
            opacity: 0.95,
            collapsed: false,
            mcp: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TapdItem {
    pub id: String,
    #[serde(rename = "type")]
    pub item_type: String, // "story" | "task" | "bug"
    pub name: String,
    pub status: String,
    pub owner: String,
    pub due: String,
    pub begin: String,
    pub priority: String,
    pub leaf: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TapdCache {
    pub updated: String,
    pub items: Vec<TapdItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapdFilterMode {
    Active,
    Story,
    Task,
    Bug,
    Overdue,
    All,
}

pub fn tapd_data_dir() -> PathBuf {
    AppConfig::app_data_dir().join("tapd")
}

pub fn load_config() -> TapdConfig {
    let path = tapd_data_dir().join("config.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<TapdConfig>(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &TapdConfig) {
    let dir = tapd_data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(body) = serde_json::to_string_pretty(cfg) {
        let path = dir.join("config.json");
        let _ = fs::write(&path, body);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
    }
}

pub fn load_cache() -> TapdCache {
    let path = tapd_data_dir().join("data.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<TapdCache>(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

pub fn save_cache(cache: &TapdCache) {
    let dir = tapd_data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(body) = serde_json::to_string_pretty(cache) {
        let _ = fs::write(dir.join("data.json"), body);
    }
}

pub fn is_done_status(st: &str) -> bool {
    matches!(
        st,
        "resolved" | "rejected" | "closed" | "status_42" | "status_51" | "done" | "status_9" | "verified"
    )
}

pub fn is_hold_status(st: &str) -> bool {
    matches!(st, "status_22" | "workflow_suspended" | "status_10" | "Hold" | "postponed")
}

pub fn is_doing_status(st: &str) -> bool {
    matches!(
        st,
        "developing"
            | "status_45"
            | "status_52"
            | "status_53"
            | "status_5"
            | "in_progress"
            | "progressing"
            | "status_54"
            | "status_43"
            | "status_38"
            | "status_40"
            | "reopening"
    )
}

pub fn status_label(item_type: &str, st: &str) -> &'static str {
    if item_type == "bug" {
        return match st {
            "new" => "新",
            "in_progress" => "接受/处理",
            "resolved" => "已解决",
            "verified" => "已验证",
            "closed" => "已关闭",
            "rejected" => "已拒绝",
            "postponed" => "延期",
            "reopening" => "重新打开",
            _ => "处理中",
        };
    }
    match st {
        "planning" | "open" | "new" => "规划/未开始",
        "developing" | "progressing" | "in_progress" => "进行中",
        "resolved" | "done" => "已完成",
        "closed" => "已关闭",
        "rejected" => "已拒绝",
        "postponed" | "Hold" | "workflow_suspended" => "挂起",
        _ if is_done_status(st) => "已完成",
        _ if is_hold_status(st) => "挂起",
        _ if is_doing_status(st) => "进行中",
        _ => "待处理",
    }
}

pub fn web_url(workspace_id: &str, item: &TapdItem) -> String {
    let ws = workspace_id.trim();
    match item.item_type.as_str() {
        "bug" => format!("https://www.tapd.cn/{ws}/bugtrace/bugs/view/{}", item.id),
        "task" => format!("https://www.tapd.cn/{ws}/prong/tasks/view/{}", item.id),
        _ => format!("https://www.tapd.cn/{ws}/prong/stories/view/{}", item.id),
    }
}

pub fn short_id(id: &str, ws: &str) -> String {
    let ws = ws.trim();
    if !ws.is_empty() && id.len() > ws.len() + 2 {
        let prefix = format!("11{ws}");
        if let Some(rest) = id.strip_prefix(&prefix) {
            let trimmed = rest.trim_start_matches('0');
            return if trimmed.is_empty() { "0".into() } else { trimmed.into() };
        }
    }
    if id.len() > 7 {
        id[id.len() - 7..].to_string()
    } else {
        id.to_string()
    }
}

pub fn format_p4_commit_text(item: &TapdItem, ws: &str) -> String {
    let sid = short_id(&item.id, ws);
    let (tag, etype) = if item.item_type == "bug" {
        ("BUG", "bug")
    } else {
        ("STORY", "story")
    };
    format!("[{tag} {sid}] {} entry_type:{etype} entry_id:{}", item.name, item.id)
}

/// Urgency tier for active items: 0=overdue, 1=today, 3=<=6d, 4=<=14d, 99=none.
pub fn urgency_tier(item: &TapdItem, today: NaiveDate) -> i32 {
    if is_done_status(&item.status) || is_hold_status(&item.status) {
        return 99;
    }
    let due_str = item.due.trim();
    if due_str.len() < 10 {
        return 99;
    }
    if let Ok(due_date) = NaiveDate::parse_from_str(&due_str[..10], "%Y-%m-%d") {
        let days = (due_date - today).num_days();
        if days < 0 {
            0
        } else if days == 0 {
            1
        } else if days <= 6 {
            3
        } else if days <= 14 {
            4
        } else {
            99
        }
    } else {
        99
    }
}

pub fn owner_matches(item_owner: &str, filter_owner: &str) -> bool {
    let f = filter_owner.trim();
    if f.is_empty() {
        return true;
    }
    let split = |s: &str| -> Vec<String> {
        s.split([';', ',', '；', '，'])
            .map(|x| x.trim().to_ascii_lowercase())
            .filter(|x| !x.is_empty())
            .collect()
    };
    let wanted = split(f);
    if wanted.is_empty() {
        return true;
    }
    let actual = split(item_owner);
    wanted.iter().any(|w| actual.iter().any(|a| a == w))
}

pub fn filter_and_sort_items(
    items: &[TapdItem],
    mode: TapdFilterMode,
    only_leaf: bool,
    search: &str,
) -> Vec<TapdItem> {
    let today = Local::now().date_naive();
    let today_s = today.format("%Y-%m-%d").to_string();
    let q = search.trim().to_ascii_lowercase();

    let mut out: Vec<TapdItem> = items
        .iter()
        .filter(|it| {
            if only_leaf && it.item_type == "story" && !it.leaf {
                return false;
            }
            if !q.is_empty()
                && !it.name.to_ascii_lowercase().contains(&q)
                && !it.id.to_ascii_lowercase().contains(&q)
                && !it.owner.to_ascii_lowercase().contains(&q)
            {
                return false;
            }
            let active = !is_done_status(&it.status) && !is_hold_status(&it.status);
            match mode {
                TapdFilterMode::Active => active,
                TapdFilterMode::Story => active && it.item_type == "story",
                TapdFilterMode::Task => active && it.item_type == "task",
                TapdFilterMode::Bug => active && it.item_type == "bug",
                TapdFilterMode::Overdue => active && !it.due.is_empty() && it.due.as_str() < today_s.as_str(),
                TapdFilterMode::All => true,
            }
        })
        .cloned()
        .collect();

    out.sort_by(|a, b| {
        let a_active = !is_done_status(&a.status) && !is_hold_status(&a.status);
        let b_active = !is_done_status(&b.status) && !is_hold_status(&b.status);
        b_active
            .cmp(&a_active)
            .then_with(|| urgency_tier(a, today).cmp(&urgency_tier(b, today)))
            .then_with(|| {
                let da = if a.due.is_empty() { "9999-99-99" } else { a.due.as_str() };
                let db = if b.due.is_empty() { "9999-99-99" } else { b.due.as_str() };
                da.cmp(db)
            })
            .then_with(|| b.id.cmp(&a.id))
    });
    out
}

// ── OAuth 2.0 + PKCE + Loopback Server ────────────────────────

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(35))
        .build()
}

pub fn authorize_oauth_flow(cfg: &mut TapdConfig) -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("无法监听本地回调端口: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("设置回调端口非阻塞失败: {e}"))?;
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    // Step 1: Dynamic client registration
    let reg_body = json!({
        "client_name": "tapd-widget",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "client_secret_post",
        "scope": "user"
    });
    let reg_resp: Value = http_agent()
        .post(TAPD_REGISTER_URL)
        .send_json(reg_body)
        .map_err(|e| format!("TAPD 动态注册客户端失败: {e}"))?
        .into_json()
        .map_err(|e| format!("解析注册响应失败: {e}"))?;

    let client_id = reg_resp
        .get("client_id")
        .and_then(|x| x.as_str())
        .ok_or("注册响应缺少 client_id")?
        .to_string();
    let client_secret = reg_resp
        .get("client_secret")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    // Step 2: PKCE verifier/challenge + browser open
    let mut verifier_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut verifier_bytes);
    let verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut state_bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut state_bytes);
    let state = (u64::from_le_bytes(state_bytes) % 899_999_999 + 100_000).to_string();

    let auth_url = format!(
        "{TAPD_AUTHORIZE_URL}?response_type=code&client_id={}&redirect_uri={}&scope=user&state={state}&code_challenge={challenge}&code_challenge_method=S256",
        urlencoding::encode(&client_id),
        urlencoding::encode(&redirect_uri),
    );
    open::that(&auth_url).map_err(|e| format!("打开浏览器进行 TAPD 授权失败: {e}"))?;

    // Wait up to 300s for /callback
    let deadline = Instant::now() + Duration::from_secs(300);
    let code = loop {
        if Instant::now() >= deadline {
            return Err("等待 TAPD 浏览器授权超时（300 秒）".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("");
                if !target.starts_with("/callback") {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                    continue;
                }
                let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
                let mut got_code = String::new();
                let mut got_state = String::new();
                let mut got_err = String::new();
                for pair in query.split('&') {
                    if let Some((k, v)) = pair.split_once('=') {
                        let dec = urlencoding::decode(v).map(|c| c.into_owned()).unwrap_or_else(|_| v.to_string());
                        match k {
                            "code" => got_code = dec,
                            "state" => got_state = dec,
                            "error_description" | "error" => {
                                if got_err.is_empty() {
                                    got_err = dec;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let ok_html = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<html><body style='font-family:sans-serif;text-align:center;padding-top:60px'><h2>TAPD 授权成功</h2><p>可以关闭此页面并返回 XYY_Win_Helper。</p></body></html>";
                let _ = stream.write_all(ok_html.as_bytes());
                let _ = stream.flush();

                if !got_err.is_empty() {
                    return Err(format!("TAPD 授权被拒绝: {got_err}"));
                }
                if got_state != state {
                    return Err("TAPD 授权 state 校验失败".into());
                }
                if got_code.is_empty() {
                    return Err("TAPD 回调缺少 code".into());
                }
                break got_code;
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(e) => return Err(format!("本地回调服务异常: {e}")),
        }
    };

    // Step 3: Token exchange
    let tok_resp: Value = http_agent()
        .post(TAPD_TOKEN_URL)
        .send_form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("client_id", &client_id),
            ("client_secret", &client_secret),
            ("redirect_uri", &redirect_uri),
            ("code_verifier", &verifier),
        ])
        .map_err(|e| format!("换取 TAPD Token 失败: {e}"))?
        .into_json()
        .map_err(|e| format!("解析 Token 响应失败: {e}"))?;

    let access_token = tok_resp
        .get("access_token")
        .and_then(|x| x.as_str())
        .ok_or("Token 响应缺少 access_token")?
        .to_string();
    let refresh_token = tok_resp
        .get("refresh_token")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let expires_in = tok_resp.get("expires_in").and_then(|x| x.as_i64()).unwrap_or(3600);
    let expires_at = now_ms() + (if expires_in > 0 { expires_in } else { 3600 }) * 1000;

    cfg.mcp = Some(TapdMcpToken {
        client_id,
        client_secret,
        access_token,
        refresh_token,
        expires_at,
    });
    save_config(cfg);
    Ok(())
}

pub fn ensure_valid_token(cfg: &mut TapdConfig) -> Result<String, String> {
    let tok = cfg.mcp.clone().ok_or("尚未授权登录 TAPD，请先点击「授权登录 TAPD」")?;
    if !tok.access_token.is_empty() && tok.expires_at > now_ms() + 60_000 {
        return Ok(tok.access_token);
    }
    if tok.refresh_token.is_empty() {
        return Err("TAPD 登录已过期，请重新点击「授权登录 TAPD」".into());
    }
    let resp: Value = http_agent()
        .post(TAPD_TOKEN_URL)
        .send_form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", &tok.refresh_token),
            ("client_id", &tok.client_id),
            ("client_secret", &tok.client_secret),
        ])
        .map_err(|e| format!("刷新 TAPD Token 失败: {e}"))?
        .into_json()
        .map_err(|e| format!("解析刷新响应失败: {e}"))?;

    let access_token = resp
        .get("access_token")
        .and_then(|x| x.as_str())
        .ok_or("刷新响应缺少 access_token")?
        .to_string();
    let refresh_token = resp
        .get("refresh_token")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(tok.refresh_token);
    let expires_in = resp.get("expires_in").and_then(|x| x.as_i64()).unwrap_or(3600);

    cfg.mcp = Some(TapdMcpToken {
        client_id: tok.client_id,
        client_secret: tok.client_secret,
        access_token: access_token.clone(),
        refresh_token,
        expires_at: now_ms() + (if expires_in > 0 { expires_in } else { 3600 }) * 1000,
    });
    save_config(cfg);
    Ok(access_token)
}

// ── MCP JSON-RPC ──────────────────────────────────────────────

pub fn parse_sse_or_json(body: &str) -> Result<Value, String> {
    let trimmed = body.trim();
    if trimmed.contains("data:") {
        let mut last_json: Option<Value> = None;
        for line in trimmed.lines() {
            if let Some(rest) = line.trim().strip_prefix("data:") {
                let data = rest.trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(data) {
                    if v.is_object() || v.is_array() {
                        last_json = Some(v);
                    }
                }
            }
        }
        if let Some(v) = last_json {
            return Ok(v);
        }
    }
    serde_json::from_str::<Value>(trimmed).map_err(|e| format!("解析 TAPD MCP 响应失败: {e}"))
}

pub fn call_mcp_tool(cfg: &mut TapdConfig, tool: &str, arguments: Value) -> Result<Value, String> {
    let token = ensure_valid_token(cfg)?;
    let agent = http_agent();
    let rid = RPC_ID.fetch_add(2, Ordering::Relaxed);

    // 1. initialize
    let init_resp = agent
        .post(TAPD_MCP_URL)
        .set("Content-Type", "application/json")
        .set("Accept", "application/json, text/event-stream")
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(json!({
            "jsonrpc": "2.0",
            "id": rid,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "tapd-widget", "version": "1.0" }
            }
        }))
        .map_err(|e| format!("TAPD MCP initialize 失败: {e}"))?;
    let session_id = init_resp.header("mcp-session-id").unwrap_or("").to_string();
    let _ = init_resp.into_string();

    // 2. tools/call
    let mut req = agent
        .post(TAPD_MCP_URL)
        .set("Content-Type", "application/json")
        .set("Accept", "application/json, text/event-stream")
        .set("Authorization", &format!("Bearer {token}"));
    if !session_id.is_empty() {
        req = req.set("Mcp-Session-Id", &session_id);
    }
    let call_resp = req
        .send_json(json!({
            "jsonrpc": "2.0",
            "id": rid + 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments }
        }))
        .map_err(|e| format!("TAPD MCP tools/call({tool}) 失败: {e}"))?;

    let body = call_resp.into_string().map_err(|e| e.to_string())?;
    let env = parse_sse_or_json(&body)?;
    if let Some(err) = env.get("error") {
        let msg = err.get("message").and_then(|x| x.as_str()).unwrap_or("MCP 错误");
        return Err(msg.to_string());
    }
    let result = env.get("result").cloned().unwrap_or(Value::Null);
    let is_error = result.get("isError").and_then(|x| x.as_bool()).unwrap_or(false);
    let mut texts = Vec::new();
    if let Some(arr) = result.get("content").and_then(|x| x.as_array()) {
        for c in arr {
            if let Some(t) = c.get("text").and_then(|x| x.as_str()) {
                texts.push(t);
            }
        }
    }
    let combined = texts.join("\n");
    let parsed = serde_json::from_str::<Value>(&combined).unwrap_or_else(|_| Value::String(combined.clone()));
    if is_error {
        let msg = parsed
            .get("info")
            .or_else(|| parsed.get("message"))
            .and_then(|x| x.as_str())
            .unwrap_or(&combined);
        return Err(msg.to_string());
    }
    Ok(parsed)
}

fn extract_rows(val: &Value) -> Vec<Value> {
    if let Some(arr) = val.as_array() {
        return arr.clone();
    }
    if let Some(arr) = val.get("data").and_then(|x| x.as_array()) {
        return arr.clone();
    }
    Vec::new()
}

fn str_field(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(val) = v.get(*k) {
            match val {
                Value::String(s) if !s.is_empty() => return s.clone(),
                Value::Number(n) => return n.to_string(),
                _ => {}
            }
        }
    }
    String::new()
}

/// Pick a real TAPD project workspace ID from `get_user_participant_projects`,
/// skipping organization/company roots (`category == "organization"` or `company_id`).
/// Returns `Some(id)` when `current_ws` is empty or points to an organization root and
/// a valid project exists; returns `None` when `current_ws` is already a valid project.
pub fn pick_project_workspace(proj: &Value, current_ws: &str, company_id: &str) -> Option<String> {
    let cur = current_ws.trim();
    let comp = company_id.trim();
    let rows = extract_rows(proj);

    let mut cur_is_org = !cur.is_empty() && !comp.is_empty() && cur == comp;
    let mut normal_project: Option<String> = None;
    let mut any_project: Option<String> = None;
    let mut any_non_org: Option<String> = None;

    for row in &rows {
        let inner = row.get("Workspace").unwrap_or(row);
        let id = str_field(inner, &["id", "workspace_id"]);
        if id.is_empty() {
            continue;
        }
        let category = str_field(inner, &["category"]).to_ascii_lowercase();
        let status = str_field(inner, &["status"]).to_ascii_lowercase();
        let is_org = category == "organization" || (!comp.is_empty() && id == comp);

        if !cur.is_empty() && id == cur {
            if is_org {
                cur_is_org = true;
            } else {
                // User already points to a valid non-organization project.
                return None;
            }
        }
        if is_org {
            continue;
        }
        if category == "project" {
            if status == "normal" && normal_project.is_none() {
                normal_project = Some(id.clone());
            }
            if any_project.is_none() {
                any_project = Some(id.clone());
            }
        }
        if any_non_org.is_none() {
            any_non_org = Some(id);
        }
    }

    if !cur.is_empty() && !cur_is_org {
        return None;
    }
    normal_project.or(any_project).or(any_non_org)
}

fn fetch_current_user_meta(cfg: &mut TapdConfig) -> (String, String) {
    if let Ok(u) = call_mcp_tool(cfg, "get_current_user", json!({})) {
        let nick = str_field(&u, &["nick"])
            .or_if_empty(|| u.get("data").map(|d| str_field(d, &["nick"])).unwrap_or_default());
        let company_id = str_field(&u, &["company_id"])
            .or_if_empty(|| u.get("data").map(|d| str_field(d, &["company_id"])).unwrap_or_default());
        return (nick, company_id);
    }
    (String::new(), String::new())
}

/// Explicitly detect and save the current user's TAPD nick and primary project workspace ID.
pub fn detect_user_profile(cfg: &mut TapdConfig) -> Result<(), String> {
    let (nick, company_id) = fetch_current_user_meta(cfg);
    if !nick.is_empty() {
        cfg.owner = nick;
    }
    let proj = call_mcp_tool(cfg, "get_user_participant_projects", json!({}))?;
    if let Some(ws_id) = pick_project_workspace(&proj, "", &company_id) {
        cfg.workspace_id = ws_id;
    }
    save_config(cfg);
    if cfg.workspace_id.trim().is_empty() {
        return Err("未检测到可访问的 TAPD 项目，请手动填写项目 ID".into());
    }
    Ok(())
}

/// Sync stories, tasks, and bugs from TAPD MCP and auto-detect workspace_id / owner when empty.
pub fn fetch_all_workitems(cfg: &mut TapdConfig) -> Result<TapdCache, String> {
    let (detected_nick, company_id) = fetch_current_user_meta(cfg);

    if cfg.owner.trim().is_empty() && !detected_nick.is_empty() {
        cfg.owner = detected_nick;
        save_config(cfg);
    }

    // Auto-detect when workspace_id is empty, or auto-heal if an earlier version saved the company/org root ID.
    let ws_needs_resolve = cfg.workspace_id.trim().is_empty()
        || (!company_id.is_empty() && cfg.workspace_id.trim() == company_id);
    if ws_needs_resolve {
        if let Ok(proj) = call_mcp_tool(cfg, "get_user_participant_projects", json!({})) {
            if let Some(ws_id) = pick_project_workspace(&proj, cfg.workspace_id.trim(), &company_id) {
                cfg.workspace_id = ws_id;
                save_config(cfg);
            }
        }
    }
    if cfg.workspace_id.trim().is_empty() {
        return Err("请先在 TAPD 配置中填写项目 ID（workspace_id）".into());
    }

    let ws = cfg.workspace_id.trim().to_string();
    let owner_opt = cfg.owner.trim().to_string();
    let mut items = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    for (etype, wrap_key, our_type) in [
        ("stories", "Story", "story"),
        ("tasks", "Task", "task"),
    ] {
        for page in 1..=5 {
            let mut opts = json!({
                "entity_type": etype,
                "fields": "id,name,status,owner,priority,begin,due,children_id",
                "limit": 200,
                "page": page
            });
            if !owner_opt.is_empty() {
                opts["owner"] = Value::String(owner_opt.clone());
            }
            let val = call_mcp_tool(cfg, "get_stories_or_tasks", json!({ "workspace_id": ws, "options": opts }))?;
            let rows = extract_rows(&val);
            let row_count = rows.len();
            for row in rows {
                let obj = row.get(wrap_key).unwrap_or(&row);
                let id = str_field(obj, &["id"]);
                if id.is_empty() || !seen.insert((our_type.to_string(), id.clone())) {
                    continue;
                }
                let item_owner = str_field(obj, &["owner"]);
                if !owner_matches(&item_owner, &owner_opt) {
                    continue;
                }
                let children = str_field(obj, &["children_id"]);
                let leaf = children.trim_matches(|c| c == '|' || c == ' ').is_empty();
                items.push(TapdItem {
                    id,
                    item_type: our_type.to_string(),
                    name: str_field(obj, &["name"]),
                    status: str_field(obj, &["status"]),
                    owner: item_owner,
                    due: str_field(obj, &["due"]),
                    begin: str_field(obj, &["begin"]),
                    priority: str_field(obj, &["priority"]),
                    leaf,
                });
            }
            if row_count < 200 {
                break;
            }
        }
    }

    // Bugs (paginated)
    for page in 1..=5 {
        let mut bug_opts = json!({
            "fields": "id,title,status,current_owner,priority_label,priority,severity,deadline",
            "limit": 200,
            "page": page
        });
        if !owner_opt.is_empty() {
            bug_opts["current_owner"] = Value::String(owner_opt.clone());
        }
        let bugs_val = call_mcp_tool(cfg, "get_bug", json!({ "workspace_id": ws, "options": bug_opts }))?;
        let rows = extract_rows(&bugs_val);
        let row_count = rows.len();
        for row in rows {
            let obj = row.get("Bug").unwrap_or(&row);
            let id = str_field(obj, &["id"]);
            if id.is_empty() || !seen.insert(("bug".to_string(), id.clone())) {
                continue;
            }
            let item_owner = str_field(obj, &["current_owner", "owner"]);
            if !owner_matches(&item_owner, &owner_opt) {
                continue;
            }
            items.push(TapdItem {
                id,
                item_type: "bug".to_string(),
                name: str_field(obj, &["title", "name"]),
                status: str_field(obj, &["status"]),
                owner: item_owner,
                due: str_field(obj, &["deadline", "due"]),
                begin: String::new(),
                priority: str_field(obj, &["priority_label", "severity", "priority"]),
                leaf: true,
            });
        }
        if row_count < 200 {
            break;
        }
    }

    let cache = TapdCache {
        updated: Local::now().format("%Y/%-m/%-d %H:%M").to_string(),
        items,
    };
    save_cache(&cache);
    Ok(cache)
}

pub fn transition_item_status(cfg: &mut TapdConfig, item: &TapdItem) -> Result<String, String> {
    let ws = cfg.workspace_id.trim().to_string();
    let started = is_doing_status(&item.status);
    let (tool, entity_type, target_status) = match (item.item_type.as_str(), started) {
        ("story", false) => ("update_story_or_task", Some("stories"), "developing"),
        ("story", true) => ("update_story_or_task", Some("stories"), "resolved"),
        ("task", false) => ("update_story_or_task", Some("tasks"), "progressing"),
        ("task", true) => ("update_story_or_task", Some("tasks"), "done"),
        ("bug", false) => ("update_bug", None, "in_progress"),
        ("bug", true) => ("update_bug", None, "resolved"),
        _ => return Err("未知的工作项类型".into()),
    };

    let mut opts = json!({
        "id": item.id,
        "status": target_status
    });
    if let Some(et) = entity_type {
        opts["entity_type"] = Value::String(et.to_string());
    }
    call_mcp_tool(cfg, tool, json!({ "workspace_id": ws, "options": opts }))?;
    Ok(target_status.to_string())
}

trait StrFallback {
    fn or_if_empty(self, f: impl FnOnce() -> String) -> String;
}
impl StrFallback for String {
    fn or_if_empty(self, f: impl FnOnce() -> String) -> String {
        if self.is_empty() { f() } else { self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p4_formatter_matches_tapd_convention() {
        let story = TapdItem {
            id: "1112345678001023456".into(),
            item_type: "story".into(),
            name: "优化技能伤害提示".into(),
            ..Default::default()
        };
        assert_eq!(
            format_p4_commit_text(&story, "12345678"),
            "[STORY 1023456] 优化技能伤害提示 entry_type:story entry_id:1112345678001023456"
        );
        let bug = TapdItem {
            id: "1112345678000099999".into(),
            item_type: "bug".into(),
            name: "修复闪退".into(),
            ..Default::default()
        };
        assert_eq!(
            format_p4_commit_text(&bug, "12345678"),
            "[BUG 99999] 修复闪退 entry_type:bug entry_id:1112345678000099999"
        );
    }

    #[test]
    fn sse_response_extracts_last_json() {
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"ok\\\":true}\"}]}}\n\ndata: [DONE]\n";
        let v = parse_sse_or_json(sse).unwrap();
        assert_eq!(v["id"], 2);
    }

    #[test]
    fn owner_filter_handles_semicolon_lists() {
        assert!(owner_matches("alice;bob", "Bob"));
        assert!(!owner_matches("alice;charlie", "bob"));
        assert!(owner_matches("alice", ""));
    }

    #[test]
    fn pick_project_skips_organization_root() {
        let payload = json!({
            "status": 1,
            "data": [
                { "Workspace": { "id": "10000001", "name": "DemoOrg", "category": "organization", "status": "normal" } },
                { "Workspace": { "id": "20000002", "name": "DemoGame", "category": "project", "status": "normal" } },
                { "Workspace": { "id": "20000003", "name": "SideProj", "category": "project", "status": "normal" } }
            ]
        });
        // Empty workspace -> picks first real project, skipping organization
        assert_eq!(pick_project_workspace(&payload, "", "10000001"), Some("20000002".into()));
        // Saved organization ID -> auto-heals to first real project
        assert_eq!(pick_project_workspace(&payload, "10000001", "10000001"), Some("20000002".into()));
        // Valid custom project -> preserved (None = keep current)
        assert_eq!(pick_project_workspace(&payload, "20000003", "10000001"), None);
    }
}
