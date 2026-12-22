use crate::clients::submit::{
    self, CheckJob, ClDetailResult, ClSummary, ReconcilePreviewResult, SubmitEvent, SubmitInfoResult, SyncConflict,
};
use crate::clients::tapd::{self, TapdItem};
use crate::config::AppConfig;
use crate::python_bridge::CancelHandle;
use crate::theme::{badge, card, log_box, palette, section_title};
use egui::{RichText, Ui};
use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubmitSubTab {
    ClDetail,
    Reconcile,
    Sync,
}

pub struct SubmitViewState {
    pub info: Option<SubmitInfoResult>,
    pub cls: Vec<ClSummary>,
    pub selected_cl: String,
    pub detail: Option<ClDetailResult>,
    pub desc_edit: String,
    pub new_cl_desc: String,
    pub selected_opened: BTreeSet<String>,
    pub move_target_cl: String,

    sub_tab: SubmitSubTab,
    pub selected_preset: String,
    pub reconcile_preview: Option<ReconcilePreviewResult>,
    pub selected_reconcile: BTreeSet<usize>,
    pub sync_conflicts: Vec<SyncConflict>,

    pub busy: bool,
    pub streaming: bool,
    pub can_cancel: bool,
    pub phase: String,
    pub queue_info: Option<(i32, i32)>,
    pub checks: Vec<CheckJob>,
    pub logs: Vec<String>,
    pub toast: Option<(bool, String)>,
    pub show_tapd_picker: bool,

    pub cancel: CancelHandle,
    tx: Sender<SubmitEvent>,
    rx: Receiver<SubmitEvent>,
}

impl Default for SubmitViewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            info: None,
            cls: Vec::new(),
            selected_cl: String::new(),
            detail: None,
            desc_edit: String::new(),
            new_cl_desc: String::new(),
            selected_opened: BTreeSet::new(),
            move_target_cl: String::new(),
            sub_tab: SubmitSubTab::ClDetail,
            selected_preset: String::new(),
            reconcile_preview: None,
            selected_reconcile: BTreeSet::new(),
            sync_conflicts: Vec::new(),
            busy: false,
            streaming: false,
            can_cancel: false,
            phase: String::new(),
            queue_info: None,
            checks: Vec::new(),
            logs: Vec::new(),
            toast: None,
            show_tapd_picker: false,
            cancel: CancelHandle::new(),
            tx,
            rx,
        }
    }
}

impl SubmitViewState {
    pub fn refresh_all(&mut self, cfg: &AppConfig) {
        self.busy = true;
        submit::spawn_info(cfg.clone(), self.tx.clone());
        submit::spawn_list_cls(cfg.clone(), self.tx.clone());
    }

    pub fn select_cl(&mut self, cfg: &AppConfig, cl: String) {
        self.selected_cl = cl.clone();
        self.selected_opened.clear();
        self.busy = true;
        submit::spawn_cl_detail(cfg.clone(), cl, self.tx.clone());
    }

