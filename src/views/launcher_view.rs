use crate::clients::launcher::{
    self, BranchItem, LauncherEvent, LauncherProgress, LauncherStatusResult, RevisionItem,
};
use crate::config::AppConfig;
use crate::platform_win::{parse_player_log_entries, reveal_in_explorer, PlayerLogEntry, PlayerLogLevel};
use crate::python_bridge::CancelHandle;
use crate::theme::{badge, card, log_box, palette, section_title};
use egui::{RichText, Ui};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

pub struct LauncherViewState {
    pub status: Option<LauncherStatusResult>,
    pub branches: Vec<BranchItem>,
    pub revisions: Vec<RevisionItem>,
    pub selected_branch: String,
    pub selected_revision: String,
    pub build_type_filter: String, // "all" | "release" | "dev"
    pub search: String,

    pub busy: bool,
    pub progress: Option<LauncherProgress>,
    pub logs: Vec<String>,
    pub toast: Option<(bool, String)>,

    // Live Player.log console
    pub player_log_path: String,
    pub player_log_entries: Vec<PlayerLogEntry>,
    pub console_auto_refresh: bool,
    pub console_show_info: bool,
    pub console_show_warn: bool,
    pub console_show_err: bool,
    pub console_search: String,
    pub last_console_poll: Instant,

    pub cancel: CancelHandle,
    tx: Sender<LauncherEvent>,
    rx: Receiver<LauncherEvent>,
}

impl Default for LauncherViewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            status: None,
            branches: Vec::new(),
            revisions: Vec::new(),
            selected_branch: "trunk".into(),
            selected_revision: String::new(),
            build_type_filter: "all".into(),
            search: String::new(),
            busy: false,
            progress: None,
            logs: Vec::new(),
            toast: None,
            player_log_path: String::new(),
            player_log_entries: Vec::new(),
            console_auto_refresh: true,
            console_show_info: false,
            console_show_warn: true,
            console_show_err: true,
            console_search: String::new(),
            last_console_poll: Instant::now() - Duration::from_secs(10),
            cancel: CancelHandle::new(),
            tx,
            rx,
        }
    }
}

impl LauncherViewState {
    pub fn refresh_all(&mut self, cfg: &AppConfig) {
        if self.selected_branch.is_empty() {
            self.selected_branch = cfg.launcher_branch.clone();
        }
        launcher::spawn_status(cfg.clone(), self.selected_branch.clone(), self.tx.clone());
        launcher::spawn_branches(cfg.clone(), self.tx.clone());
        launcher::spawn_revisions(cfg.clone(), self.selected_branch.clone(), self.tx.clone());
        launcher::spawn_player_log(cfg.clone(), 200, self.tx.clone());
    }

