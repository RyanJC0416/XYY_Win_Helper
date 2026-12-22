use crate::clients::updater::ReleaseInfo;
use crate::config::{AppConfig, APP_VERSION};
use crate::platform_win::{detect_unity_editor_binary, reveal_in_explorer};
use crate::theme::{badge, card, palette, section_title};
use egui::{RichText, Ui};

pub struct SettingsViewState {
    pub show_p4_password: bool,
    pub toast: Option<(bool, String)>,
}

impl Default for SettingsViewState {
    fn default() -> Self {
        Self {
            show_p4_password: false,
            toast: None,
        }
    }
}

impl SettingsViewState {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        cfg: &mut AppConfig,
        available_update: &Option<ReleaseInfo>,
        on_check_update: &mut bool,
    ) {
        let dark = cfg.dark_mode;
        let pal = palette(dark);

        ui.horizontal(|ui| {
            ui.heading("设置");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("保存全部配置").clicked() {
                    match cfg.save() {
                        Ok(_) => self.toast = Some((true, format!("已保存到 {}", AppConfig::config_path().display()))),
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                if ui.button("打开配置目录").clicked() {
                    let _ = reveal_in_explorer(&AppConfig::app_data_dir().to_string_lossy());
                }
            });
        });

        if let Some((ok, msg)) = &self.toast {
            ui.add_space(4.0);
            badge(ui, msg, if *ok { pal.ok } else { pal.err });
        }

        ui.add_space(8.0);
        egui::ScrollArea::vertical().id_salt("settings_scroll").show(ui, |ui| {
            // Workspace & Unity
            card(ui, dark, |ui| {
                section_title(ui, "工作区与 Unity 路径", "所有路径仅保存在本机 %APPDATA%\\XYY_Win_Helper\\config.json", dark);
                ui.horizontal(|ui| {
                    ui.label("Unity 工程目录:");
                    ui.add(egui::TextEdit::singleline(&mut cfg.unity_project_path).desired_width(380.0).hint_text(r"例如 D:\WorkSpace\ProjectXYY\client\unity"));
                    if ui.button("浏览...").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            cfg.unity_project_path = dir.to_string_lossy().to_string();
                            let _ = cfg.save();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Unity.exe 路径:");
                    ui.add(egui::TextEdit::singleline(&mut cfg.unity_editor_binary).desired_width(380.0).hint_text("留空则自动探测 Unity Hub"));
                    if ui.button("自动探测").clicked() {
                        if let Some(found) = detect_unity_editor_binary(&cfg.unity_project_dir()) {
                            cfg.unity_editor_binary = found;
                            let _ = cfg.save();
                            self.toast = Some((true, "已探测到 Unity 编辑器".into()));
                        } else {
                            self.toast = Some((false, "未自动探测到 Unity.exe，请手动选择".into()));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("打包版存储目录:");
                    ui.add(egui::TextEdit::singleline(&mut cfg.launcher_storage_root).desired_width(380.0).hint_text("留空则存放在 %LOCALAPPDATA%\\XYY_Win_Helper\\ClientBuilds"));
                    if ui.button("浏览...").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            cfg.launcher_storage_root = dir.to_string_lossy().to_string();
                            let _ = cfg.save();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Python 路径(可选):");
                    ui.add(egui::TextEdit::singleline(&mut cfg.python_binary).desired_width(380.0).hint_text("留空优先使用自带 python/python.exe 或系统 PATH"));
                });
            });

            ui.add_space(8.0);

            // Perforce
            card(ui, dark, |ui| {
                section_title(ui, "Perforce 凭据", "留空将回退系统默认 p4 set 配置；配置密码后使用独立 P4TICKETS", dark);
                egui::Grid::new("p4_settings_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label("P4PORT:");
                    ui.add(egui::TextEdit::singleline(&mut cfg.p4_port).desired_width(320.0).hint_text("host:1666"));
                    ui.end_row();

                    ui.label("P4CLIENT:");
                    ui.add(egui::TextEdit::singleline(&mut cfg.p4_client).desired_width(320.0));
                    ui.end_row();

                    ui.label("P4USER:");
                    ui.add(egui::TextEdit::singleline(&mut cfg.p4_user).desired_width(320.0));
                    ui.end_row();

                    ui.label("P4PASSWD:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut cfg.p4_password)
                                .password(!self.show_p4_password)
                                .desired_width(260.0),
                        );
                        ui.checkbox(&mut self.show_p4_password, "显示");
                    });
                    ui.end_row();

                    ui.label("p4.exe 路径(可选):");
                    ui.add(egui::TextEdit::singleline(&mut cfg.p4_binary).desired_width(320.0).hint_text("留空自动查找 Perforce 安装目录"));
                    ui.end_row();

                    ui.label("默认 Pending CL:");
                    ui.add(egui::TextEdit::singleline(&mut cfg.default_changelist).desired_width(140.0));
                    ui.end_row();
                });
            });

            ui.add_space(8.0);

            // Appearance & Updates
            card(ui, dark, |ui| {
                section_title(ui, "外观与自动更新", &format!("当前版本 v{APP_VERSION}"), dark);
                if ui.checkbox(&mut cfg.dark_mode, "深色模式 (Dark Mode)").changed() {
                    let _ = cfg.save();
                }
                ui.horizontal(|ui| {
                    ui.label("GitHub 更新仓库:");
                    ui.add(egui::TextEdit::singleline(&mut cfg.github_repo).desired_width(280.0));
                    if ui.button("立即检查更新").clicked() {
                        *on_check_update = true;
                    }
                });
                if let Some(rel) = available_update {
                    badge(ui, &format!("可更新至 v{}", rel.version), pal.accent);
                } else {
                    ui.label(RichText::new("当前已是最新版本或尚未检测到更新").size(11.5).color(pal.muted));
                }
            });
        });
    }
}
