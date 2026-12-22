use crate::clients::psp::{
    self, PspConfigResult, PspEvent, PspStatusSnapshot, PspVersionItem,
};
use crate::config::AppConfig;
use crate::python_bridge::CancelHandle;
use crate::theme::{badge, card, log_box, palette, section_title};
use egui::{RichText, Ui};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

pub struct PspViewState {
    pub config: Option<PspConfigResult>,
    pub selected_server: String,
    pub status: Option<PspStatusSnapshot>,
    pub versions: Vec<PspVersionItem>,
    pub version_filter: String,
    pub selected_version: String,
    pub upgrade_mode: String,
    pub upload_mode: String,
    pub local_commit: String,
    pub exec_script: String,
    pub cmd_para: String,
    pub busy: bool,
    pub lock_fail_streak: u32,
    pub last_lock_renew: Instant,
    pub logs: Vec<String>,
    pub toast: Option<(bool, String)>,
    pub cancel: CancelHandle,
    tx: Sender<PspEvent>,
    rx: Receiver<PspEvent>,
}

impl Default for PspViewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            config: None,
            selected_server: String::new(),
            status: None,
            versions: Vec::new(),
            version_filter: String::new(),
            selected_version: String::new(),
            upgrade_mode: "keep".into(),
            upload_mode: "reload".into(),
            local_commit: String::new(),
            exec_script: String::new(),
            cmd_para: String::new(),
            busy: false,
            lock_fail_streak: 0,
            last_lock_renew: Instant::now(),
            logs: Vec::new(),
            toast: None,
            cancel: CancelHandle::new(),
            tx,
            rx,
        }
    }
}

impl PspViewState {
    pub fn refresh_config(&mut self, cfg: &AppConfig) {
        self.busy = true;
        psp::spawn_config(cfg.clone(), self.tx.clone());
    }

    pub fn is_locked(&self) -> bool {
        self.status.as_ref().map(|s| s.connected && s.locked).unwrap_or(false)
    }

    pub fn poll(&mut self, cfg: &AppConfig) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                PspEvent::ConfigDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(c) => {
                            if self.selected_server.is_empty() {
                                if !c.last_server.is_empty() {
                                    self.selected_server = c.last_server.clone();
                                } else if let Some(first) = c.servers.first() {
                                    self.selected_server = first.name.clone();
                                }
                            }
                            if let Some(lc) = &c.local_content_commit {
                                self.local_commit = lc.clone();
                            }
                            self.config = Some(c);
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                PspEvent::VersionsDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(v) => {
                            if let Some(lc) = v.local_content_commit {
                                self.local_commit = lc;
                            }
                            self.versions = v.items;
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                PspEvent::LockRenewDone(res) => match res {
                    Ok(r) => {
                        self.lock_fail_streak = 0;
                        if let Some(st) = &mut self.status {
                            st.locked = r.locked;
                            st.lock_owner = r.lock_owner;
                            st.lock_message = r.lock_message;
                        }
                    }
                    Err(_) => {
                        self.lock_fail_streak += 1;
                        if self.lock_fail_streak >= 2 {
                            if let Some(st) = &mut self.status {
                                st.locked = false;
                            }
                        }
                    }
                },
                PspEvent::StreamLog(l) => {
                    self.logs.push(l);
                    if self.logs.len() > 2000 {
                        self.logs.drain(0..500);
                    }
                }
                PspEvent::StatusUpdate(snap) => {
                    self.last_lock_renew = Instant::now();
                    self.status = Some(snap);
                }
                PspEvent::StreamDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(m) => self.toast = Some((true, m)),
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
            }
        }