    pub fn poll(&mut self, cfg: &AppConfig) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                LauncherEvent::StatusDone(res) => match res {
                    Ok(st) => {
                        if self.selected_branch.is_empty() && !st.branch.is_empty() {
                            self.selected_branch = st.branch.clone();
                        }
                        self.status = Some(st);
                    }
                    Err(e) => self.toast = Some((false, e)),
                },
                LauncherEvent::BranchesDone(res) => {
                    if let Ok(list) = res {
                        self.branches = list;
                    }
                }
                LauncherEvent::RevisionsDone(res) => match res {
                    Ok(rv) => {
                        if self.selected_revision.is_empty() {
                            if let Some(latest) = rv.latest_revision {
                                self.selected_revision = latest;
                            } else if let Some(first) = rv.items.first() {
                                self.selected_revision = first.revision.clone();
                            }
                        }
                        self.revisions = rv.items;
                    }
                    Err(e) => self.toast = Some((false, e)),
                },
                LauncherEvent::PlayerLogDone(res) => {
                    if let Ok(pl) = res {
                        self.player_log_path = pl.path;
                        self.player_log_entries = parse_player_log_entries(&pl.content, 300);
                    }
                }
                LauncherEvent::SimpleDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(m) => {
                            self.toast = Some((true, m));
                            launcher::spawn_status(cfg.clone(), self.selected_branch.clone(), self.tx.clone());
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                LauncherEvent::StreamLog(l) => {
                    self.logs.push(l);
                    if self.logs.len() > 1500 {
                        self.logs.drain(0..300);
                    }
                }
                LauncherEvent::StreamProgress(p) => self.progress = Some(p),
                LauncherEvent::StreamDone(res) => {
                    self.busy = false;
                    self.progress = None;
                    match res {
                        Ok(m) => {
                            self.toast = Some((true, m));
                            launcher::spawn_status(cfg.clone(), self.selected_branch.clone(), self.tx.clone());
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
            }
        }

        // Auto-tail Player.log every 3s while game is running
        let running = self.status.as_ref().map(|s| s.running).unwrap_or(false);
        if self.console_auto_refresh && running && self.last_console_poll.elapsed() >= Duration::from_secs(3) {
            self.last_console_poll = Instant::now();
            launcher::spawn_player_log(cfg.clone(), 200, self.tx.clone());
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, cfg: &mut AppConfig) {
        self.poll(cfg);
        let dark = cfg.dark_mode;
        let pal = palette(dark);

        ui.horizontal(|ui| {
            ui.heading("打包版客户端 (Windows 原生)");
            if let Some(st) = &self.status {
                if st.local.exec_exists {
                    badge(ui, &format!("本地 {}", st.local.revision), pal.ok);
                } else {
                    badge(ui, "未安装", pal.muted);
                }
                if st.running {
                    badge(ui, "运行中", pal.accent);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.busy {
                    if ui.button("中止").clicked() {
                        self.cancel.cancel(false);
                    }
                } else {
                    if ui.button("刷新").clicked() {
                        self.refresh_all(cfg);
                    }
                    let can_launch = self.status.as_ref().map(|s| s.local.exec_exists).unwrap_or(false);
                    if ui.add_enabled(can_launch, egui::Button::new("启动跑测 (summer_pc.exe)")).clicked() {
                        self.busy = true;
                        launcher::spawn_launch(cfg.clone(), self.selected_branch.clone(), self.cancel.clone(), self.tx.clone());
                    }
                    if ui.button("拉取 / 更新所选版本").clicked() {
                        self.busy = true;
                        self.logs.clear();
                        launcher::spawn_sync(
                            cfg.clone(),
                            self.selected_branch.clone(),
                            self.selected_revision.clone(),
                            false,
                            self.cancel.clone(),
                            self.tx.clone(),
                        );
                    }
                }
            });
        });

        if let Some((ok, msg)) = &self.toast {
            ui.add_space(4.0);
            badge(ui, msg, if *ok { pal.ok } else { pal.err });
        }

        if let Some(p) = &self.progress {
            ui.add_space(6.0);
            card(ui, dark, |ui| {
                let frac = p.fraction.clamp(0.0, 1.0);
                ui.add(egui::ProgressBar::new(frac).text(format!(
                    "{:.1}% · {}/{} {} · {:.1} MB/s · 约剩 {}s",
                    frac * 100.0,
                    p.done_files,
                    p.total_files,
                    p.item_unit,
                    p.speed_mb_s,
                    p.eta_sec
                )));
                if !p.current_file.is_empty() {
                    ui.label(RichText::new(&p.current_file).monospace().size(11.0).color(pal.muted));
                }
            });
        }

        ui.add_space(6.0);

        ui.columns(2, |cols| {
            // Left: Branch & Revision picker
            card(&mut cols[0], dark, |ui| {
                section_title(ui, "版本列表", "HTTP Range 并发增量直写（省空间免冗余）", dark);
                ui.horizontal_wrapped(|ui| {
                    let prev_branch = self.selected_branch.clone();
                    egui::ComboBox::from_id_salt("launcher_branch")
                        .selected_text(&self.selected_branch)
                        .show_ui(ui, |ui| {
                            for b in &self.branches {
                                ui.selectable_value(&mut self.selected_branch, b.path.clone(), &b.name);
                            }
                        });
                    if self.selected_branch != prev_branch {
                        self.selected_revision.clear();
                        cfg.launcher_branch = self.selected_branch.clone();
                        let _ = cfg.save();
                        self.refresh_all(cfg);
                    }
                    ui.selectable_value(&mut self.build_type_filter, "all".into(), "全部");
                    ui.selectable_value(&mut self.build_type_filter, "release".into(), "Release");
                    ui.selectable_value(&mut self.build_type_filter, "dev".into(), "Dev");
                    ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("筛选版本/CL...").desired_width(110.0));
                });
                ui.add_space(4.0);
                let local_rev = self
                    .status
                    .as_ref()
                    .map(|s| s.local.revision.clone())
                    .unwrap_or_default();
                let q = self.search.trim().to_ascii_lowercase();
                egui::ScrollArea::vertical().id_salt("launcher_revs").max_height(190.0).show(ui, |ui| {
                    for item in &self.revisions {
                        let bt = item.build_type.as_deref().unwrap_or("");
                        if self.build_type_filter != "all" && !bt.eq_ignore_ascii_case(&self.build_type_filter) {
                            continue;
                        }
                        if !q.is_empty()
                            && !item.revision.to_ascii_lowercase().contains(&q)
                            && !item.message.to_ascii_lowercase().contains(&q)
                            && !item.changelist.as_deref().unwrap_or("").contains(&q)
                        {
                            continue;
                        }
                        let is_local = !local_rev.is_empty() && local_rev == item.revision;
                        let cl_part = item.changelist.as_deref().map(|c| format!(" CL{c}")).unwrap_or_default();
                        let label = format!(
                            "{} [{}]{} · {} {}",
                            item.revision,
                            bt,
                            cl_part,
                            item.date,
                            if is_local { "（当前本地）" } else { "" }
                        );
                        ui.selectable_value(&mut self.selected_revision, item.revision.clone(), label);
                    }
                });
            });

            // Right: Windows Native Launch Config & Maintenance
            card(&mut cols[1], dark, |ui| {
                section_title(ui, "Windows 原生运行配置", "直启 summer_pc.exe，无需转译层", dark);
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label("分辨率:");
                    egui::ComboBox::from_id_salt("win_res_combo")
                        .selected_text(&cfg.launcher_window_mode)
                        .show_ui(ui, |ui| {
                            for (k, lbl) in [
                                ("900p", "1600×900 窗口 (推荐)"),
                                ("720p", "1280×720 窗口"),
                                ("1080p", "1920×1080 窗口"),
                                ("fullscreen", "全屏"),
                                ("native", "默认"),
                            ] {
                                if ui.selectable_value(&mut cfg.launcher_window_mode, k.into(), lbl).changed() {
                                    changed = true;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("图形 API:");
                    egui::ComboBox::from_id_salt("win_gfx_combo")
                        .selected_text(&cfg.launcher_unity_gfx)
                        .show_ui(ui, |ui| {
                            for (k, lbl) in [("auto", "默认 (Auto)"), ("d3d11", "Direct3D 11"), ("d3d12", "Direct3D 12")] {
                                if ui.selectable_value(&mut cfg.launcher_unity_gfx, k.into(), lbl).changed() {
                                    changed = true;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("附加参数:");
                    if ui.add(egui::TextEdit::singleline(&mut cfg.launcher_extra_args).desired_width(200.0)).changed() {
                        changed = true;
                    }
                });
                if ui.checkbox(&mut cfg.launcher_auto_clean_others, "拉取新版后自动清理其他旧分支包体").changed() {
                    changed = true;
                }
                if changed {
                    let _ = cfg.save();
                }

                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!self.busy, egui::Button::new("校验修复 (--fix)")).clicked() {
                        self.busy = true;
                        launcher::spawn_sync(
                            cfg.clone(),
                            self.selected_branch.clone(),
                            self.selected_revision.clone(),
                            true,
                            self.cancel.clone(),
                            self.tx.clone(),
                        );
                    }
                    if ui.button("强杀游戏").clicked() {
                        self.busy = true;
                        launcher::spawn_kill(cfg.clone(), self.tx.clone());
                    }
                    if ui.button("删除本地包体").clicked() {
                        self.busy = true;
                        launcher::spawn_purge(cfg.clone(), self.selected_branch.clone(), self.tx.clone());
                    }
                    if let Some(st) = &self.status {
                        if !st.local.repo_dir.is_empty() && ui.button("打开包体目录").clicked() {
                            let _ = reveal_in_explorer(&st.local.repo_dir);
                        }
                    }
                });

                ui.add_space(4.0);
                log_box(ui, "launcher_sync_logs", &self.logs, 85.0, dark);
            });
        });

        ui.add_space(6.0);

        // Live Player.log Console Panel
        card(ui, dark, |ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "客户端实时控制台 (Player.log)", &self.player_log_path, dark);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("立即读取").clicked() {
                        launcher::spawn_player_log(cfg.clone(), 200, self.tx.clone());
                    }
                    ui.checkbox(&mut self.console_auto_refresh, "运行期自动刷新");
                    ui.checkbox(&mut self.console_show_info, "Info");
                    ui.checkbox(&mut self.console_show_warn, "Warn");
                    ui.checkbox(&mut self.console_show_err, "Error");
                    ui.add(egui::TextEdit::singleline(&mut self.console_search).hint_text("过滤日志...").desired_width(120.0));
                });
            });
            let q = self.console_search.trim().to_ascii_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("player_log_console")
                .max_height(145.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut shown = 0;
                    for e in &self.player_log_entries {
                        let visible = match e.level {
                            PlayerLogLevel::Info => self.console_show_info,
                            PlayerLogLevel::Warn => self.console_show_warn,
                            PlayerLogLevel::Error => self.console_show_err,
                        };
                        if !visible {
                            continue;
                        }
                        if !q.is_empty() && !e.message.to_ascii_lowercase().contains(&q) && !e.detail.to_ascii_lowercase().contains(&q) {
                            continue;
                        }
                        shown += 1;
                        let col = match e.level {
                            PlayerLogLevel::Error => pal.err,
                            PlayerLogLevel::Warn => pal.warn,
                            PlayerLogLevel::Info => ui.visuals().text_color(),
                        };
                        if e.detail.is_empty() {
                            ui.label(RichText::new(&e.message).monospace().size(11.5).color(col));
                        } else {
                            egui::CollapsingHeader::new(RichText::new(&e.message).monospace().size(11.5).color(col))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&e.detail).monospace().size(11.0).color(pal.muted));
                                });
                        }
                    }
                    if shown == 0 {
                        ui.label(RichText::new("（暂无匹配的 Player.log 记录）").size(11.5).color(pal.muted));
                    }
                });
        });
    }
}