    pub fn poll(&mut self, cfg: &AppConfig) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                SubmitEvent::InfoDone(res) => match res {
                    Ok(info) => {
                        if self.selected_preset.is_empty() {
                            if let Some(first) = info.reconcile_presets.first() {
                                self.selected_preset = first.name.clone();
                            }
                        }
                        self.info = Some(info);
                    }
                    Err(e) => self.toast = Some((false, e)),
                },
                SubmitEvent::ClsDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(list) => {
                            self.cls = list;
                            if self.selected_cl.is_empty() {
                                if let Some(first) = self.cls.first() {
                                    let cl = first.cl.clone();
                                    self.select_cl(cfg, cl);
                                }
                            } else {
                                let cl = self.selected_cl.clone();
                                submit::spawn_cl_detail(cfg.clone(), cl, self.tx.clone());
                            }
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                SubmitEvent::DetailDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(d) => {
                            self.desc_edit = d.description.clone();
                            self.detail = Some(d);
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                SubmitEvent::ActionDone(label, res) => {
                    self.busy = false;
                    match res {
                        Ok(r) => {
                            let msg = r.message.or(r.error).unwrap_or_else(|| format!("{label} 完成"));
                            self.toast = Some((r.success, msg));
                            self.refresh_all(cfg);
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                SubmitEvent::ReconcilePreviewDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(prev) => {
                            self.selected_reconcile.clear();
                            for (i, it) in prev.items.iter().enumerate() {
                                if !it.is_binary_artifact {
                                    self.selected_reconcile.insert(i);
                                }
                            }
                            self.reconcile_preview = Some(prev);
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                SubmitEvent::StreamLog(l) => {
                    self.logs.push(l);
                    if self.logs.len() > 2000 {
                        self.logs.drain(0..500);
                    }
                }
                SubmitEvent::StreamPhase(ph, can_c) => {
                    self.phase = ph;
                    self.can_cancel = can_c;
                }
                SubmitEvent::StreamQueue(tot, pos) => self.queue_info = Some((tot, pos)),
                SubmitEvent::StreamChecks(c, s) => {
                    self.checks = c;
                    self.checks.extend(s);
                }
                SubmitEvent::StreamSyncConflicts(list, _cnt) => self.sync_conflicts = list,
                SubmitEvent::StreamDone(res) => {
                    self.streaming = false;
                    self.busy = false;
                    self.can_cancel = false;
                    match res {
                        Ok(r) => {
                            let msg = r.message.or(r.error).unwrap_or_else(|| "流式任务完成".into());
                            self.toast = Some((r.success, msg));
                            self.refresh_all(cfg);
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, cfg: &AppConfig, tapd_items: &[TapdItem], tapd_ws: &str) {
        self.poll(cfg);
        let dark = cfg.dark_mode;
        let pal = palette(dark);

        ui.horizontal(|ui| {
            ui.heading("提交工具 (SubmitTool)");
            if let Some(info) = &self.info {
                badge(
                    ui,
                    if info.p4_connected { &info.p4client } else { "P4 未连接" },
                    if info.p4_connected { pal.ok } else { pal.err },
                );
                badge(
                    ui,
                    if info.check_server_ok { "CheckServer 在线" } else { "CheckServer 离线" },
                    if info.check_server_ok { pal.ok } else { pal.warn },
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.streaming {
                    if ui.button("取消任务").clicked() {
                        self.cancel.cancel(self.can_cancel);
                    }
                } else if ui.add_enabled(!self.busy, egui::Button::new("刷新 CL")).clicked() {
                    self.refresh_all(cfg);
                }
            });
        });

        if let Some((ok, msg)) = &self.toast {
            ui.add_space(4.0);
            badge(ui, msg, if *ok { pal.ok } else { pal.err });
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.sub_tab, SubmitSubTab::ClDetail, "CL 管理与提测/提交");
            ui.selectable_value(&mut self.sub_tab, SubmitSubTab::Reconcile, "扫描未检出 (Reconcile)");
            ui.selectable_value(&mut self.sub_tab, SubmitSubTab::Sync, "拉新与冲突处理 (Sync)");
        });
        ui.add_space(6.0);

        match self.sub_tab {
            SubmitSubTab::ClDetail => self.ui_cl_detail(ui, cfg, tapd_items, tapd_ws, dark),
            SubmitSubTab::Reconcile => self.ui_reconcile(ui, cfg, dark),
            SubmitSubTab::Sync => self.ui_sync(ui, cfg, dark),
        }

        if self.streaming || !self.logs.is_empty() {
            ui.add_space(8.0);
            card(ui, dark, |ui| {
                ui.horizontal(|ui| {
                    section_title(ui, "执行日志", &self.phase, dark);
                    if let Some((tot, pos)) = self.queue_info {
                        if tot > 0 {
                            badge(ui, &format!("队列 {pos}/{tot}"), pal.accent);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("清空").clicked() {
                            self.logs.clear();
                        }
                    });
                });
                if !self.checks.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for chk in &self.checks {
                            let col = match chk.status.as_str() {
                                "SUCCESS" | "PASSED" => pal.ok,
                                "FAILURE" | "FAILED" | "ERROR" => pal.err,
                                _ => pal.accent,
                            };
                            badge(ui, &format!("{}: {}", chk.check_name, chk.status), col);
                        }
                    });
                }
                log_box(ui, "submit_logs", &self.logs, 140.0, dark);
            });
        }
    }

    fn ui_cl_detail(
        &mut self,
        ui: &mut Ui,
        cfg: &AppConfig,
        tapd_items: &[TapdItem],
        tapd_ws: &str,
        dark: bool,
    ) {
        let pal = palette(dark);
        let h = (ui.available_height() - 180.0).max(240.0);
        ui.columns(2, |cols| {
            // Left: Pending CL list + create
            card(&mut cols[0], dark, |ui| {
                section_title(ui, "Pending CL 列表", &format!("共 {} 个", self.cls.len()), dark);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_cl_desc)
                            .hint_text("新 CL 描述...")
                            .desired_width(ui.available_width() - 74.0),
                    );
                    if ui.button("新建 CL").clicked() && !self.new_cl_desc.trim().is_empty() {
                        let d = self.new_cl_desc.trim().to_string();
                        self.new_cl_desc.clear();
                        self.busy = true;
                        submit::spawn_simple_action(cfg.clone(), "新建 CL", vec!["create-cl".into(), "--desc".into(), d], self.tx.clone());
                    }
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("submit_cl_list")
                    .max_height((h - 56.0).max(160.0))
                    .show(ui, |ui| {
                        let cls_clone = self.cls.clone();
                        for c in cls_clone {
                            let selected = self.selected_cl == c.cl;
                            let title = format!(
                                "CL {}  ({} 文件{}{})",
                                c.cl,
                                c.opened_count,
                                if c.stale_count > 0 { format!(", {} 过期", c.stale_count) } else { String::new() },
                                if c.unresolved_count > 0 { format!(", {} 未解决", c.unresolved_count) } else { String::new() }
                            );
                            let resp = ui.selectable_label(selected, RichText::new(title).strong());
                            ui.label(
                                RichText::new(c.description.lines().next().unwrap_or("（无描述）"))
                                    .size(11.5)
                                    .color(pal.muted),
                            );
                            ui.separator();
                            if resp.clicked() {
                                self.select_cl(cfg, c.cl);
                            }
                        }
                    });
            });

            // Right: Selected CL Detail & Actions
            card(&mut cols[1], dark, |ui| {
                if let Some(d) = self.detail.clone() {
                    ui.horizontal(|ui| {
                        section_title(ui, &format!("CL {}", d.cl), &format!("{} 个检出 · {} 个搁置", d.opened.len(), d.shelved.len()), dark);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("从 TAPD 填入描述").clicked() {
                                self.show_tapd_picker = !self.show_tapd_picker;
                            }
                        });
                    });

                    if self.show_tapd_picker {
                        egui::Frame::none()
                            .fill(pal.log_bg)
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.label(RichText::new("点击 TAPD 单据填入 CL 描述:").size(11.5).strong());
                                egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                                    for it in tapd_items.iter().take(25) {
                                        let txt = tapd::format_p4_commit_text(it, tapd_ws);
                                        if ui.selectable_label(false, &txt).clicked() {
                                            self.desc_edit = txt;
                                            self.show_tapd_picker = false;
                                        }
                                    }
                                    if tapd_items.is_empty() {
                                        ui.label(RichText::new("TAPD 列表为空，请先在「TAPD 看板」刷新").size(11.0).color(pal.muted));
                                    }
                                });
                            });
                    }

                    ui.add(
                        egui::TextEdit::multiline(&mut self.desc_edit)
                            .desired_rows(2)
                            .desired_width(ui.available_width()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!self.busy && d.cl != "default", egui::Button::new("保存描述")).clicked() {
                            self.busy = true;
                            submit::spawn_simple_action(
                                cfg.clone(),
                                "更新描述",
                                vec!["update-desc".into(), "--cl".into(), d.cl.clone(), "--desc".into(), self.desc_edit.clone()],
                                self.tx.clone(),
                            );
                        }
                        if ui.add_enabled(!self.streaming && !d.opened.is_empty(), egui::Button::new("提测检查 (Test)")).clicked() {
                            self.streaming = true;
                            self.logs.clear();
                            self.checks.clear();
                            submit::spawn_stream_op(
                                cfg.clone(),
                                vec!["submit".into(), "--cl".into(), d.cl.clone(), "--mode".into(), "test".into(), "--desc".into(), self.desc_edit.clone()],
                                self.cancel.clone(),
                                self.tx.clone(),
                            );
                        }
                        if ui.add_enabled(!self.streaming && !d.opened.is_empty(), egui::Button::new("正式提交 (Submit)")).clicked() {
                            self.streaming = true;
                            self.logs.clear();
                            self.checks.clear();
                            submit::spawn_stream_op(
                                cfg.clone(),
                                vec!["submit".into(), "--cl".into(), d.cl.clone(), "--mode".into(), "submit".into(), "--desc".into(), self.desc_edit.clone()],
                                self.cancel.clone(),
                                self.tx.clone(),
                            );
                        }
                        if ui.add_enabled(!self.busy && d.cl != "default", egui::Button::new("Shelve")).clicked() {
                            self.busy = true;
                            submit::spawn_simple_action(cfg.clone(), "Shelve", vec!["shelve".into(), "--cl".into(), d.cl.clone()], self.tx.clone());
                        }
                        if ui.add_enabled(!self.busy, egui::Button::new("还原未修改")).clicked() {
                            self.busy = true;
                            submit::spawn_simple_action(
                                cfg.clone(),
                                "还原未修改",
                                vec!["revert-files".into(), "--cl".into(), d.cl.clone(), "--unchanged-only".into()],
                                self.tx.clone(),
                            );
                        }
                        if d.cl != "default" && d.opened.is_empty() && ui.button("删除空 CL").clicked() {
                            self.busy = true;
                            submit::spawn_simple_action(
                                cfg.clone(),
                                "删除 CL",
                                vec!["delete-cl".into(), "--cl".into(), d.cl.clone(), "--delete-shelf".into()],
                                self.tx.clone(),
                            );
                        }
                    });

