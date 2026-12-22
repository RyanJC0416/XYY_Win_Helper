use crate::clients::exporter::{
    self, parse_preformatted_diag, BinToolsDiagnostic, BinToolsWatchHandle, ExporterEvent, ExporterRunResult,
    ExporterScanResult, WatchState,
};
use crate::config::AppConfig;
use crate::python_bridge::CancelHandle;
use crate::theme::{badge, card, log_box, palette, section_title};
use egui::{RichText, Ui};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{self, Receiver, Sender};

pub struct ExporterViewState {
    pub scan: Option<ExporterScanResult>,
    pub busy: bool,
    pub search: String,
    pub selected: BTreeMap<String, BTreeSet<String>>, // workbook path -> sheet names
    pub checkout_cl: String,
    pub cl_desc: String,
    pub skip_bintools: bool,
    pub ignore_stale: bool,
    pub logs: Vec<String>,
    pub diagnostics: Vec<BinToolsDiagnostic>,
    pub last_run: Option<ExporterRunResult>,
    pub toast: Option<(bool, String)>,

    // BinTools --watch
    pub watch_state: WatchState,
    pub watch_handle: BinToolsWatchHandle,
    pub cancel: CancelHandle,
    tx: Sender<ExporterEvent>,
    rx: Receiver<ExporterEvent>,
}

impl Default for ExporterViewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            scan: None,
            busy: false,
            search: String::new(),
            selected: BTreeMap::new(),
            checkout_cl: "auto".to_string(),
            cl_desc: "[config] 导表更新".to_string(),
            skip_bintools: false,
            ignore_stale: false,
            logs: Vec::new(),
            diagnostics: Vec::new(),
            last_run: None,
            toast: None,
            watch_state: WatchState::Stopped,
            watch_handle: BinToolsWatchHandle::default(),
            cancel: CancelHandle::new(),
            tx,
            rx,
        }
    }
}

impl ExporterViewState {
    pub fn refresh_scan(&mut self, cfg: &AppConfig) {
        self.busy = true;
        exporter::spawn_scan(cfg.clone(), self.tx.clone());
    }

