use crate::clients::updater::{self, ReleaseInfo};
use crate::config::{AppConfig, APP_NAME, APP_VERSION};
use crate::platform_win::reveal_in_explorer;
use crate::theme::{apply_theme, badge, configure_fonts, palette};
use crate::views::exporter_view::ExporterViewState;
use crate::views::launcher_view::LauncherViewState;
use crate::views::overview::OverviewState;
use crate::views::psp_view::PspViewState;
use crate::views::qagm_view::QagmViewState;
use crate::views::settings_view::SettingsViewState;
use crate::views::submit_view::SubmitViewState;
use crate::views::tapd_view::TapdViewState;
use egui::{Key, Modifiers, RichText};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Overview,
    Exporter,
    Submit,
    Tapd,
    Qagm,
    Psp,
    Launcher,
    Settings,
}

enum AppBgEvent {
    UpdateChecked(Result<Option<ReleaseInfo>, String>),
    UpdateDownloaded(Result<String, String>),
}

pub struct XyyWinHelperApp {
    cfg: AppConfig,
    tab: NavTab,
    overview: OverviewState,
    exporter: ExporterViewState,
    submit: SubmitViewState,
    tapd: TapdViewState,
    qagm: QagmViewState,
    psp: PspViewState,
    launcher: LauncherViewState,
    settings: SettingsViewState,
    available_update: Option<ReleaseInfo>,
    bg_tx: Sender<AppBgEvent>,
    bg_rx: Receiver<AppBgEvent>,
    last_dark: bool,
}

