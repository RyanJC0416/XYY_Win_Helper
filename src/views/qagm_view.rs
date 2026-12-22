use crate::clients::qagm::{
    self, build_npc_setattr_command, parse_mixed_gm_lines, CombatState, ComplexPreset, CutsceneState, EntityItem,
    InitPosResponse, LlmVerbItem, MissionListItem, MonitorItem, NpcDetail, NpcListItem, QagmSettings, QagmStatus,
    TeleportMap, TeleportPoint,
};
use crate::theme::{badge, card, log_box, palette, section_title};
use chrono::Local;
use egui::{RichText, Ui};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QagmTab {
    Commands,
    AccountTeleport,
    CombatEnv,
    NpcEntity,
    MissionCs,
    MonitorLlm,
}

pub enum QagmEvent {
    BridgeStatus(Result<(String, QagmStatus), String>),
    GmLog(String),
    CombatLoaded(Result<CombatState, String>),
    InitPosLoaded(Result<InitPosResponse, String>),
    NpcListLoaded(Result<Vec<NpcListItem>, String>),
    NpcDetailLoaded(Result<NpcDetail, String>),
    EntitiesLoaded(Result<Vec<EntityItem>, String>),
    MissionsLoaded(Result<(String, Vec<MissionListItem>, String), String>),
    CutsceneLoaded(Result<CutsceneState, String>),
    MonitorPolled(Result<(bool, i64, Vec<MonitorItem>), String>),
    LlmPolled(Result<(i64, Vec<LlmVerbItem>), String>),
    ShareSynced(Result<(Vec<ComplexPreset>, Vec<TeleportMap>, Vec<TeleportPoint>), String>),
}

pub struct QagmViewState {
    pub settings: QagmSettings,
    pub status: Option<QagmStatus>,
    tab: QagmTab,
    pub gm_input: String,
    pub presets: Vec<ComplexPreset>,
    pub new_preset_group: String,
    pub new_preset_name: String,
    pub preset_filter: String,

    pub account_input: String,
    pub account_history: Vec<String>,
    pub tp_maps: Vec<TeleportMap>,
    pub tp_points: Vec<TeleportPoint>,
    pub init_pos: Option<InitPosResponse>,
    pub new_tp_name: String,
    pub new_tp_group: String,

    pub combat: CombatState,
    pub no_cd: bool,
    pub ff_seconds: String,

    pub npc_filter: String,
    pub npcs: Vec<NpcListItem>,
    pub selected_npc_rid: String,
    pub npc_detail: Option<NpcDetail>,
    pub npc_attr_filter: String,
    pub npc_edit_vals: std::collections::HashMap<i32, String>,
    pub entities: Vec<EntityItem>,

    pub mission_sig: String,
    pub mission_summary: String,
    pub missions: Vec<MissionListItem>,
    pub quest_id_input: String,
    pub cutscene: Option<CutsceneState>,

    pub monitor_enabled: bool,
    pub monitor_seq: i64,
    pub monitor_items: Vec<MonitorItem>,
    pub llm_seq: i64,
    pub llm_items: Vec<LlmVerbItem>,

    pub gm_logs: Vec<String>,
    pub toast: Option<(bool, String)>,
    pub last_heartbeat: Instant,
    pub last_monitor_poll: Instant,

    tx: Sender<QagmEvent>,
    rx: Receiver<QagmEvent>,
}

impl Default for QagmViewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            settings: QagmSettings::default(),
            status: None,
            tab: QagmTab::Commands,
            gm_input: String::new(),
            presets: Vec::new(),
            new_preset_group: "常用".into(),
            new_preset_name: String::new(),
            preset_filter: String::new(),
            account_input: String::new(),
            account_history: Vec::new(),
            tp_maps: Vec::new(),
            tp_points: Vec::new(),
            init_pos: None,
            new_tp_name: String::new(),
            new_tp_group: "常用".into(),
            combat: CombatState {
                client_ai: true,
                damage_ratio: 1.0,
                speed_ratio: 1.0,
                ..Default::default()
            },
            no_cd: false,
            ff_seconds: "3600".into(),
            npc_filter: String::new(),
            npcs: Vec::new(),
            selected_npc_rid: String::new(),
            npc_detail: None,
            npc_attr_filter: String::new(),
            npc_edit_vals: std::collections::HashMap::new(),
            entities: Vec::new(),
            mission_sig: String::new(),
            mission_summary: String::new(),
            missions: Vec::new(),
            quest_id_input: String::new(),
            cutscene: None,
            monitor_enabled: false,
            monitor_seq: 0,
            monitor_items: Vec::new(),
            llm_seq: 0,
            llm_items: Vec::new(),
            gm_logs: Vec::new(),
            toast: None,
            last_heartbeat: Instant::now() - Duration::from_secs(60),
            last_monitor_poll: Instant::now(),
            tx,
            rx,
        }
    }
}

