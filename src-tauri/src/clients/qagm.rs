use crate::config::AppConfig;
use base64::Engine;
use chrono::Local;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn de_lossy_string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s,
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(other) => other.to_string(),
    })
}

fn de_lossy_bool<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(match v {
        Some(Value::Bool(b)) => b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"),
        _ => false,
    })
}

fn de_lossy_i64<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    })
}

fn de_lossy_i32<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    Ok(de_lossy_i64(d)? as i32)
}

fn de_lossy_f64<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    })
}

pub fn normalize_base_url(raw: &str) -> String {
    let s = raw.trim().trim_end_matches('/');
    if s.is_empty() {
        return "http://127.0.0.1:8790".to_string();
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("http://{s}")
    }
}

fn make_agent(timeout_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(timeout_secs.min(3)))
        .timeout_read(Duration::from_secs(timeout_secs))
        .try_proxy_from_env(false)
        .build()
}

// ── Persisted Local Data ──────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct QagmSettings {
    pub bridge_url: String,
    pub share_server_url: String,
    pub always_on_top: bool,
    pub last_buff_tid: String,
    pub last_buff_ms: String,
    pub goap_chest_tid: String,
    pub goap_drag_first: bool,
    pub show_log_drawer: bool,
}

impl Default for QagmSettings {
    fn default() -> Self {
        Self {
            bridge_url: "http://127.0.0.1:8790".to_string(),
            share_server_url: String::new(),
            always_on_top: false,
            last_buff_tid: String::new(),
            last_buff_ms: "60000".to_string(),
            goap_chest_tid: String::new(),
            goap_drag_first: true,
            show_log_drawer: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ComplexPreset {
    pub group: String,
    pub name: String,
    pub command: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TeleportMap {
    pub name: String,
    #[serde(rename = "mapId", deserialize_with = "de_lossy_i32")]
    pub map_id: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TeleportPoint {
    pub name: String,
    pub group: String,
    #[serde(rename = "mapId", deserialize_with = "de_lossy_i32")]
    pub map_id: i32,
    #[serde(deserialize_with = "de_lossy_f64")]
    pub x: f64,
    #[serde(deserialize_with = "de_lossy_f64")]
    pub y: f64,
    #[serde(deserialize_with = "de_lossy_f64")]
    pub z: f64,
}

// ── Unity Bridge DTOs ─────────────────────────────────────────

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct QagmStatus {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub running: bool,
    #[serde(deserialize_with = "de_lossy_i32")]
    pub port: i32,
    #[serde(rename = "isEditor", deserialize_with = "de_lossy_bool")]
    pub is_editor: bool,
    #[serde(rename = "isConnected", deserialize_with = "de_lossy_bool")]
    pub is_connected: bool,
    #[serde(rename = "productName", deserialize_with = "de_lossy_string")]
    pub product_name: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub version: String,
    #[serde(rename = "roleName", deserialize_with = "de_lossy_string")]
    pub role_name: String,
    #[serde(rename = "roleRid", deserialize_with = "de_lossy_string")]
    pub role_rid: String,
    #[serde(rename = "mapId", deserialize_with = "de_lossy_i32")]
    pub map_id: i32,
    #[serde(rename = "serverTimeReady", deserialize_with = "de_lossy_bool")]
    pub server_time_ready: bool,
    #[serde(rename = "serverTimeUnix", deserialize_with = "de_lossy_string")]
    pub server_time_unix: String,
}

impl QagmStatus {
    pub fn is_logged_in(&self) -> bool {
        !self.role_name.is_empty() && !self.role_rid.is_empty() && self.role_rid != "0"
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GmResponse {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub ok: bool,
    #[serde(deserialize_with = "de_lossy_string")]
    pub error: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub msg: String,
    #[serde(rename = "okCount", deserialize_with = "de_lossy_i32")]
    pub ok_count: i32,
    #[serde(rename = "failCount", deserialize_with = "de_lossy_i32")]
    pub fail_count: i32,
}

impl GmResponse {
    pub fn succeeded(&self) -> bool {
        self.ok && self.fail_count == 0
    }

    pub fn summary(&self) -> String {
        if !self.error.is_empty() {
            self.error.clone()
        } else if !self.msg.is_empty() {
            self.msg.clone()
        } else if self.succeeded() {
            "OK".into()
        } else {
            "FAIL".into()
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct CombatState {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub ok: bool,
    #[serde(rename = "damageNumbers", deserialize_with = "de_lossy_bool")]
    pub damage_numbers: bool,
    #[serde(rename = "playerInvincible", deserialize_with = "de_lossy_bool")]
    pub player_invincible: bool,
    #[serde(rename = "runtimeCollisionWire", deserialize_with = "de_lossy_bool")]
    pub runtime_collision_wire: bool,
    #[serde(rename = "infiniteHp", deserialize_with = "de_lossy_bool")]
    pub infinite_hp: bool,
    #[serde(rename = "infiniteMp", deserialize_with = "de_lossy_bool")]
    pub infinite_mp: bool,
    #[serde(rename = "infiniteSp", deserialize_with = "de_lossy_bool")]
    pub infinite_sp: bool,
    #[serde(rename = "infiniteEssenceBlood", deserialize_with = "de_lossy_bool")]
    pub infinite_essence_blood: bool,
    #[serde(rename = "hitActionImmune", deserialize_with = "de_lossy_bool")]
    pub hit_action_immune: bool,
    #[serde(rename = "hitMoveImmune", deserialize_with = "de_lossy_bool")]
    pub hit_move_immune: bool,
    #[serde(rename = "clientAi", deserialize_with = "de_lossy_bool")]
    pub client_ai: bool,
    #[serde(rename = "damageRatio", deserialize_with = "de_lossy_f64")]
    pub damage_ratio: f64,
    #[serde(rename = "speedRatio", deserialize_with = "de_lossy_f64")]
    pub speed_ratio: f64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct MonitorItem {
    #[serde(deserialize_with = "de_lossy_i64")]
    pub seq: i64,
    #[serde(rename = "timeMs", deserialize_with = "de_lossy_i64")]
    pub time_ms: i64,
    #[serde(deserialize_with = "de_lossy_string")]
    pub kind: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub target: String,
    #[serde(deserialize_with = "de_lossy_i64")]
    pub before: i64,
    #[serde(deserialize_with = "de_lossy_i64")]
    pub after: i64,
    #[serde(deserialize_with = "de_lossy_i64")]
    pub delta: i64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct MonitorResponse {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub ok: bool,
    #[serde(deserialize_with = "de_lossy_bool")]
    pub enabled: bool,
    #[serde(rename = "lastSeq", deserialize_with = "de_lossy_i64")]
    pub last_seq: i64,
    pub items: Vec<MonitorItem>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LlmVerbItem {
    #[serde(deserialize_with = "de_lossy_i64")]
    pub seq: i64,
    #[serde(deserialize_with = "de_lossy_string")]
    pub timestamp: String,
    #[serde(deserialize_with = "de_lossy_i32")]
    pub result: i32,
    #[serde(rename = "actionType", deserialize_with = "de_lossy_string")]
    pub action_type: String,
    #[serde(rename = "sourceName", deserialize_with = "de_lossy_string")]
    pub source_name: String,
    #[serde(rename = "targetName", deserialize_with = "de_lossy_string")]
    pub target_name: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub content: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub reason: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LlmVerbsResponse {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub ok: bool,
    #[serde(deserialize_with = "de_lossy_bool")]
    pub enabled: bool,
    #[serde(rename = "lastSeq", deserialize_with = "de_lossy_i64")]
    pub last_seq: i64,
    pub items: Vec<LlmVerbItem>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct NpcListItem {
    #[serde(deserialize_with = "de_lossy_string")]
    pub rid: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub name: String,
    #[serde(rename = "isPlayer", deserialize_with = "de_lossy_bool")]
    pub is_player: bool,
    #[serde(rename = "isNpc", deserialize_with = "de_lossy_bool")]
    pub is_npc: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct NpcAttrItem {
    #[serde(rename = "attrId", deserialize_with = "de_lossy_i32")]
    pub attr_id: i32,
    #[serde(rename = "attrName", deserialize_with = "de_lossy_string")]
    pub attr_name: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub label: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub value: String,
    #[serde(rename = "curValue", deserialize_with = "de_lossy_string")]
    pub cur_value: String,
    #[serde(rename = "dataType", deserialize_with = "de_lossy_string")]
    pub data_type: String,
    #[serde(deserialize_with = "de_lossy_bool")]
    pub editable: bool,
    #[serde(rename = "commandKind", deserialize_with = "de_lossy_string")]
    pub command_kind: String,
    #[serde(rename = "setCmd", deserialize_with = "de_lossy_string")]
    pub set_cmd: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LabelValue {
    #[serde(deserialize_with = "de_lossy_string")]
    pub label: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub value: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct NpcDetail {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub ok: bool,
    #[serde(deserialize_with = "de_lossy_string")]
    pub error: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub rid: String,
    #[serde(deserialize_with = "de_lossy_i32")]
    pub tid: i32,
    #[serde(deserialize_with = "de_lossy_string")]
    pub name: String,
    #[serde(rename = "localPos", deserialize_with = "de_lossy_string")]
    pub local_pos: String,
    #[serde(rename = "serverPos", deserialize_with = "de_lossy_string")]
    pub server_pos: String,
    pub attrs: Vec<NpcAttrItem>,
    pub infos: Vec<LabelValue>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct EntityItem {
    #[serde(deserialize_with = "de_lossy_string")]
    pub rid: String,
    #[serde(deserialize_with = "de_lossy_i32")]
    pub tid: i32,
    #[serde(deserialize_with = "de_lossy_string")]
    pub name: String,
    #[serde(deserialize_with = "de_lossy_i32")]
    pub stage: i32,
    #[serde(deserialize_with = "de_lossy_bool")]
    pub interactable: bool,
    #[serde(deserialize_with = "de_lossy_i32")]
    pub distance: i32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct MissionListItem {
    #[serde(deserialize_with = "de_lossy_string")]
    pub k: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub c: String,
    #[serde(deserialize_with = "de_lossy_i32")]
    pub gid: i32,
    #[serde(deserialize_with = "de_lossy_string")]
    pub rid: String,
    #[serde(deserialize_with = "de_lossy_i32")]
    pub step: i32,
    #[serde(deserialize_with = "de_lossy_string")]
    pub n: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub st: String,
    #[serde(deserialize_with = "de_lossy_bool")]
    pub trk: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct MissionListResponse {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub ok: bool,
    #[serde(deserialize_with = "de_lossy_bool")]
    pub same: bool,
    #[serde(deserialize_with = "de_lossy_string")]
    pub sig: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub summary: String,
    pub items: Vec<MissionListItem>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct InitPosResponse {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub ok: bool,
    #[serde(rename = "mapId", deserialize_with = "de_lossy_i32")]
    pub map_id: i32,
    #[serde(deserialize_with = "de_lossy_f64")]
    pub x: f64,
    #[serde(deserialize_with = "de_lossy_f64")]
    pub y: f64,
    #[serde(deserialize_with = "de_lossy_f64")]
    pub z: f64,
    #[serde(rename = "currentOk", deserialize_with = "de_lossy_bool")]
    pub current_ok: bool,
    #[serde(rename = "currentMapId", deserialize_with = "de_lossy_i32")]
    pub current_map_id: i32,
    #[serde(rename = "currentX", deserialize_with = "de_lossy_f64")]
    pub current_x: f64,
    #[serde(rename = "currentY", deserialize_with = "de_lossy_f64")]
    pub current_y: f64,
    #[serde(rename = "currentZ", deserialize_with = "de_lossy_f64")]
    pub current_z: f64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct CutsceneState {
    #[serde(deserialize_with = "de_lossy_bool")]
    pub ok: bool,
    #[serde(deserialize_with = "de_lossy_bool")]
    pub playing: bool,
    #[serde(deserialize_with = "de_lossy_bool")]
    pub skippable: bool,
    #[serde(deserialize_with = "de_lossy_string")]
    pub names: String,
    #[serde(deserialize_with = "de_lossy_string")]
    pub reason: String,
}

// ── Storage & Seeding ─────────────────────────────────────────

pub fn qagm_data_dir() -> PathBuf {
    AppConfig::app_data_dir().join("qagm")
}

pub fn load_settings(workspace: &str) -> QagmSettings {
    let path = qagm_data_dir().join("settings.json");
    let mut s = fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<QagmSettings>(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    if s.share_server_url.trim().is_empty() && !workspace.trim().is_empty() {
        if let Some(detected) = detect_share_server_from_workspace(workspace) {
            s.share_server_url = detected;
        }
    }
    s
}

pub fn save_settings(s: &QagmSettings) {
    let dir = qagm_data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(body) = serde_json::to_string_pretty(s) {
        let _ = fs::write(dir.join("settings.json"), body);
    }
}

pub fn seed_from_workspace_if_missing(workspace: &str) {
    if workspace.trim().is_empty() {
        return;
    }
    let src_dir = Path::new(workspace).join("client/dev/tools/qagm/Build");
    if !src_dir.is_dir() {
        return;
    }
    let dst_dir = qagm_data_dir();
    let _ = fs::create_dir_all(&dst_dir);
    let pairs = [
        ("QAGMComplexPresets.json", "complex_presets.json"),
        ("QAGMTeleportMaps.json", "teleport_maps.json"),
        ("QAGMTeleportPoints.json", "teleport_points.json"),
        ("QAGMAccountHistory.json", "account_history.json"),
    ];
    for (src_name, dst_name) in pairs {
        let dst = dst_dir.join(dst_name);
        let src = src_dir.join(src_name);
        if !dst.exists() && src.is_file() {
            if let Ok(raw) = fs::read_to_string(&src) {
                let _ = fs::write(&dst, raw.trim_start_matches('\u{feff}'));
            } else {
                let _ = fs::copy(&src, &dst);
            }
        }
    }
}

pub fn detect_share_server_from_workspace(workspace: &str) -> Option<String> {
    let cs_path = Path::new(workspace).join("client/dev/tools/qagm/WinExe/QAGMPanel.cs.txt");
    let txt = fs::read_to_string(cs_path).ok()?;
    let marker = "UiFactory.Input(\"http://";
    let idx = txt.find(marker)?;
    let start = idx + "UiFactory.Input(\"".len();
    let rest = &txt[start..];
    let end = rest.find('"')?;
    Some(rest[..end].trim_end_matches('/').to_string())
}

fn parse_json_vec_str<T: for<'de> Deserialize<'de>>(raw: &str) -> Vec<T> {
    serde_json::from_str::<Vec<T>>(raw.trim_start_matches('\u{feff}')).unwrap_or_default()
}

pub fn load_json_vec<T: for<'de> Deserialize<'de>>(filename: &str) -> Vec<T> {
    let path = qagm_data_dir().join(filename);
    fs::read_to_string(path)
        .ok()
        .map(|t| parse_json_vec_str::<T>(&t))
        .unwrap_or_default()
}

pub fn save_json_vec<T: Serialize>(filename: &str, items: &[T]) {
    let dir = qagm_data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(body) = serde_json::to_string_pretty(items) {
        let _ = fs::write(dir.join(filename), body);
    }
}

pub fn append_gm_log_file(line: &str) {
    let dir = qagm_data_dir().join("logs");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(format!("qagm_{}.log", Local::now().format("%y_%m_%d")));
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

// ── Parsers ───────────────────────────────────────────────────

/// Parse multiline GM input into `(kind, command)` pairs (`"server"` or `"client"`).
pub fn parse_mixed_gm_lines(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let low = trimmed.to_ascii_lowercase();
        if let Some(rest) = strip_prefix_ci(trimmed, &low, &["client:", "[client]", "客户端:", "客户端："]) {
            if !rest.is_empty() {
                out.push(("client".to_string(), rest));
            }
        } else if let Some(rest) = strip_prefix_ci(trimmed, &low, &["server:", "[server]", "服务器:", "服务器："]) {
            if !rest.is_empty() {
                out.push(("server".to_string(), rest));
            }
        } else {
            out.push(("server".to_string(), trimmed.to_string()));
        }
    }
    out
}

fn strip_prefix_ci(orig: &str, low: &str, prefixes: &[&str]) -> Option<String> {
    for p in prefixes {
        if low.starts_with(p) {
            return Some(orig[p.len()..].trim().to_string());
        }
    }
    None
}

/// Parse TXT preset blocks (`[group/name]` or `[name]`).
pub fn parse_txt_presets(raw: &str) -> Vec<ComplexPreset> {
    let mut items = Vec::new();
    let mut cur_group = String::from("导入");
    let mut cur_name = String::new();
    let mut cur_lines: Vec<String> = Vec::new();

    let flush = |items: &mut Vec<ComplexPreset>, g: &str, n: &str, lines: &mut Vec<String>| {
        if !n.is_empty() && !lines.is_empty() {
            items.push(ComplexPreset {
                group: g.to_string(),
                name: n.to_string(),
                command: lines.join("\n"),
            });
        }
        lines.clear();
    };

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("//") {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') && t.len() > 2 {
            flush(&mut items, &cur_group, &cur_name, &mut cur_lines);
            let inner = &t[1..t.len() - 1];
            if let Some((g, n)) = inner.split_once('/') {
                cur_group = g.trim().to_string();
                cur_name = n.trim().to_string();
            } else {
                cur_group = "默认".to_string();
                cur_name = inner.trim().to_string();
            }
        } else {
            cur_lines.push(t.to_string());
        }
    }
    flush(&mut items, &cur_group, &cur_name, &mut cur_lines);
    items
}

pub fn build_npc_setattr_command(rid: &str, attr: &NpcAttrItem, new_val: &str) -> (String, String) {
    if attr.command_kind.eq_ignore_ascii_case("client") {
        if attr.data_type.eq_ignore_ascii_case("str") || attr.data_type.eq_ignore_ascii_case("string") {
            let b64 = base64::engine::general_purpose::STANDARD.encode(new_val.as_bytes());
            return (
                "client".into(),
                format!("npcdbg setattr {rid} {} str b64:{b64}", attr.attr_id),
            );
        }
        let dt = if attr.data_type.is_empty() { "int" } else { &attr.data_type };
        return (
            "client".into(),
            format!("npcdbg setattr {rid} {} {dt} {new_val}", attr.attr_id),
        );
    }
    if !attr.set_cmd.trim().is_empty() {
        ("server".into(), format!("{} {new_val}", attr.set_cmd.trim()))
    } else {
        ("server".into(), format!("set_attr {rid} {} {new_val}", attr.attr_id))
    }
}

// ── HTTP Calls ────────────────────────────────────────────────

pub fn fetch_status(base_url: &str, timeout_secs: u64) -> Result<QagmStatus, String> {
    let url = format!("{}/status", normalize_base_url(base_url));
    let resp = make_agent(timeout_secs)
        .get(&url)
        .call()
        .map_err(|e| format!("连接 QAGM Bridge 失败: {e}"))?;
    resp.into_json::<QagmStatus>()
        .map_err(|e| format!("解析 /status 失败: {e}"))
}

pub fn discover_bridge(preferred_url: &str) -> Result<(String, QagmStatus), String> {
    let mut candidates = Vec::new();
    let pref = normalize_base_url(preferred_url);
    candidates.push(pref);

    // Check Summer.QAGM/bridge.json on Windows (%LOCALAPPDATA% & %APPDATA%) and Unix
    let mut bridge_files = Vec::new();
    for env_key in &["LOCALAPPDATA", "APPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            bridge_files.push(PathBuf::from(base).join("Summer.QAGM").join("bridge.json"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        bridge_files.push(PathBuf::from(&home).join(".local/share/Summer.QAGM/bridge.json"));
        bridge_files.push(PathBuf::from(&home).join("Library/Application Support/Summer.QAGM/bridge.json"));
    }
    for bf in bridge_files {
        if let Ok(txt) = fs::read_to_string(&bf) {
            if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                if let Some(port) = v.get("port").and_then(|p| p.as_i64()) {
                    let u = format!("http://127.0.0.1:{port}");
                    if !candidates.contains(&u) {
                        candidates.push(u);
                    }
                }
            }
        }
    }

    for port in 8790..=8799 {
        let u = format!("http://127.0.0.1:{port}");
        if !candidates.contains(&u) {
            candidates.push(u);
        }
    }

    for cand in candidates {
        if let Ok(st) = fetch_status(&cand, 2) {
            if st.running {
                return Ok((cand, st));
            }
        }
    }
    Err("未发现运行中的 Unity QAGM Bridge（127.0.0.1:8790~8799）".into())
}

pub fn send_gm(base_url: &str, kind: &str, command: &str) -> Result<GmResponse, String> {
    let url = format!("{}/gm", normalize_base_url(base_url));
    let resp = make_agent(6)
        .post(&url)
        .send_json(json!({ "kind": kind, "command": command }))
        .map_err(|e| format!("发送 GM 失败: {e}"))?;
    resp.into_json::<GmResponse>()
        .map_err(|e| format!("解析 /gm 响应失败: {e}"))
}

pub fn fetch_combat_state(base_url: &str) -> Result<CombatState, String> {
    let url = format!("{}/combat_state", normalize_base_url(base_url));
    make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| format!("查询战斗状态失败: {e}"))?
        .into_json::<CombatState>()
        .map_err(|e| e.to_string())
}

pub fn fetch_monitor(base_url: &str, enable: Option<bool>, since: Option<i64>) -> Result<MonitorResponse, String> {
    let mut qs = Vec::new();
    if let Some(e) = enable {
        qs.push(format!("enable={}", if e { 1 } else { 0 }));
    }
    if let Some(s) = since {
        qs.push(format!("since={s}"));
    }
    let suffix = if qs.is_empty() {
        String::new()
    } else {
        format!("?{}", qs.join("&"))
    };
    let url = format!("{}/monitor{suffix}", normalize_base_url(base_url));
    make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json::<MonitorResponse>()
        .map_err(|e| e.to_string())
}

pub fn fetch_llm_verbs(base_url: &str, after: i64) -> Result<LlmVerbsResponse, String> {
    let url = format!("{}/llm/verbs?after={after}", normalize_base_url(base_url));
    make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json::<LlmVerbsResponse>()
        .map_err(|e| e.to_string())
}

pub fn fetch_npc_list(base_url: &str, filter: &str, self_rid: &str) -> Result<Vec<NpcListItem>, String> {
    let enc = urlencoding::encode(filter);
    let url = format!("{}/npc/list?filter={enc}&typeMask=17&includeUntyped=0", normalize_base_url(base_url));
    let v: Value = make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())?;
    let items: Vec<NpcListItem> = v
        .get("items")
        .and_then(|x| serde_json::from_value(x.clone()).ok())
        .unwrap_or_default();
    Ok(items
        .into_iter()
        .filter(|it| !it.is_player && (self_rid.is_empty() || it.rid != self_rid))
        .collect())
}

pub fn fetch_npc_detail(base_url: &str, rid: &str, attr_filter: &str) -> Result<NpcDetail, String> {
    let enc_rid = urlencoding::encode(rid);
    let enc_f = urlencoding::encode(attr_filter);
    let url = format!(
        "{}/npc/detail?rid={enc_rid}&attrOffset=0&attrLimit=80&attrFilter={enc_f}",
        normalize_base_url(base_url)
    );
    make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json::<NpcDetail>()
        .map_err(|e| e.to_string())
}

pub fn fetch_entities(base_url: &str, max_dist: f64) -> Result<Vec<EntityItem>, String> {
    let url = format!("{}/npc/entities?maxDistance={max_dist}", normalize_base_url(base_url));
    let v: Value = make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())?;
    Ok(v.get("items")
        .and_then(|x| serde_json::from_value(x.clone()).ok())
        .unwrap_or_default())
}

pub fn fetch_init_pos(base_url: &str) -> Result<InitPosResponse, String> {
    let url = format!("{}/init_pos", normalize_base_url(base_url));
    make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json::<InitPosResponse>()
        .map_err(|e| e.to_string())
}

pub fn fetch_missions(base_url: &str, sig: &str) -> Result<MissionListResponse, String> {
    let enc = urlencoding::encode(sig);
    let url = format!("{}/mission/list?sig={enc}", normalize_base_url(base_url));
    make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json::<MissionListResponse>()
        .map_err(|e| e.to_string())
}

pub fn fetch_cutscene(base_url: &str) -> Result<CutsceneState, String> {
    let url = format!("{}/mission/cs", normalize_base_url(base_url));
    make_agent(6)
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json::<CutsceneState>()
        .map_err(|e| e.to_string())
}

pub fn skip_cutscene(base_url: &str) -> Result<GmResponse, String> {
    let url = format!("{}/mission/cs/skip", normalize_base_url(base_url));
    make_agent(6)
        .post(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json::<GmResponse>()
        .map_err(|e| e.to_string())
}

pub fn resync_server_time(base_url: &str) -> Result<GmResponse, String> {
    let url = format!("{}/server_time/resync", normalize_base_url(base_url));
    make_agent(6)
        .post(&url)
        .send_json(json!({}))
        .map_err(|e| e.to_string())?
        .into_json::<GmResponse>()
        .map_err(|e| e.to_string())
}

// ── ShareServer ("云端洞府") ──────────────────────────────────

pub fn share_fetch_presets(share_url: &str) -> Result<Vec<ComplexPreset>, String> {
    let url = format!("{}/api/complex_presets", normalize_base_url(share_url));
    let v: Value = make_agent(6).get(&url).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
    Ok(v.get("items").and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default())
}

pub fn share_fetch_maps(share_url: &str) -> Result<Vec<TeleportMap>, String> {
    let url = format!("{}/api/teleport_maps", normalize_base_url(share_url));
    let v: Value = make_agent(6).get(&url).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
    Ok(v.get("items").and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default())
}

pub fn share_fetch_points(share_url: &str) -> Result<Vec<TeleportPoint>, String> {
    let url = format!("{}/api/teleport_points", normalize_base_url(share_url));
    let v: Value = make_agent(6).get(&url).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
    Ok(v.get("items").and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default())
}

pub fn share_save_preset(share_url: &str, p: &ComplexPreset) -> Result<(), String> {
    let url = format!("{}/api/complex_presets", normalize_base_url(share_url));
    make_agent(6).post(&url).send_json(json!(p)).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn share_save_point(share_url: &str, pt: &TeleportPoint) -> Result<(), String> {
    let url = format!("{}/api/teleport_points", normalize_base_url(share_url));
    make_agent(6).post(&url).send_json(json!(pt)).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_gm_lines_parse_correctly() {
        let lines = parse_mixed_gm_lines(
            "# comment\nclient: teleport 1 2 3\n客户端：logout\nserver: clear_cd\nadd_buff 100 0 5000\n",
        );
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], ("client".into(), "teleport 1 2 3".into()));
        assert_eq!(lines[1], ("client".into(), "logout".into()));
        assert_eq!(lines[2], ("server".into(), "clear_cd".into()));
        assert_eq!(lines[3], ("server".into(), "add_buff 100 0 5000".into()));
    }

    #[test]
    fn txt_presets_parse_groups() {
        let presets = parse_txt_presets("[战斗/清CD]\nclear_cd\n[满血]\nclient: set_infinite_hp 1\n");
        assert_eq!(presets.len(), 2);
        assert_eq!(presets[0].group, "战斗");
        assert_eq!(presets[0].name, "清CD");
        assert_eq!(presets[1].group, "默认");
    }

    #[test]
    fn json_vec_strips_utf8_bom() {
        let with_bom = "\u{feff}[{\"group\":\"战斗\",\"name\":\"清CD\",\"command\":\"clear_cd\"}]";
        let items: Vec<ComplexPreset> = parse_json_vec_str(with_bom);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "清CD");
    }
}