        // 15s lock heartbeat while connected & locked
        if self.is_locked() && !self.selected_server.is_empty() && self.last_lock_renew.elapsed() >= Duration::from_secs(15) {
            self.last_lock_renew = Instant::now();
            psp::spawn_lock_renew(cfg.clone(), self.selected_server.clone(), self.tx.clone());
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, cfg: &AppConfig) {
        self.poll(cfg);
        let dark = cfg.dark_mode;
        let pal = palette(dark);

        ui.horizontal(|ui| {
            ui.heading("PSP 服务器版本");
            if let Some(st) = &self.status {
                badge(
                    ui,
                    if st.connected { &st.service_state } else { "未连接" },
                    match st.service_state.as_str() {
                        "running" => pal.ok,
                        "partial" => pal.warn,
                        _ => pal.muted,
                    },
                );
                if st.locked {
                    badge(ui, "已上锁 (15s 续租)", pal.ok);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.busy {
                    if ui.button("中止").clicked() {
                        self.cancel.cancel(false);
                    }
                } else if ui.button("加载 PSP 配置").clicked() {
                    self.refresh_config(cfg);
                }
            });
        });

        if let Some((ok, msg)) = &self.toast {
            ui.add_space(4.0);
            badge(ui, msg, if *ok { pal.ok } else { pal.err });
        }

        ui.add_space(6.0);

        // Connection & Service control bar
        card(ui, dark, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("目标私服:");
                if let Some(c) = &self.config {
                    egui::ComboBox::from_id_salt("psp_server_combo")
                        .selected_text(&self.selected_server)
                        .show_ui(ui, |ui| {
                            for srv in &c.servers {
                                ui.selectable_value(&mut self.selected_server, srv.name.clone(), &srv.name);
                            }
                        });
                }
                let has_srv = !self.selected_server.is_empty();
                if ui.add_enabled(!self.busy && has_srv, egui::Button::new("连接并锁定")).clicked() {
                    self.busy = true;
                    self.logs.clear();
                    psp::spawn_stream_cmd(
                        cfg.clone(),
                        vec!["status".into(), "--server".into(), self.selected_server.clone(), "--lock".into()],
                        self.cancel.clone(),
                        self.tx.clone(),
                    );
                }
                if ui.add_enabled(!self.busy && has_srv, egui::Button::new("刷新状态")).clicked() {
                    self.busy = true;
                    psp::spawn_stream_cmd(
                        cfg.clone(),
                        vec!["status".into(), "--server".into(), self.selected_server.clone()],
                        self.cancel.clone(),
                        self.tx.clone(),
                    );
                }
                if ui.add_enabled(has_srv, egui::Button::new("断开")).clicked() {
                    psp::spawn_disconnect(cfg.clone(), self.selected_server.clone());
                    self.status = None;
                }
                ui.separator();
                for (label, act) in [("启服", "start"), ("停服", "stop"), ("强重启", "force-restart")] {
                    if ui.add_enabled(!self.busy && has_srv, egui::Button::new(label)).clicked() {
                        self.busy = true;
                        self.logs.clear();
                        psp::spawn_stream_cmd(
                            cfg.clone(),
                            vec!["service".into(), "--server".into(), self.selected_server.clone(), "--action".into(), act.into()],
                            self.cancel.clone(),
                            self.tx.clone(),
                        );
                    }
                }
            });