    pub fn poll(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                ExporterEvent::ScanDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(s) => self.scan = Some(s),
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                ExporterEvent::Log(line) => {
                    self.logs.push(line);
                    if self.logs.len() > 2000 {
                        self.logs.drain(0..500);
                    }
                }
                ExporterEvent::PipelineDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(run) => {
                            self.diagnostics.clear();
                            for f in &run.fatal_errors {
                                self.diagnostics.push(parse_preformatted_diag(f, true));
                            }
                            if let Some(bt) = &run.bintools {
                                for e in &bt.check_error_details {
                                    self.diagnostics.push(parse_preformatted_diag(e, true));
                                }
                                if let Some(warns) = &bt.warnings {
                                    for w in warns {
                                        self.diagnostics.push(parse_preformatted_diag(w, false));
                                    }
                                }
                            }
                            let msg = if run.success {
                                format!("导表成功（耗时 {:.1}s）", run.elapsed)
                            } else {
                                format!("导表未通过，发现 {} 条错误", self.diagnostics.iter().filter(|d| d.is_error).count())
                            };
                            self.toast = Some((run.success, msg));
                            self.last_run = Some(run);
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                ExporterEvent::BinToolsDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(bt) => {
                            self.diagnostics.clear();
                            for f in &bt.fatal_errors {
                                self.diagnostics.push(parse_preformatted_diag(f, true));
                            }
                            for e in &bt.check_error_details {
                                self.diagnostics.push(parse_preformatted_diag(e, true));
                            }
                            if let Some(warns) = &bt.warnings {
                                for w in warns {
                                    self.diagnostics.push(parse_preformatted_diag(w, false));
                                }
                            }
                            self.toast = Some((
                                bt.success,
                                if bt.success {
                                    format!("BinCmd 生成成功（{:.1}s）", bt.elapsed)
                                } else {
                                    format!("BinCmd 失败（exit={}）", bt.returncode)
                                },
                            ));
                        }
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                ExporterEvent::WatchState(st) => self.watch_state = st,
                ExporterEvent::WatchLog(line) => {
                    self.logs.push(line);
                    if self.logs.len() > 2000 {
                        self.logs.drain(0..500);
                    }
                }
                ExporterEvent::WatchDiags(diags) => self.diagnostics = diags,
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, cfg: &AppConfig) {
        self.poll();
        let dark = cfg.dark_mode;
        let pal = palette(dark);

        ui.horizontal(|ui| {
            ui.heading("导表工具");
            if let Some(s) = &self.scan {
                badge(
                    ui,
                    if s.bincmd_ready { "BinCmd.exe 就绪" } else { "BinCmd 未就绪" },
                    if s.bincmd_ready { pal.ok } else { pal.err },
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.busy {
                    if ui.button("中止").clicked() {
                        self.cancel.cancel(false);
                    }
                } else {
                    if ui.button("扫描工作区").clicked() {
                        self.refresh_scan(cfg);
                    }
                    if ui.button("仅运行 BinCmd").clicked() {
                        self.busy = true;
                        self.logs.clear();
                        exporter::spawn_bintools_only(cfg.clone(), false, self.cancel.clone(), self.tx.clone());
                    }
                    let sel_count: usize = self.selected.values().map(|s| s.len()).sum();
                    if ui
                        .add_enabled(sel_count > 0, egui::Button::new(format!("执行导表 ({sel_count} 页)")))
                        .clicked()
                    {
                        let map: BTreeMap<String, Vec<String>> = self
                            .selected
                            .iter()
                            .filter(|(_, v)| !v.is_empty())
                            .map(|(k, v)| (k.clone(), v.iter().cloned().collect()))
                            .collect();
                        self.busy = true;
                        self.logs.clear();
                        let cl_opt = if self.checkout_cl.trim().is_empty() || self.checkout_cl == "none" {
                            None
                        } else {
                            Some(self.checkout_cl.clone())
                        };
                        exporter::spawn_pipeline(
                            cfg.clone(),
                            map,
                            self.skip_bintools,
                            cl_opt,
                            self.cl_desc.clone(),
                            self.ignore_stale,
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

        ui.add_space(8.0);

        // Watch mode & Pipeline options bar
        card(ui, dark, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("监听导表 (--watch):").strong());
                let (wlabel, wcol) = match self.watch_state {
                    WatchState::Stopped => ("未启动", pal.muted),
                    WatchState::Starting => ("启动中...", pal.warn),
                    WatchState::Watching => ("监听中", pal.ok),
                    WatchState::Building => ("构建中...", pal.accent),
                };
                badge(ui, wlabel, wcol);
                if self.watch_state == WatchState::Stopped {
                    let exe = self
                        .scan
                        .as_ref()
                        .and_then(|s| s.env.get("bincmd_exe").cloned())
                        .unwrap_or_default();
                    if ui.add_enabled(!exe.is_empty(), egui::Button::new("开启自动监听")).clicked() {
                        if let Err(e) = self.watch_handle.start(exe, self.tx.clone()) {
                            self.toast = Some((false, e));
                        }
                    }
                } else {
                    if ui.button("立即触发导表").clicked() {
                        self.watch_handle.trigger_run();
                    }
                    if ui.button("停止监听").clicked() {
                        self.watch_handle.stop();
                    }
                }
                ui.separator();
                ui.label("目标 CL:");
                ui.add(egui::TextEdit::singleline(&mut self.checkout_cl).desired_width(80.0));
                ui.checkbox(&mut self.skip_bintools, "仅拆小表(跳过BinCmd)");
                ui.checkbox(&mut self.ignore_stale, "忽略过期");
            });
        });

        ui.add_space(8.0);

        // Two-column split: Workbooks on left, Diagnostics + Logs on right
        let avail_h = (ui.available_height() - 12.0).max(260.0);
        ui.columns(2, |cols| {
            // Left: Workbook & Sheet selector
            card(&mut cols[0], dark, |ui| {
                section_title(ui, "大表与切页选择", "仅导出选中切页（小表零公式）", dark);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("搜索表名 / Sheet / CL...")
                            .desired_width(ui.available_width() - 90.0),
                    );
                    if ui.small_button("清空选中").clicked() {
                        self.selected.clear();
                    }
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("exporter_wb_list")
                    .max_height((avail_h - 80.0).max(180.0))
                    .show(ui, |ui| {
                        let q = self.search.trim().to_ascii_lowercase();
                        if let Some(scan) = &self.scan {
                            for wb in &scan.workbooks {
                                let wb_match = q.is_empty()
                                    || wb.name.to_ascii_lowercase().contains(&q)
                                    || wb.sheets.iter().any(|sh| {
                                        sh.sheet_name.to_ascii_lowercase().contains(&q)
                                            || sh.table_name.to_ascii_lowercase().contains(&q)
                                    });
                                if !wb_match {
                                    continue;
                                }
                                let sel_count = self.selected.get(&wb.path).map(|s| s.len()).unwrap_or(0);
                                let header = if let Some(cl) = &wb.checked_out_cl {
                                    format!("{} [CL {cl}] ({}/{})", wb.name, sel_count, wb.sheets.len())
                                } else {
                                    format!("{} ({}/{})", wb.name, sel_count, wb.sheets.len())
                                };
                                egui::CollapsingHeader::new(header)
                                    .id_salt(&wb.path)
                                    .default_open(wb.checked_out.unwrap_or(false))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            if ui.small_button("全选本表").clicked() {
                                                let set = self.selected.entry(wb.path.clone()).or_default();
                                                for sh in &wb.sheets {
                                                    set.insert(sh.sheet_name.clone());
                                                }
                                            }
                                            if ui.small_button("取消本表").clicked() {
                                                self.selected.remove(&wb.path);
                                            }
                                        });
                                        for sh in &wb.sheets {
                                            let mut checked = self
                                                .selected
                                                .get(&wb.path)
                                                .map(|s| s.contains(&sh.sheet_name))
                                                .unwrap_or(false);
                                            let label = format!("{}  ({})", sh.sheet_name, sh.table_name);
                                            if ui.checkbox(&mut checked, label).changed() {
                                                let entry = self.selected.entry(wb.path.clone()).or_default();
                                                if checked {
                                                    entry.insert(sh.sheet_name.clone());
                                                } else {
                                                    entry.remove(&sh.sheet_name);
                                                }
                                            }
                                        }
                                    });
                            }
                        } else {
                            ui.label(RichText::new("点击右上角「扫描工作区」加载全部大表").color(pal.muted));
                        }
                    });
            });

            // Right: Diagnostics + Live Log
            card(&mut cols[1], dark, |ui| {
                section_title(
                    ui,
                    "校验诊断与实时日志",
                    &format!("{} 条诊断", self.diagnostics.len()),
                    dark,
                );
                if !self.diagnostics.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("exporter_diags")
                        .max_height(140.0)
                        .show(ui, |ui| {
                            for d in &self.diagnostics {
                                let col = if d.is_error { pal.err } else { pal.warn };
                                ui.label(RichText::new(d.formatted_line()).size(11.5).color(col));
                            }
                        });
                    ui.separator();
                }
                log_box(ui, "exporter_logs", &self.logs, (avail_h - 190.0).max(160.0), dark);
            });
        });
    }
}
