use crate::clients::tapd::{
    self, filter_and_sort_items, format_p4_commit_text, is_doing_status, is_done_status, status_label, urgency_tier,
    web_url, TapdCache, TapdConfig, TapdFilterMode, TapdItem,
};
use crate::platform_win::open_external;
use crate::theme::{badge, card, palette, section_title};
use chrono::Local;
use egui::{Color32, RichText, Ui};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub enum TapdEvent {
    AuthDone(Result<TapdConfig, String>),
    SyncDone(Result<(TapdConfig, TapdCache), String>),
    StatusUpdated(Result<(String, String), String>),
}

pub struct TapdViewState {
    pub cfg: TapdConfig,
    pub cache: TapdCache,
    pub filter: TapdFilterMode,
    pub search: String,
    pub busy: bool,
    pub show_floating_widget: bool,
    pub toast: Option<(bool, String)>,
    pub last_auto_refresh: Instant,
    tx: Sender<TapdEvent>,
    rx: Receiver<TapdEvent>,
}

impl Default for TapdViewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cfg: tapd::load_config(),
            cache: tapd::load_cache(),
            filter: TapdFilterMode::Active,
            search: String::new(),
            busy: false,
            show_floating_widget: false,
            toast: None,
            last_auto_refresh: Instant::now(),
            tx,
            rx,
        }
    }
}

impl TapdViewState {
    pub fn active_count(&self) -> usize {
        self.cache
            .items
            .iter()
            .filter(|it| {
                (!self.cfg.only_leaf || it.item_type != "story" || it.leaf)
                    && !is_done_status(&it.status)
                    && !tapd::is_hold_status(&it.status)
            })
            .count()
    }

    pub fn is_authorized(&self) -> bool {
        self.cfg
            .mcp
            .as_ref()
            .map(|m| !m.access_token.is_empty())
            .unwrap_or(false)
    }