impl QagmViewState {
    pub fn init_for_workspace(&mut self, workspace: &str) {
        qagm::seed_from_workspace_if_missing(workspace);
        self.settings = qagm::load_settings(workspace);
        self.presets = qagm::load_json_vec("complex_presets.json");
        self.tp_maps = qagm::load_json_vec("teleport_maps.json");
        self.tp_points = qagm::load_json_vec("teleport_points.json");
        self.account_history = qagm::load_json_vec("account_history.json");
        if let Some(first) = self.account_history.first() {
            self.account_input = first.clone();
        }
    }

    pub fn is_connected(&self) -> bool {
        self.status.as_ref().map(|s| s.running).unwrap_or(false)
    }

    pub fn trigger_discover(&mut self) {
        self.last_heartbeat = Instant::now();
        let pref = self.settings.bridge_url.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(QagmEvent::BridgeStatus(qagm::discover_bridge(&pref)));
        });
    }

    pub fn send_single(&self, kind: &str, command: &str) {
        let base = self.settings.bridge_url.clone();
        let k = kind.to_string();
        let cmd = command.to_string();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let ts = Local::now().format("%H:%M:%S");
            let line = match qagm::send_gm(&base, &k, &cmd) {
                Ok(resp) => {
                    let tag = if resp.succeeded() { "OK" } else { "FAIL" };
                    format!("[{ts}] [{k}] [{tag}] {cmd} // {}", resp.summary())
                }
                Err(e) => format!("[{ts}] [{k}] [FAIL] {cmd} // {e}"),
            };
            qagm::append_gm_log_file(&line);
            let _ = tx.send(QagmEvent::GmLog(line));
        });
    }

    pub fn send_mixed_batch(&self, raw: &str) {
        let lines = parse_mixed_gm_lines(raw);
        if lines.is_empty() {
            return;
        }
        let base = self.settings.bridge_url.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            for (k, cmd) in lines {
                let ts = Local::now().format("%H:%M:%S");
                match qagm::send_gm(&base, &k, &cmd) {
                    Ok(resp) => {
                        let tag = if resp.succeeded() { "OK" } else { "FAIL" };
                        let line = format!("[{ts}] [{k}] [{tag}] {cmd} // {}", resp.summary());
                        qagm::append_gm_log_file(&line);
                        let _ = tx.send(QagmEvent::GmLog(line));
                    }
                    Err(e) => {
                        let line = format!("[{ts}] [{k}] [FAIL] {cmd} // {e}（已中止剩余批量指令）");
                        qagm::append_gm_log_file(&line);
                        let _ = tx.send(QagmEvent::GmLog(line));
                        break;
                    }
                }
            }
        });
    }

    pub fn poll(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                QagmEvent::BridgeStatus(res) => match res {
                    Ok((url, st)) => {
                        if self.settings.bridge_url != url {
                            self.settings.bridge_url = url;
                            qagm::save_settings(&self.settings);
                        }
                        self.status = Some(st);
                    }
                    Err(_) => {
                        self.status = None;
                    }
                },
                QagmEvent::GmLog(l) => {
                    self.gm_logs.push(l);
                    if self.gm_logs.len() > 500 {
                        self.gm_logs.drain(0..100);
                    }
                }
                QagmEvent::CombatLoaded(res) => match res {
                    Ok(c) => self.combat = c,
                    Err(e) => self.toast = Some((false, e)),
                },
                QagmEvent::InitPosLoaded(res) => match res {
                    Ok(p) => self.init_pos = Some(p),
                    Err(e) => self.toast = Some((false, e)),
                },
                QagmEvent::NpcListLoaded(res) => match res {
                    Ok(list) => self.npcs = list,
                    Err(e) => self.toast = Some((false, e)),
                },
                QagmEvent::NpcDetailLoaded(res) => match res {
                    Ok(d) => {
                        self.npc_edit_vals.clear();
                        for a in &d.attrs {
                            self.npc_edit_vals.insert(a.attr_id, a.value.clone());
                        }
                        self.npc_detail = Some(d);
                    }
                    Err(e) => self.toast = Some((false, e)),
                },
                QagmEvent::EntitiesLoaded(res) => match res {
                    Ok(list) => self.entities = list,
                    Err(e) => self.toast = Some((false, e)),
                },
                QagmEvent::MissionsLoaded(res) => match res {
                    Ok((sig, items, summary)) => {
                        self.mission_sig = sig;
                        self.missions = items;
                        self.mission_summary = summary;
                    }
                    Err(e) => self.toast = Some((false, e)),
                },
                QagmEvent::CutsceneLoaded(res) => match res {
                    Ok(cs) => self.cutscene = Some(cs),
                    Err(e) => self.toast = Some((false, e)),
                },
                QagmEvent::MonitorPolled(res) => {
                    if let Ok((en, seq, items)) = res {
                        self.monitor_enabled = en;
                        self.monitor_seq = seq;
                        self.monitor_items.extend(items);
                        if self.monitor_items.len() > 500 {
                            let drop_n = self.monitor_items.len() - 500;
                            self.monitor_items.drain(0..drop_n);
                        }
                    }
                }
                QagmEvent::LlmPolled(res) => {
                    if let Ok((seq, items)) = res {
                        self.llm_seq = seq;
                        self.llm_items.extend(items);
                        if self.llm_items.len() > 500 {
                            let drop_n = self.llm_items.len() - 500;
                            self.llm_items.drain(0..drop_n);
                        }
                    }
                }
                QagmEvent::ShareSynced(res) => match res {
                    Ok((p, m, pts)) => {
                        self.presets = p;
                        self.tp_maps = m;
                        self.tp_points = pts;
                        qagm::save_json_vec("complex_presets.json", &self.presets);
                        qagm::save_json_vec("teleport_maps.json", &self.tp_maps);
                        qagm::save_json_vec("teleport_points.json", &self.tp_points);
                        self.toast = Some((true, "已从云端洞府同步预设与传送点".into()));
                    }
                    Err(e) => self.toast = Some((false, format!("云端洞府同步失败: {e}"))),
                },
            }
        }

        // 10s bridge heartbeat
        if self.last_heartbeat.elapsed() >= Duration::from_secs(10) {
            self.trigger_discover();
        }

        // 800ms monitor polling when active
        if self.monitor_enabled && self.is_connected() && self.last_monitor_poll.elapsed() >= Duration::from_millis(800) {
            self.last_monitor_poll = Instant::now();
            let base = self.settings.bridge_url.clone();
            let since = self.monitor_seq;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let res = qagm::fetch_monitor(&base, None, Some(since))
                    .map(|r| (r.enabled, r.last_seq, r.items));
                let _ = tx.send(QagmEvent::MonitorPolled(res));
            });
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, dark: bool) {
        self.poll();
        let pal = palette(dark);

        ui.horizontal(|ui| {
            ui.heading("QA 御令台");
            if let Some(st) = &self.status {
                let info = if st.is_logged_in() {
                    format!("已连 {} · {} (Map {})", st.port, st.role_name, st.map_id)
                } else {
                    format!("已连 Bridge :{}（未登录角色）", st.port)
                };
                badge(ui, &info, pal.ok);
            } else {
                badge(ui, "未检测到 Unity QAGM Bridge", pal.muted);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("自动探测 Bridge").clicked() {
                    self.trigger_discover();
                }
                if !self.settings.share_server_url.is_empty() && ui.button("同步云端洞府").clicked() {
                    let s_url = self.settings.share_server_url.clone();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let res = (|| {
                            let p = qagm::share_fetch_presets(&s_url)?;
                            let m = qagm::share_fetch_maps(&s_url)?;
                            let pts = qagm::share_fetch_points(&s_url)?;
                            Ok((p, m, pts))
                        })();
                        let _ = tx.send(QagmEvent::ShareSynced(res));
                    });
                }
                ui.add(egui::TextEdit::singleline(&mut self.settings.bridge_url).desired_width(165.0));
            });
        });

        if let Some((ok, msg)) = &self.toast {
            ui.add_space(4.0);
            badge(ui, msg, if *ok { pal.ok } else { pal.err });
        }

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.tab, QagmTab::Commands, "快捷指令 & 预设");
            ui.selectable_value(&mut self.tab, QagmTab::AccountTeleport, "账号与传送");
            ui.selectable_value(&mut self.tab, QagmTab::CombatEnv, "战斗与环境");
            ui.selectable_value(&mut self.tab, QagmTab::NpcEntity, "NPC 与实体");
            ui.selectable_value(&mut self.tab, QagmTab::MissionCs, "任务与演出");
            ui.selectable_value(&mut self.tab, QagmTab::MonitorLlm, "属性监控 & LLM");
        });
        ui.add_space(6.0);

        match self.tab {
            QagmTab::Commands => self.ui_commands(ui, dark),
            QagmTab::AccountTeleport => self.ui_account_teleport(ui, dark),
            QagmTab::CombatEnv => self.ui_combat_env(ui, dark),
            QagmTab::NpcEntity => self.ui_npc_entity(ui, dark),
            QagmTab::MissionCs => self.ui_mission_cs(ui, dark),
            QagmTab::MonitorLlm => self.ui_monitor_llm(ui, dark),
        }

        // Bottom GM log drawer
        ui.add_space(6.0);
        card(ui, dark, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.settings.show_log_drawer, "GM 指令日志抽屉");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("清空").clicked() {
                        self.gm_logs.clear();
                    }
                });
            });
            if self.settings.show_log_drawer {
                log_box(ui, "qagm_gm_logs", &self.gm_logs, 115.0, dark);
            }
        });
    }

    fn ui_commands(&mut self, ui: &mut Ui, dark: bool) {
        let pal = palette(dark);
        ui.columns(2, |cols| {
            card(&mut cols[0], dark, |ui| {
                section_title(ui, "批量混合 GM 指令", "支持 client: / server: 前缀，默认 server", dark);
                ui.add(
                    egui::TextEdit::multiline(&mut self.gm_input)
                        .desired_rows(7)
                        .desired_width(ui.available_width())
                        .hint_text("示例:\nclear_cd\nclient: set_infinite_hp 1"),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("发送执行").clicked() {
                        let txt = self.gm_input.clone();
                        self.send_mixed_batch(&txt);
                    }
                    if ui.button("清空输入").clicked() {
                        self.gm_input.clear();
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_preset_group).desired_width(64.0).hint_text("分组"));
                    ui.add(egui::TextEdit::singleline(&mut self.new_preset_name).desired_width(100.0).hint_text("预设名"));
                    if ui.small_button("存为预设").clicked()
                        && !self.new_preset_name.trim().is_empty()
                        && !self.gm_input.trim().is_empty()
                    {
                        let p = ComplexPreset {
                            group: self.new_preset_group.trim().to_string(),
                            name: self.new_preset_name.trim().to_string(),
                            command: self.gm_input.clone(),
                        };
                        self.presets.push(p.clone());
                        qagm::save_json_vec("complex_presets.json", &self.presets);
                        if !self.settings.share_server_url.is_empty() {
                            let s_url = self.settings.share_server_url.clone();
                            thread::spawn(move || {
                                let _ = qagm::share_save_preset(&s_url, &p);
                            });
                        }
                        self.new_preset_name.clear();
                        self.toast = Some((true, "已保存预设".into()));
                    }
                });
            });

            card(&mut cols[1], dark, |ui| {
                ui.horizontal(|ui| {
                    section_title(ui, "复合指令预设", &format!("共 {} 条", self.presets.len()), dark);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("导入 TXT").clicked() {
                            if let Some(path) = rfd::FileDialog::new().add_filter("TXT", &["txt"]).pick_file() {
                                if let Ok(txt) = std::fs::read_to_string(&path) {
                                    let imported = qagm::parse_txt_presets(&txt);
                                    let n = imported.len();
                                    self.presets.extend(imported);
                                    qagm::save_json_vec("complex_presets.json", &self.presets);
                                    self.toast = Some((true, format!("已导入 {n} 条预设")));
                                }
                            }
                        }
                    });
                });
                ui.add(egui::TextEdit::singleline(&mut self.preset_filter).hint_text("筛选预设...").desired_width(ui.available_width()));
                ui.add_space(4.0);
                let q = self.preset_filter.trim().to_ascii_lowercase();
                let mut run_cmd: Option<String> = None;
                let mut load_cmd: Option<String> = None;
                let mut delete_idx: Option<usize> = None;
                egui::ScrollArea::vertical().id_salt("qagm_presets").max_height(230.0).show(ui, |ui| {
                    for (i, p) in self.presets.iter().enumerate() {
                        if !q.is_empty()
                            && !p.name.to_ascii_lowercase().contains(&q)
                            && !p.group.to_ascii_lowercase().contains(&q)
                        {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            badge(ui, &p.group, pal.accent);
                            ui.label(RichText::new(&p.name).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("删").clicked() {
                                    delete_idx = Some(i);
                                }
                                if ui.small_button("填入").clicked() {
                                    load_cmd = Some(p.command.clone());
                                }
                                if ui.small_button("执行").clicked() {
                                    run_cmd = Some(p.command.clone());
                                }
                            });
                        });
                    }
                });
                if let Some(cmd) = run_cmd {
                    self.send_mixed_batch(&cmd);
                }
                if let Some(cmd) = load_cmd {
                    self.gm_input = cmd;
                }
                if let Some(i) = delete_idx {
                    self.presets.remove(i);
                    qagm::save_json_vec("complex_presets.json", &self.presets);
                }
            });
        });
    }

    fn ui_account_teleport(&mut self, ui: &mut Ui, dark: bool) {
        let pal = palette(dark);
        card(ui, dark, |ui| {
            section_title(ui, "账号快速登录", "1~12 字符账号名 · MRU 历史记录", dark);
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.account_input).desired_width(150.0).hint_text("账号名"));
                if ui.button("登录账号").clicked() {
                    let acc = self.account_input.trim().to_string();
                    if !acc.is_empty() && acc.chars().count() <= 12 {
                        self.send_single("client", &format!("loginwithaccount {acc}"));
                        self.account_history.retain(|x| x != &acc);
                        self.account_history.insert(0, acc);
                        self.account_history.truncate(20);
                        qagm::save_json_vec("account_history.json", &self.account_history);
                    }
                }
                if ui.button("登出 (logout)").clicked() {
                    self.send_single("client", "logout");
                }
                if ui.button("读取当前坐标").clicked() {
                    let base = self.settings.bridge_url.clone();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let _ = tx.send(QagmEvent::InitPosLoaded(qagm::fetch_init_pos(&base)));
                    });
                }
            });
            if !self.account_history.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for acc in self.account_history.clone().iter().take(10) {
                        if ui.small_button(acc).clicked() {
                            self.account_input = acc.clone();
                            self.send_single("client", &format!("loginwithaccount {acc}"));
                        }
                    }
                });
            }
            if let Some(pos) = &self.init_pos {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!(
                        "当前位置: Map {} ({:.1}, {:.1}, {:.1})",
                        pos.current_map_id, pos.current_x, pos.current_y, pos.current_z
                    )).color(pal.accent));
                    ui.add(egui::TextEdit::singleline(&mut self.new_tp_group).desired_width(60.0).hint_text("分组"));
                    ui.add(egui::TextEdit::singleline(&mut self.new_tp_name).desired_width(110.0).hint_text("标记点名称"));
                    if ui.small_button("保存当前位置").clicked() && pos.current_map_id > 0 && !self.new_tp_name.trim().is_empty() {
                        let pt = TeleportPoint {
                            name: self.new_tp_name.trim().to_string(),
                            group: self.new_tp_group.trim().to_string(),
                            map_id: pos.current_map_id,
                            x: pos.current_x,
                            y: pos.current_y,
                            z: pos.current_z,
                        };
                        self.tp_points.push(pt.clone());
                        qagm::save_json_vec("teleport_points.json", &self.tp_points);
                        if !self.settings.share_server_url.is_empty() {
                            let s_url = self.settings.share_server_url.clone();
                            thread::spawn(move || {
                                let _ = qagm::share_save_point(&s_url, &pt);
                            });
                        }
                        self.new_tp_name.clear();
                        self.toast = Some((true, "已保存传送点".into()));
                    }
                });
            }
        });

        ui.add_space(6.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], dark, |ui| {
                section_title(ui, "切图列表", &format!("{} 张地图", self.tp_maps.len()), dark);
                egui::ScrollArea::vertical().id_salt("tp_maps").max_height(180.0).show(ui, |ui| {
                    for m in self.tp_maps.clone() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} (Map {})", m.name, m.map_id));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("切图").clicked() {
                                    self.send_single("server", &format!("tp_to_inst {} 0", m.map_id));
                                }
                            });
                        });
                    }
                });
            });
            card(&mut cols[1], dark, |ui| {
                section_title(ui, "坐标传送点", &format!("{} 个坐标", self.tp_points.len()), dark);
                egui::ScrollArea::vertical().id_salt("tp_points").max_height(180.0).show(ui, |ui| {
                    for pt in self.tp_points.clone() {
                        ui.horizontal(|ui| {
                            ui.label(format!("[{}] {} (Map {})", pt.group, pt.name, pt.map_id));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("传送").clicked() {
                                    let cur_map = self.status.as_ref().map(|s| s.map_id).unwrap_or(0);
                                    if cur_map != pt.map_id && pt.map_id > 0 {
                                        self.send_single("server", &format!("tp_to_inst {} 0", pt.map_id));
                                    }
                                    self.send_single("client", &format!("teleport {:.2} {:.2} {:.2}", pt.x, pt.y, pt.z));
                                }
                            });
                        });
                    }
                });
            });
        });
    }

    fn ui_combat_env(&mut self, ui: &mut Ui, dark: bool) {
        card(ui, dark, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "战斗调试开关", "直接同步 Unity 运行态 /combat_state", dark);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("同步状态").clicked() {
                        let base = self.settings.bridge_url.clone();
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let _ = tx.send(QagmEvent::CombatLoaded(qagm::fetch_combat_state(&base)));
                        });
                    }
                });
            });

            let mut cmds: Vec<(&str, String)> = Vec::new();
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut self.combat.player_invincible, "玩家无敌").changed() {
                    cmds.push(("client", format!("set_player_invincible {}", self.combat.player_invincible as u8)));
                }
                if ui.checkbox(&mut self.combat.infinite_hp, "无限血").changed() {
                    cmds.push(("client", format!("set_infinite_hp {}", self.combat.infinite_hp as u8)));
                }
                if ui.checkbox(&mut self.combat.infinite_mp, "无限蓝").changed() {
                    cmds.push(("client", format!("set_infinite_mp {}", self.combat.infinite_mp as u8)));
                }
                if ui.checkbox(&mut self.combat.infinite_sp, "无限体力").changed() {
                    cmds.push(("client", format!("set_infinite_sp {}", self.combat.infinite_sp as u8)));
                }
                if ui.checkbox(&mut self.combat.infinite_essence_blood, "无限精血").changed() {
                    cmds.push(("client", format!("set_infinite_essence_blood {}", self.combat.infinite_essence_blood as u8)));
                }
                if ui.checkbox(&mut self.combat.hit_action_immune, "霸体(免受击动作)").changed() {
                    cmds.push(("client", format!("set_hit_action_immune {}", self.combat.hit_action_immune as u8)));
                }
                if ui.checkbox(&mut self.combat.hit_move_immune, "免击退").changed() {
                    cmds.push(("client", format!("set_hit_move_immune {}", self.combat.hit_move_immune as u8)));
                }
                if ui.checkbox(&mut self.combat.damage_numbers, "伤害飘字").changed() {
                    cmds.push(("client", format!("set_damage_numbers {}", self.combat.damage_numbers as u8)));
                }
                if ui.checkbox(&mut self.combat.client_ai, "客户端 AI").changed() {
                    cmds.push(("client", format!("set_client_ai {}", self.combat.client_ai as u8)));
                }
                if ui.checkbox(&mut self.combat.runtime_collision_wire, "碰撞线框").changed() {
                    cmds.push(("client", format!("set_runtime_collision_wire {}", self.combat.runtime_collision_wire as u8)));
                }
                if ui.checkbox(&mut self.no_cd, "全局无 CD").changed() {
                    if self.no_cd {
                        cmds.push(("server", "cd 0".into()));
                        cmds.push(("server", "clear_cd".into()));
                    } else {
                        cmds.push(("server", "cd 1".into()));
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("伤害倍率:");
                if ui.add(egui::Slider::new(&mut self.combat.damage_ratio, 0.1..=20.0)).drag_stopped() {
                    cmds.push(("client", format!("set_damage_ratio {:.2}", self.combat.damage_ratio)));
                }
                ui.label("移速倍率:");
                if ui.add(egui::Slider::new(&mut self.combat.speed_ratio, 0.2..=5.0)).drag_stopped() {
                    cmds.push(("client", format!("set_speed_ratio {:.2}", self.combat.speed_ratio)));
                }
                if ui.button("立即清 CD").clicked() {
                    cmds.push(("server", "clear_cd".into()));
                }
                if ui.button("自杀测试").clicked() {
                    cmds.push(("server", "suicide".into()));
                }
            });

            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label("服务器时间快进(秒):");
                ui.add(egui::TextEdit::singleline(&mut self.ff_seconds).desired_width(80.0));
                if ui.button("快进并同步时间").clicked() {
                    let sec = self.ff_seconds.trim().to_string();
                    let base = self.settings.bridge_url.clone();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let _ = qagm::send_gm(&base, "server", &format!("fast_forward_by_seconds {sec}"));
                        thread::sleep(Duration::from_millis(800));
                        let _ = qagm::resync_server_time(&base);
                        let _ = tx.send(QagmEvent::GmLog(format!("[OK] 快进 {sec}s 并触发时间同步")));
                    });
                }
                if ui.small_button("静音全部").clicked() {
                    cmds.push(("client", "mute all 1".into()));
                }
                if ui.small_button("取消静音").clicked() {
                    cmds.push(("client", "mute all 0".into()));
                }
            });

            for (k, c) in cmds {
                self.send_single(k, &c);
            }
        });
    }

    fn ui_npc_entity(&mut self, ui: &mut Ui, dark: bool) {
        let pal = palette(dark);
        ui.columns(2, |cols| {
            card(&mut cols[0], dark, |ui| {
                section_title(ui, "场景 NPC 列表", &format!("共 {} 个", self.npcs.len()), dark);
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.npc_filter).hint_text("筛选 NPC 名称...").desired_width(140.0));
                    if ui.small_button("刷新 NPC").clicked() {
                        let base = self.settings.bridge_url.clone();
                        let filter = self.npc_filter.clone();
                        let self_rid = self.status.as_ref().map(|s| s.role_rid.clone()).unwrap_or_default();
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let _ = tx.send(QagmEvent::NpcListLoaded(qagm::fetch_npc_list(&base, &filter, &self_rid)));
                        });
                    }
                    if ui.small_button("刷新实体").clicked() {
                        let base = self.settings.bridge_url.clone();
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let _ = tx.send(QagmEvent::EntitiesLoaded(qagm::fetch_entities(&base, 0.0)));
                        });
                    }
                });
                egui::ScrollArea::vertical().id_salt("qagm_npc_list").max_height(180.0).show(ui, |ui| {
                    for npc in self.npcs.clone() {
                        let sel = self.selected_npc_rid == npc.rid;
                        ui.horizontal(|ui| {
                            if ui.selectable_label(sel, format!("{} ({})", npc.name, npc.rid)).clicked() {
                                self.selected_npc_rid = npc.rid.clone();
                                let base = self.settings.bridge_url.clone();
                                let rid = npc.rid.clone();
                                let af = self.npc_attr_filter.clone();
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    let _ = tx.send(QagmEvent::NpcDetailLoaded(qagm::fetch_npc_detail(&base, &rid, &af)));
                                });
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("飞去").clicked() {
                                    self.send_single("client", &format!("npcdbg tp {}", npc.rid));
                                }
                                if ui.small_button("拉来").clicked() {
                                    self.send_single("server", &format!("mon_drag_to_actor {}", npc.rid));
                                }
                            });
                        });
                    }
                });
                if !self.entities.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(format!("附近可交互实体 ({})", self.entities.len())).strong().size(12.0));
                    egui::ScrollArea::vertical().id_salt("qagm_ent_list").max_height(90.0).show(ui, |ui| {
                        for e in &self.entities {
                            ui.label(RichText::new(format!("{} (TID {} · 阶段 {} · 距 {}m)", e.name, e.tid, e.stage, e.distance)).size(11.5).color(pal.muted));
                        }
                    });
                }
            });

            card(&mut cols[1], dark, |ui| {
                section_title(ui, "NPC 属性与 Buff 调试", "", dark);
                if let Some(d) = self.npc_detail.clone() {
                    ui.label(RichText::new(format!("{} (TID {} · RID {})", d.name, d.tid, d.rid)).strong());
                    ui.label(RichText::new(format!("位置: {}", d.local_pos)).size(11.5).color(pal.muted));
                    ui.horizontal(|ui| {
                        ui.label("Buff TID:");
                        ui.add(egui::TextEdit::singleline(&mut self.settings.last_buff_tid).desired_width(70.0));
                        ui.label("ms:");
                        ui.add(egui::TextEdit::singleline(&mut self.settings.last_buff_ms).desired_width(60.0));
                        if ui.small_button("挂 Buff").clicked() && !self.settings.last_buff_tid.trim().is_empty() {
                            self.send_single("server", &format!("add_buff {} {} {}", self.settings.last_buff_tid.trim(), d.rid, self.settings.last_buff_ms.trim()));
                        }
                        if ui.small_button("清 Buff").clicked() && !self.settings.last_buff_tid.trim().is_empty() {
                            self.send_single("server", &format!("del_buff {} {}", self.settings.last_buff_tid.trim(), d.rid));
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("qagm_npc_attrs").max_height(180.0).show(ui, |ui| {
                        for a in &d.attrs {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("{} ({})", a.label, a.attr_id)).size(11.5));
                                if a.editable {
                                    let entry = self.npc_edit_vals.entry(a.attr_id).or_insert_with(|| a.value.clone());
                                    ui.add(egui::TextEdit::singleline(entry).desired_width(70.0));
                                    if ui.small_button("改").clicked() {
                                        let (k, cmd) = build_npc_setattr_command(&d.rid, a, entry);
                                        self.send_single(&k, &cmd);
                                    }
                                } else {
                                    ui.label(RichText::new(&a.value).monospace().size(11.5).color(pal.muted));
                                }
                            });
                        }
                    });
                } else {
                    ui.label(RichText::new("请在左侧刷新并点击一个 NPC 查看属性").color(pal.muted));
                }
            });
        });
    }

    fn ui_mission_cs(&mut self, ui: &mut Ui, dark: bool) {
        let pal = palette(dark);
        card(ui, dark, |ui| {
            section_title(ui, "任务与剧情演出 (Cutscene)", &self.mission_summary, dark);
            ui.horizontal_wrapped(|ui| {
                if ui.button("刷新任务列表").clicked() {
                    let base = self.settings.bridge_url.clone();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let res = qagm::fetch_missions(&base, "").map(|r| (r.sig, r.items, r.summary));
                        let _ = tx.send(QagmEvent::MissionsLoaded(res));
                        let _ = tx.send(QagmEvent::CutsceneLoaded(qagm::fetch_cutscene(&base)));
                    });
                }
                if ui.button("跳过当前演出 (CS)").clicked() {
                    let base = self.settings.bridge_url.clone();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let msg = match qagm::skip_cutscene(&base) {
                            Ok(r) => format!("[OK] 跳过演出: {}", r.summary()),
                            Err(e) => format!("[FAIL] 跳过演出失败: {e}"),
                        };
                        let _ = tx.send(QagmEvent::GmLog(msg));
                    });
                }
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut self.quest_id_input).desired_width(90.0).hint_text("任务 ID"));
                if ui.small_button("接取").clicked() && !self.quest_id_input.trim().is_empty() {
                    self.send_single("server", &format!("quest_accept {}", self.quest_id_input.trim()));
                }
                if ui.small_button("完成步").clicked() && !self.quest_id_input.trim().is_empty() {
                    self.send_single("server", &format!("quest_step {} 1", self.quest_id_input.trim()));
                }
                if ui.small_button("提交").clicked() && !self.quest_id_input.trim().is_empty() {
                    self.send_single("server", &format!("quest_commit {} 1", self.quest_id_input.trim()));
                }
                if ui.small_button("重置").clicked() && !self.quest_id_input.trim().is_empty() {
                    self.send_single("server", &format!("quest_reset {}", self.quest_id_input.trim()));
                }
            });
            if let Some(cs) = &self.cutscene {
                if cs.playing {
                    badge(ui, &format!("演出播放中: {} ({})", cs.names, if cs.skippable { "可跳过" } else { "不可跳过" }), pal.warn);
                }
            }
            ui.separator();
            egui::ScrollArea::vertical().id_salt("qagm_missions").max_height(210.0).show(ui, |ui| {
                for m in &self.missions {
                    ui.horizontal(|ui| {
                        badge(ui, &m.st, if m.trk { pal.accent } else { pal.muted });
                        ui.label(RichText::new(format!("{} (GID {} · Step {})", m.n, m.gid, m.step)).size(12.0));
                    });
                }
            });
        });
    }

    fn ui_monitor_llm(&mut self, ui: &mut Ui, dark: bool) {
        let pal = palette(dark);
        ui.columns(2, |cols| {
            card(&mut cols[0], dark, |ui| {
                section_title(ui, "属性 / 货币 / 道具变化监控", "800ms 实时轮询", dark);
                ui.horizontal(|ui| {
                    if !self.monitor_enabled {
                        if ui.button("开启监控").clicked() {
                            self.monitor_items.clear();
                            self.monitor_seq = 0;
                            let base = self.settings.bridge_url.clone();
                            let tx = self.tx.clone();
                            thread::spawn(move || {
                                let res = qagm::fetch_monitor(&base, Some(true), Some(0))
                                    .map(|r| (r.enabled, r.last_seq, r.items));
                                let _ = tx.send(QagmEvent::MonitorPolled(res));
                            });
                        }
                    } else if ui.button("停止监控").clicked() {
                        self.monitor_enabled = false;
                        let base = self.settings.bridge_url.clone();
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let res = qagm::fetch_monitor(&base, Some(false), None)
                                .map(|r| (r.enabled, r.last_seq, r.items));
                            let _ = tx.send(QagmEvent::MonitorPolled(res));
                        });
                    }
                    if ui.small_button("清空").clicked() {
                        self.monitor_items.clear();
                    }
                });
                egui::ScrollArea::vertical().id_salt("qagm_mon_scroll").max_height(210.0).stick_to_bottom(true).show(ui, |ui| {
                    for it in &self.monitor_items {
                        let col = if it.delta >= 0 { pal.ok } else { pal.err };
                        ui.label(RichText::new(format!("[{}] {} : {} → {} ({:+})", it.kind, it.target, it.before, it.after, it.delta)).monospace().size(11.5).color(col));
                    }
                });
            });

            card(&mut cols[1], dark, |ui| {
                section_title(ui, "LLM 行为动词监控", "", dark);
                ui.horizontal(|ui| {
                    if ui.small_button("拉取最新").clicked() {
                        let base = self.settings.bridge_url.clone();
                        let after = self.llm_seq;
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let res = qagm::fetch_llm_verbs(&base, after).map(|r| (r.last_seq, r.items));
                            let _ = tx.send(QagmEvent::LlmPolled(res));
                        });
                    }
                    if ui.small_button("清空").clicked() {
                        self.llm_items.clear();
                    }
                });
                egui::ScrollArea::vertical().id_salt("qagm_llm_scroll").max_height(210.0).stick_to_bottom(true).show(ui, |ui| {
                    for v in &self.llm_items {
                        ui.label(RichText::new(format!("[{}] {} → {} ({}) {}", v.timestamp, v.source_name, v.target_name, v.action_type, v.content)).size(11.5));
                    }
                });
            });
        });
    }
}