                    // Move selected opened files
                    if !self.selected_opened.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(format!("已选 {} 文件 → 目标 CL:", self.selected_opened.len()));
                            ui.add(egui::TextEdit::singleline(&mut self.move_target_cl).desired_width(72.0));
                            if ui.small_button("移动").clicked() && !self.move_target_cl.trim().is_empty() {
                                let files: Vec<String> = self.selected_opened.iter().cloned().collect();
                                self.busy = true;
                                submit::spawn_files_action(
                                    cfg.clone(),
                                    "移动文件",
                                    vec!["move-files".into(), "--target-cl".into(), self.move_target_cl.trim().to_string()],
                                    files,
                                    self.tx.clone(),
                                );
                            }
                            if ui.small_button("Revert 选中").clicked() {
                                let files: Vec<String> = self.selected_opened.iter().cloned().collect();
                                self.busy = true;
                                submit::spawn_files_action(
                                    cfg.clone(),
                                    "Revert 选中",
                                    vec!["revert-files".into(), "--cl".into(), d.cl.clone()],
                                    files,
                                    self.tx.clone(),
                                );
                            }
                        });
                    }

                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("submit_opened_files")
                        .max_height((h - 170.0).max(110.0))
                        .show(ui, |ui| {
                            for f in &d.opened {
                                let mut chk = self.selected_opened.contains(&f.depot_file);
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut chk, "").changed() {
                                        if chk {
                                            self.selected_opened.insert(f.depot_file.clone());
                                        } else {
                                            self.selected_opened.remove(&f.depot_file);
                                        }
                                    }
                                    badge(ui, &f.action, pal.accent);
                                    if f.stale {
                                        badge(ui, &format!("过期 {}/{}", f.have_rev, f.head_rev), pal.warn);
                                    }
                                    if f.unresolved {
                                        badge(ui, "冲突", pal.err);
                                    }
                                    ui.label(RichText::new(&f.stream_path).monospace().size(11.5));
                                });
                            }
                        });
                } else {
                    ui.label(RichText::new("请在左侧选择一个 Pending CL").color(pal.muted));
                }
            });
        });
    }

    fn ui_reconcile(&mut self, ui: &mut Ui, cfg: &AppConfig, dark: bool) {
        let pal = palette(dark);
        card(ui, dark, |ui| {
            section_title(ui, "扫描未检出变更 (Reconcile)", "自动过滤 data.bytes 等二进制构建产物", dark);
            ui.horizontal_wrapped(|ui| {
                if let Some(info) = &self.info {
                    egui::ComboBox::from_label("目录预设")
                        .selected_text(&self.selected_preset)
                        .show_ui(ui, |ui| {
                            for p in &info.reconcile_presets {
                                ui.selectable_value(&mut self.selected_preset, p.name.clone(), &p.name);
                            }
                        });
                }
                if ui.add_enabled(!self.busy && !self.selected_preset.is_empty(), egui::Button::new("扫描变更")).clicked() {
                    self.busy = true;
                    submit::spawn_reconcile_preview(cfg.clone(), self.selected_preset.clone(), self.tx.clone());
                }
                if let Some(prev) = &self.reconcile_preview {
                    if ui
                        .add_enabled(!self.busy && !self.selected_reconcile.is_empty(), egui::Button::new(format!("检入新 CL ({})", self.selected_reconcile.len())))
                        .clicked()
                    {
                        let chosen: Vec<_> = prev
                            .items
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| self.selected_reconcile.contains(i))
                            .map(|(_, it)| it.clone())
                            .collect();
                        self.busy = true;
                        submit::spawn_files_action(
                            cfg.clone(),
                            "Reconcile 检入",
                            vec![
                                "reconcile-apply".into(),
                                "--target-cl".into(),
                                "new".into(),
                                "--new-desc".into(),
                                format!("[Pending CL] {}", self.selected_preset),
                            ],
                            chosen,
                            self.tx.clone(),
                        );
                    }
                }
            });
            ui.separator();
            if let Some(prev) = &self.reconcile_preview {
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for (i, it) in prev.items.iter().enumerate() {
                        let mut chk = self.selected_reconcile.contains(&i);
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut chk, "").changed() {
                                if chk {
                                    self.selected_reconcile.insert(i);
                                } else {
                                    self.selected_reconcile.remove(&i);
                                }
                            }
                            badge(ui, &it.action, pal.accent);
                            if it.is_binary_artifact {
                                badge(ui, "构建产物", pal.warn);
                            }
                            ui.label(RichText::new(&it.stream_path).monospace().size(11.5));
                        });
                    }
                    if prev.items.is_empty() {
                        ui.label(RichText::new("当前目录非常干净，没有未检出变更。").color(pal.ok));
                    }
                });
            }
        });
    }

    fn ui_sync(&mut self, ui: &mut Ui, cfg: &AppConfig, dark: bool) {
        let pal = palette(dark);
        card(ui, dark, |ui| {
            section_title(ui, "同步拉新 (Sync)", "按预设范围流式拉新并自动识别冲突文件", dark);
            ui.horizontal(|ui| {
                if let Some(info) = &self.info {
                    egui::ComboBox::from_label("同步范围")
                        .selected_text(&self.selected_preset)
                        .show_ui(ui, |ui| {
                            for p in &info.reconcile_presets {
                                ui.selectable_value(&mut self.selected_preset, p.name.clone(), &p.name);
                            }
                        });
                }
                if ui.add_enabled(!self.streaming && !self.selected_preset.is_empty(), egui::Button::new("开始拉新")).clicked() {
                    self.streaming = true;
                    self.logs.clear();
                    self.sync_conflicts.clear();
                    submit::spawn_stream_op(
                        cfg.clone(),
                        vec!["sync-paths".into(), "--preset".into(), self.selected_preset.clone()],
                        self.cancel.clone(),
                        self.tx.clone(),
                    );
                }
            });
            if !self.sync_conflicts.is_empty() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    badge(ui, &format!("发现 {} 个同步冲突", self.sync_conflicts.len()), pal.warn);
                    if ui.button("全部备份并 Force Get").clicked() {
                        let files = self.sync_conflicts.clone();
                        self.busy = true;
                        submit::spawn_files_action(
                            cfg.clone(),
                            "Force Get",
                            vec!["sync-force-files".into()],
                            files,
                            self.tx.clone(),
                        );
                    }
                });
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    for c in &self.sync_conflicts {
                        ui.label(RichText::new(format!("{} — {}", c.stream_path, c.reason)).size(11.5).color(pal.warn));
                    }
                });
            }
        });
    }
}