            if let Some(st) = &self.status {
                if !st.version_summary.is_empty() {
                    ui.label(RichText::new(format!("远端版本: {}", st.version_summary)).size(11.5).color(pal.muted));
                }
            }
        });

        ui.add_space(6.0);

        ui.columns(2, |cols| {
            // Left: Version upgrade + Resource upload
            card(&mut cols[0], dark, |ui| {
                section_title(ui, "版本升级与资源上传", &format!("本地内容提交: {}", self.local_commit), dark);
                let has_srv = !self.selected_server.is_empty();
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!self.busy && has_srv, egui::Button::new("拉取版本列表")).clicked() {
                        self.busy = true;
                        psp::spawn_versions(cfg.clone(), self.selected_server.clone(), self.tx.clone());
                    }
                    egui::ComboBox::from_id_salt("psp_up_mode")
                        .selected_text(format!("模式: {}", self.upgrade_mode))
                        .show_ui(ui, |ui| {
                            for m in ["keep", "wipe", "auto", "hot"] {
                                ui.selectable_value(&mut self.upgrade_mode, m.into(), m);
                            }
                        });
                    if ui
                        .add_enabled(!self.busy && has_srv && !self.selected_version.is_empty(), egui::Button::new("执行升级"))
                        .clicked()
                    {
                        self.busy = true;
                        self.logs.clear();
                        psp::spawn_stream_cmd(
                            cfg.clone(),
                            vec![
                                "upgrade".into(),
                                "--server".into(),
                                self.selected_server.clone(),
                                "--mode".into(),
                                self.upgrade_mode.clone(),
                                "--version".into(),
                                self.selected_version.clone(),
                            ],
                            self.cancel.clone(),
                            self.tx.clone(),
                        );
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut self.version_filter).hint_text("筛选版本号...").desired_width(ui.available_width()));
                egui::ScrollArea::vertical().id_salt("psp_versions").max_height(140.0).show(ui, |ui| {
                    let q = self.version_filter.trim().to_ascii_lowercase();
                    let commit_tag = if self.local_commit.is_empty() {
                        String::new()
                    } else {
                        format!("_{}_", self.local_commit)
                    };
                    for v in &self.versions {
                        if !q.is_empty() && !v.name.to_ascii_lowercase().contains(&q) {
                            continue;
                        }
                        let matched = !commit_tag.is_empty() && v.name.contains(&commit_tag);
                        let label = if matched {
                            format!("★ {} [匹配本地]", v.name)
                        } else {
                            v.name.clone()
                        };
                        ui.selectable_value(&mut self.selected_version, v.name.clone(), label);
                    }
                });

                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("psp_upload_mode")
                        .selected_text(format!("上传: {}", self.upload_mode))
                        .show_ui(ui, |ui| {
                            for m in ["reload", "restart", "only"] {
                                ui.selectable_value(&mut self.upload_mode, m.into(), m);
                            }
                        });
                    if ui.add_enabled(!self.busy && has_srv, egui::Button::new("上传配置/资源")).clicked() {
                        self.busy = true;
                        self.logs.clear();
                        psp::spawn_stream_cmd(
                            cfg.clone(),
                            vec!["upload".into(), "--server".into(), self.selected_server.clone(), "--mode".into(), self.upload_mode.clone()],
                            self.cancel.clone(),
                            self.tx.clone(),
                        );
                    }
                    if ui.add_enabled(!self.busy, egui::Button::new("合本地地形")).clicked() {
                        self.busy = true;
                        self.logs.clear();
                        psp::spawn_stream_cmd(cfg.clone(), vec!["combine-res".into()], self.cancel.clone(), self.tx.clone());
                    }
                });

                // Dynamic buttons from ButtonCfg.xml
                if let Some(c) = &self.config {
                    if !c.buttons.is_empty() {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("命令参数:");
                            ui.add(egui::TextEdit::singleline(&mut self.cmd_para).desired_width(140.0));
                        });
                        ui.horizontal_wrapped(|ui| {
                            for btn in c.buttons.clone() {
                                if ui.add_enabled(!self.busy && has_srv, egui::Button::new(&btn.text).small()).clicked() {
                                    self.busy = true;
                                    self.logs.clear();
                                    let mut args = vec![
                                        "cmd-run".into(),
                                        "--server".into(),
                                        self.selected_server.clone(),
                                        "--name".into(),
                                        btn.command.clone(),
                                    ];
                                    if btn.needs_para && !self.cmd_para.trim().is_empty() {
                                        args.extend(["--para".into(), self.cmd_para.trim().to_string()]);
                                    }
                                    psp::spawn_stream_cmd(cfg.clone(), args, self.cancel.clone(), self.tx.clone());
                                }
                            }
                        });
                    }
                }
            });

            // Right: Exec & Live Logs
            card(&mut cols[1], dark, |ui| {
                section_title(ui, "远端执行与实时日志", "", dark);
                let has_srv = !self.selected_server.is_empty();
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.exec_script)
                            .hint_text("输入远端 Shell 命令...")
                            .desired_width(ui.available_width() - 70.0),
                    );
                    if ui
                        .add_enabled(!self.busy && has_srv && !self.exec_script.trim().is_empty(), egui::Button::new("执行"))
                        .clicked()
                    {
                        self.busy = true;
                        psp::spawn_stream_cmd(
                            cfg.clone(),
                            vec!["exec".into(), "--server".into(), self.selected_server.clone(), "--script".into(), self.exec_script.trim().to_string()],
                            self.cancel.clone(),
                            self.tx.clone(),
                        );
                    }
                });
                ui.add_space(4.0);
                log_box(ui, "psp_logs", &self.logs, 250.0, dark);
            });
        });
    }
}