impl XyyWinHelperApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_fonts(&cc.egui_ctx);
        let cfg = AppConfig::load();
        apply_theme(&cc.egui_ctx, cfg.dark_mode);

        let (bg_tx, bg_rx) = mpsc::channel();
        let mut qagm = QagmViewState::default();
        qagm.init_for_workspace(&cfg.workspace_root());
        qagm.trigger_discover();

        let mut overview = OverviewState::default();
        if !cfg.workspace_root().is_empty() {
            overview.refresh(&cfg);
        }

        let mut launcher = LauncherViewState::default();
        launcher.selected_branch = cfg.launcher_branch.clone();

        let app = Self {
            last_dark: cfg.dark_mode,
            cfg,
            tab: NavTab::Overview,
            overview,
            exporter: ExporterViewState::default(),
            submit: SubmitViewState::default(),
            tapd: TapdViewState::default(),
            qagm,
            psp: PspViewState::default(),
            launcher,
            settings: SettingsViewState::default(),
            available_update: None,
            bg_tx,
            bg_rx,
        };
        app.spawn_update_check();
        app
    }

    fn spawn_update_check(&self) {
        let repo = self.cfg.github_repo.clone();
        let token = self.cfg.github_token.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let _ = tx.send(AppBgEvent::UpdateChecked(updater::check_latest_release(&repo, &token)));
        });
    }

    fn spawn_update_download(&self, rel: ReleaseInfo) {
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = if let Some(url) = rel.download_url {
                updater::download_release_zip(&url, &rel.asset_name).map(|p| p.to_string_lossy().to_string())
            } else {
                Err("该 Release 暂无可下载的 Windows 压缩包".into())
            };
            let _ = tx.send(AppBgEvent::UpdateDownloaded(res));
        });
    }

    fn poll_bg(&mut self) {
        while let Ok(ev) = self.bg_rx.try_recv() {
            match ev {
                AppBgEvent::UpdateChecked(Ok(opt)) => {
                    self.available_update = opt;
                }
                AppBgEvent::UpdateChecked(Err(_)) => {}
                AppBgEvent::UpdateDownloaded(res) => match res {
                    Ok(path) => {
                        let _ = reveal_in_explorer(&path);
                        self.overview.toast = Some((true, format!("更新包已下载至 {path}")));
                    }
                    Err(e) => self.overview.toast = Some((false, e)),
                },
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let shortcuts = [
            (Key::Num1, NavTab::Overview),
            (Key::Num2, NavTab::Exporter),
            (Key::Num3, NavTab::Submit),
            (Key::Num4, NavTab::Tapd),
            (Key::Num5, NavTab::Qagm),
            (Key::Num6, NavTab::Psp),
            (Key::Num7, NavTab::Launcher),
            (Key::Num8, NavTab::Settings),
        ];
        ctx.input(|i| {
            let mods = i.modifiers;
            if mods.matches_logically(Modifiers::COMMAND) || mods.matches_logically(Modifiers::CTRL) {
                for (k, target) in shortcuts {
                    if i.key_pressed(k) {
                        self.tab = target;
                    }
                }
            }
        });
    }
}

impl eframe::App for XyyWinHelperApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.cfg.dark_mode != self.last_dark {
            apply_theme(ctx, self.cfg.dark_mode);
            self.last_dark = self.cfg.dark_mode;
        }
        self.poll_bg();
        self.handle_shortcuts(ctx);
        // Keep background pollers responsive even when idle
        ctx.request_repaint_after(std::time::Duration::from_millis(500));

        let dark = self.cfg.dark_mode;
        let pal = palette(dark);

        // Left navigation sidebar
        egui::SidePanel::left("nav_sidebar")
            .resizable(false)
            .exact_width(184.0)
            .show(ctx, |ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(APP_NAME).size(15.5).strong());
                ui.label(RichText::new(format!("v{APP_VERSION} · Win64")).size(11.0).color(pal.muted));
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                ui.label(RichText::new("工作台").size(11.0).color(pal.muted));
                let nav_items: &[(NavTab, &str, Option<String>)] = &[
                    (NavTab::Overview, "总览", None),
                    (NavTab::Exporter, "导表工具", None),
                    (NavTab::Submit, "提交工具", None),
                    (
                        NavTab::Tapd,
                        "TAPD 看板",
                        Some(self.tapd.active_count()).filter(|&n| n > 0).map(|n| n.to_string()),
                    ),
                    (
                        NavTab::Qagm,
                        "QA 御令台",
                        self.qagm.is_connected().then(|| "●".to_string()),
                    ),
                    (
                        NavTab::Psp,
                        "PSP 版本",
                        self.psp.is_locked().then(|| "●".to_string()),
                    ),
                    (NavTab::Launcher, "打包版客户端", None),
                ];

                for (t, label, tag) in nav_items {
                    ui.horizontal(|ui| {
                        let resp = ui.selectable_label(self.tab == *t, RichText::new(*label).size(13.5));
                        if resp.clicked() {
                            self.tab = *t;
                            match *t {
                                NavTab::Exporter if self.exporter.scan.is_none() => self.exporter.refresh_scan(&self.cfg),
                                NavTab::Submit if self.submit.info.is_none() => self.submit.refresh_all(&self.cfg),
                                NavTab::Psp if self.psp.config.is_none() => self.psp.refresh_config(&self.cfg),
                                NavTab::Launcher if self.launcher.status.is_none() => self.launcher.refresh_all(&self.cfg),
                                _ => {}
                            }
                        }
                        if let Some(badge_txt) = tag {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                badge(ui, badge_txt, pal.ok);
                            });
                        }
                    });
                    ui.add_space(2.0);
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(RichText::new("系统").size(11.0).color(pal.muted));
                if ui
                    .selectable_label(self.tab == NavTab::Settings, RichText::new("设置").size(13.5))
                    .clicked()
                {
                    self.tab = NavTab::Settings;
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Ctrl+1~8 快捷切换").size(10.5).color(pal.muted));
                });
            });

        // Main panel
        let mut req_check_update = false;
        let mut req_download_update = false;

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.tab {
                NavTab::Overview => {
                    self.overview
                        .ui(ui, &self.cfg, &self.available_update, &mut req_download_update);
                }
                NavTab::Exporter => self.exporter.ui(ui, &self.cfg),
                NavTab::Submit => {
                    self.submit
                        .ui(ui, &self.cfg, &self.tapd.cache.items, &self.tapd.cfg.workspace_id);
                }
                NavTab::Tapd => self.tapd.ui(ui, dark),
                NavTab::Qagm => self.qagm.ui(ui, dark),
                NavTab::Psp => self.psp.ui(ui, &self.cfg),
                NavTab::Launcher => self.launcher.ui(ui, &mut self.cfg),
                NavTab::Settings => {
                    self.settings
                        .ui(ui, &mut self.cfg, &self.available_update, &mut req_check_update);
                }
            }
        });

        if req_check_update {
            self.spawn_update_check();
            self.settings.toast = Some((true, "正在检查 GitHub 最新版本...".into()));
        }
        if req_download_update {
            if let Some(rel) = self.available_update.clone() {
                self.spawn_update_download(rel);
                self.overview.toast = Some((true, "正在下载更新包...".into()));
            }
        }

        // Secondary always-on-top TAPD floating viewport
        self.tapd.show_floating_viewport(ctx, dark);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.exporter.watch_handle.stop();
        let _ = self.cfg.save();
    }
}