    pub fn trigger_sync(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.last_auto_refresh = Instant::now();
        let mut cfg_c = self.cfg.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = tapd::fetch_all_workitems(&mut cfg_c).map(|cache| (cfg_c, cache));
            let _ = tx.send(TapdEvent::SyncDone(res));
        });
    }

    pub fn trigger_auth(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.toast = Some((true, "已在浏览器打开 TAPD 授权页，请完成登录...".to_string()));
        let mut cfg_c = self.cfg.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = tapd::authorize_oauth_flow(&mut cfg_c).map(|_| cfg_c);
            let _ = tx.send(TapdEvent::AuthDone(res));
        });
    }

    pub fn trigger_transition(&mut self, item: TapdItem) {
        if self.busy {
            return;
        }
        self.busy = true;
        let mut cfg_c = self.cfg.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let id = item.id.clone();
            let res = tapd::transition_item_status(&mut cfg_c, &item).map(|new_st| (id, new_st));
            let _ = tx.send(TapdEvent::StatusUpdated(res));
        });
    }

    pub fn poll(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                TapdEvent::AuthDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(new_cfg) => {
                            self.cfg = new_cfg;
                            self.toast = Some((true, "TAPD 授权成功，正在拉取单据...".into()));
                            self.trigger_sync();
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                TapdEvent::SyncDone(res) => {
                    self.busy = false;
                    match res {
                        Ok((new_cfg, cache)) => {
                            self.cfg = new_cfg;
                            self.toast = Some((true, format!("同步完成：共 {} 条", cache.items.len())));
                            self.cache = cache;
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                TapdEvent::StatusUpdated(res) => {
                    self.busy = false;
                    match res {
                        Ok((id, new_st)) => {
                            if let Some(it) = self.cache.items.iter_mut().find(|x| x.id == id) {
                                it.status = new_st;
                            }
                            tapd::save_cache(&self.cache);
                            self.toast = Some((true, "状态已更新".into()));
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
            }
        }

        // Periodic auto refresh
        let mins = self.cfg.auto_refresh_minutes;
        if mins > 0
            && self.is_authorized()
            && !self.busy
            && self.last_auto_refresh.elapsed() >= Duration::from_secs((mins as u64) * 60)
        {
            self.trigger_sync();
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, dark: bool) {
        self.poll();
        let pal = palette(dark);

        ui.horizontal(|ui| {
            ui.heading("TAPD 看板");
            if !self.cache.updated.is_empty() {
                ui.label(RichText::new(format!("更新于 {}", self.cache.updated)).size(11.5).color(pal.muted));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let float_label = if self.show_floating_widget { "关闭置顶浮窗" } else { "打开置顶浮窗" };
                if ui.button(float_label).clicked() {
                    self.show_floating_widget = !self.show_floating_widget;
                }
                if ui.add_enabled(!self.busy && self.is_authorized(), egui::Button::new("同步单据")).clicked() {
                    self.trigger_sync();
                }
                let auth_txt = if self.is_authorized() { "重新授权" } else { "授权登录 TAPD" };
                if ui.add_enabled(!self.busy, egui::Button::new(auth_txt)).clicked() {
                    self.trigger_auth();
                }
            });
        });

        if let Some((ok, msg)) = &self.toast {
            ui.add_space(4.0);
            badge(ui, msg, if *ok { pal.ok } else { pal.err });
        }

        ui.add_space(6.0);
        card(ui, dark, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("项目 ID:");
                let mut changed = ui
                    .add(egui::TextEdit::singleline(&mut self.cfg.workspace_id).desired_width(100.0).hint_text("留空自动识别"))
                    .changed();
                ui.label("处理人:");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut self.cfg.owner).desired_width(120.0).hint_text("留空自动识别"))
                    .changed();
                changed |= ui.checkbox(&mut self.cfg.only_leaf, "仅叶子需求").changed();
                if changed {
                    tapd::save_config(&self.cfg);
                }
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("搜索标题 / ID...").desired_width(160.0));
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.filter, TapdFilterMode::Active, "进行中");
                ui.selectable_value(&mut self.filter, TapdFilterMode::Story, "需求");
                ui.selectable_value(&mut self.filter, TapdFilterMode::Task, "任务");
                ui.selectable_value(&mut self.filter, TapdFilterMode::Bug, "缺陷");
                ui.selectable_value(&mut self.filter, TapdFilterMode::Overdue, "已逾期");
                ui.selectable_value(&mut self.filter, TapdFilterMode::All, "全部");
            });
        });

        ui.add_space(8.0);
        let items = filter_and_sort_items(&self.cache.items, self.filter, self.cfg.only_leaf, &self.search);
        let today = Local::now().date_naive();

        card(ui, dark, |ui| {
            section_title(ui, "工作项列表", &format!("显示 {} 项", items.len()), dark);
            egui::ScrollArea::vertical()
                .id_salt("tapd_items_scroll")
                .max_height((ui.available_height() - 20.0).max(200.0))
                .show(ui, |ui| {
                    let mut to_transition: Option<TapdItem> = None;
                    for item in &items {
                        self.render_item_row(ui, item, today, dark, &mut to_transition);
                        ui.separator();
                    }
                    if items.is_empty() {
                        ui.label(RichText::new("暂无匹配的工作项").color(pal.muted));
                    }
                    if let Some(it) = to_transition {
                        self.trigger_transition(it);
                    }
                });
        });
    }

    fn render_item_row(
        &mut self,
        ui: &mut Ui,
        item: &TapdItem,
        today: chrono::NaiveDate,
        dark: bool,
        to_transition: &mut Option<TapdItem>,
    ) {
        let pal = palette(dark);
        let tier = urgency_tier(item, today);
        let type_col = match item.item_type.as_str() {
            "bug" => pal.err,
            "task" => pal.accent,
            _ => Color32::from_rgb(138, 92, 246),
        };
        let type_tag = match item.item_type.as_str() {
            "bug" => "BUG",
            "task" => "TASK",
            _ => "STORY",
        };

        ui.horizontal(|ui| {
            badge(ui, type_tag, type_col);
            let title_resp = ui.add(egui::Label::new(RichText::new(&item.name).strong()).sense(egui::Sense::click()));
            if title_resp.clicked() {
                let _ = open_external(&web_url(&self.cfg.workspace_id, item));
            }
            if title_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("#{}", tapd::short_id(&item.id, &self.cfg.workspace_id))).monospace().size(11.0).color(pal.muted));
            badge(ui, status_label(&item.item_type, &item.status), if is_doing_status(&item.status) { pal.ok } else { pal.muted });
            if !item.due.is_empty() {
                let due_col = match tier {
                    0 => pal.err,
                    1 => pal.warn,
                    3 => Color32::from_rgb(160, 96, 240),
                    _ => pal.muted,
                };
                ui.label(RichText::new(format!("截止 {}", item.due)).size(11.5).color(due_col));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !is_done_status(&item.status) {
                    let act = if is_doing_status(&item.status) { "完成" } else { "开始" };
                    if ui.small_button(act).clicked() {
                        *to_transition = Some(item.clone());
                    }
                }
                if ui.small_button("复制 P4").clicked() {
                    let txt = format_p4_commit_text(item, &self.cfg.workspace_id);
                    ui.ctx().copy_text(txt);
                    self.toast = Some((true, "已复制 P4 提交描述".into()));
                }
            });
        });
    }

    /// Render the independent always-on-top floating TAPD desktop widget viewport.
    pub fn show_floating_viewport(&mut self, ctx: &egui::Context, dark: bool) {
        if !self.show_floating_widget {
            return;
        }
        let vp_id = egui::ViewportId::from_hash_of("tapd_floating_widget");
        let h = if self.cfg.collapsed { 52.0 } else { 420.0 };
        let mut builder = egui::ViewportBuilder::default()
            .with_title("TAPD 置顶浮窗")
            .with_inner_size([400.0, h])
            .with_min_inner_size([360.0, 48.0]);
        if self.cfg.always_on_top {
            builder = builder.with_always_on_top();
        }

        ctx.show_viewport_immediate(vp_id, builder, |ctx, _class| {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.show_floating_widget = false;
                return;
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("TAPD 待办 ({})", self.active_count())).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(if self.cfg.collapsed { "展开" } else { "收起" }).clicked() {
                            self.cfg.collapsed = !self.cfg.collapsed;
                            tapd::save_config(&self.cfg);
                        }
                        if ui.small_button(if self.cfg.always_on_top { "已置顶" } else { "置顶" }).clicked() {
                            self.cfg.always_on_top = !self.cfg.always_on_top;
                            tapd::save_config(&self.cfg);
                        }
                        if ui.add_enabled(!self.busy, egui::Button::new("刷新").small()).clicked() {
                            self.trigger_sync();
                        }
                    });
                });

                if !self.cfg.collapsed {
                    ui.separator();
                    let items = filter_and_sort_items(&self.cache.items, TapdFilterMode::Active, self.cfg.only_leaf, "");
                    let today = Local::now().date_naive();
                    let mut to_transition: Option<TapdItem> = None;
                    egui::ScrollArea::vertical().id_salt("tapd_float_scroll").show(ui, |ui| {
                        for item in &items {
                            self.render_item_row(ui, item, today, dark, &mut to_transition);
                            ui.separator();
                        }
                    });
                    if let Some(it) = to_transition {
                        self.trigger_transition(it);
                    }
                }
            });
        });
    }
}
