use crate::clients::unity_mcp::{self, UnityMcpStatus};
use crate::clients::updater::ReleaseInfo;
use crate::config::{AppConfig, APP_VERSION};
use crate::platform_win::{
    clean_unity_temp, kill_process, launch_lingshu_tool, launch_unity_editor, lingshu_tool_path,
    list_unity_processes, open_external, reveal_in_explorer, UnityProcessInfo, LINGSHU_TOOLS,
};
use crate::theme::{badge, card, palette, section_title};
use egui::{RichText, Ui};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

pub enum OverviewEvent {
    McpStatus(Result<UnityMcpStatus, String>),
    McpAction(Result<String, String>),
    UnityProcs(Vec<UnityProcessInfo>),
}

pub struct OverviewState {
    pub mcp: Option<UnityMcpStatus>,
    pub mcp_busy: bool,
    pub mcp_deploy_targets: [bool; 5], // antigravity, cursor, codebuddy, codex, claude
    pub unity_procs: Vec<UnityProcessInfo>,
    pub toast: Option<(bool, String)>,
    tx: Sender<OverviewEvent>,
    rx: Receiver<OverviewEvent>,
}

const TARGET_IDS: [&str; 5] = ["antigravity", "cursor", "codebuddy", "codex", "claude"];
const TARGET_LABELS: [&str; 5] = ["Antigravity", "Cursor", "CodeBuddy", "Codex", "Claude"];

impl Default for OverviewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            mcp: None,
            mcp_busy: false,
            mcp_deploy_targets: [true, false, false, false, false],
            unity_procs: Vec::new(),
            toast: None,
            tx,
            rx,
        }
    }
}

impl OverviewState {
    pub fn refresh(&mut self, cfg: &AppConfig) {
        self.mcp_busy = true;
        let cfg_c = cfg.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(OverviewEvent::UnityProcs(list_unity_processes()));
            let _ = tx.send(OverviewEvent::McpStatus(unity_mcp::fetch_status(&cfg_c)));
        });
    }

    pub fn poll(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                OverviewEvent::McpStatus(res) => {
                    self.mcp_busy = false;
                    match res {
                        Ok(st) => self.mcp = Some(st),
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                OverviewEvent::McpAction(res) => {
                    self.mcp_busy = false;
                    match res {
                        Ok(msg) => self.toast = Some((true, msg)),
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                OverviewEvent::UnityProcs(list) => self.unity_procs = list,
            }
        }
    }

    fn selected_targets(&self) -> Vec<String> {
        TARGET_IDS
            .iter()
            .enumerate()
            .filter_map(|(i, id)| self.mcp_deploy_targets[i].then(|| (*id).to_string()))
            .collect()
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        cfg: &AppConfig,
        available_update: &Option<ReleaseInfo>,
        on_download_update: &mut bool,
    ) {
        self.poll();
        let dark = cfg.dark_mode;
        let pal = palette(dark);
        let ws = cfg.workspace_root();
        let unity_dir = cfg.unity_project_dir();

        ui.horizontal(|ui| {
            ui.heading("总览工作台");
            ui.label(RichText::new(format!("v{APP_VERSION} · Windows 原生")).color(pal.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!self.mcp_busy, egui::Button::new("刷新状态")).clicked() {
                    self.refresh(cfg);
                }
            });
        });

        if let Some((ok, msg)) = &self.toast {
            ui.add_space(4.0);
            badge(ui, msg, if *ok { pal.ok } else { pal.err });
        }

        if let Some(rel) = available_update {
            ui.add_space(8.0);
            card(ui, dark, |ui| {
                ui.horizontal(|ui| {
                    badge(ui, &format!("发现新版本 v{}", rel.version), pal.accent);
                    ui.label("可下载最新 Windows 发行包更新");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("下载更新包").clicked() {
                            *on_download_update = true;
                        }
                        if ui.button("查看 Release").clicked() {
                            let _ = open_external(&rel.html_url);
                        }
                    });
                });
            });
        }

        ui.add_space(8.0);

        // Card 1: Workspace & Unity Process Management
        card(ui, dark, |ui| {
            section_title(ui, "工程与 Unity 进程", "工作区概览、快速启动与 Temp 清理", dark);
            ui.horizontal(|ui| {
                ui.label(RichText::new("工作区:").strong());
                if ws.is_empty() {
                    ui.label(RichText::new("未配置（请前往「设置」选择 client/unity 目录）").color(pal.warn));
                } else {
                    ui.monospace(&ws);
                    if ui.small_button("打开目录").clicked() {
                        if let Err(e) = reveal_in_explorer(&ws) {
                            self.toast = Some((false, e));
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Perforce:").strong());
                let p4_desc = if cfg.p4_port.is_empty() && cfg.p4_client.is_empty() {
                    "使用系统默认 P4 配置".to_string()
                } else {
                    format!("{} · {} · {}", cfg.p4_port, cfg.p4_client, cfg.p4_user)
                };
                ui.label(RichText::new(p4_desc).color(pal.muted));
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("启动 Unity 编辑器").clicked() {
                    match launch_unity_editor(&unity_dir, &cfg.unity_editor_binary) {
                        Ok(m) => self.toast = Some((true, m)),
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                if ui.button("清理 Unity Temp").clicked() {
                    match clean_unity_temp(&unity_dir) {
                        Ok(m) => self.toast = Some((true, m)),
                        Err(e) => self.toast = Some((false, e)),
                    }
                }
                if ui.button("刷新 Unity 进程").clicked() {
                    self.unity_procs = list_unity_processes();
                }
            });

            if !self.unity_procs.is_empty() {
                ui.add_space(6.0);
                for proc in self.unity_procs.clone() {
                    ui.horizontal(|ui| {
                        badge(ui, &format!("Unity PID {}", proc.pid), pal.ok);
                        let short: String = proc.command_line.chars().take(72).collect();
                        ui.label(RichText::new(short).size(11.5).color(pal.muted));
                        if ui.small_button("强杀").clicked() {
                            match kill_process(proc.pid) {
                                Ok(_) => {
                                    self.toast = Some((true, format!("已终止 Unity PID {}", proc.pid)));
                                    self.unity_procs = list_unity_processes();
                                }
                                Err(e) => self.toast = Some((false, e)),
                            }
                        }
                    });
                }
            } else {
                ui.label(RichText::new("当前无运行中的 Unity.exe 进程").size(11.5).color(pal.muted));
            }
        });

        ui.add_space(8.0);

        // Card 2: Unity MCP Control
        card(ui, dark, |ui| {
            section_title(ui, "Unity MCP 桥接服务 (tz-unity)", "端口 47123/47124 · 一键拉起与多 IDE 部署", dark);
            if let Some(st) = &self.mcp {
                ui.horizontal_wrapped(|ui| {
                    badge(
                        ui,
                        if st.server_running { "McpServer 运行中" } else { "McpServer 未启动" },
                        if st.server_running { pal.ok } else { pal.muted },
                    );
                    badge(
                        ui,
                        if st.editor_connected { "Unity 已连接" } else { "Unity 未连接" },
                        if st.editor_connected { pal.ok } else { pal.warn },
                    );
                    if st.is_compiling {
                        badge(ui, "Unity 编译中...", pal.warn);
                    } else if st.ready_for_tools {
                        badge(ui, "工具就绪", pal.accent);
                    }
                    if let Some(pid) = st.server_pid {
                        ui.label(RichText::new(format!("PID {pid}")).size(11.5).color(pal.muted));
                    }
                });
                if let Some(err) = &st.probe_error {
                    if !err.is_empty() && !st.editor_connected {
                        ui.label(RichText::new(format!("探针信息: {err}")).size(11.5).color(pal.muted));
                    }
                }
            } else {
                ui.label(RichText::new("点击右上角「刷新状态」检测 Unity MCP").color(pal.muted));
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("部署目标:");
                for i in 0..TARGET_IDS.len() {
                    ui.checkbox(&mut self.mcp_deploy_targets[i], TARGET_LABELS[i]);
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!self.mcp_busy, egui::Button::new("一键自愈并启动 MCP")).clicked() {
                    self.mcp_busy = true;
                    let cfg_c = cfg.clone();
                    let targets = self.selected_targets();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let _ = tx.send(OverviewEvent::McpStatus(unity_mcp::ensure(&cfg_c, &targets, false)));
                    });
                }
                if ui.add_enabled(!self.mcp_busy, egui::Button::new("部署配置到所选 IDE")).clicked() {
                    let targets = self.selected_targets();
                    if targets.is_empty() {
                        self.toast = Some((false, "请至少勾选一个部署目标".into()));
                    } else {
                        self.mcp_busy = true;
                        let cfg_c = cfg.clone();
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let _ = tx.send(OverviewEvent::McpAction(unity_mcp::deploy(&cfg_c, &targets)));
                        });
                    }
                }
                if ui.add_enabled(!self.mcp_busy, egui::Button::new("停止 MCP")).clicked() {
                    self.mcp_busy = true;
                    let cfg_c = cfg.clone();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let res = unity_mcp::stop(&cfg_c);
                        let _ = tx.send(OverviewEvent::McpAction(res));
                        let _ = tx.send(OverviewEvent::McpStatus(unity_mcp::fetch_status(&cfg_c)));
                    });
                }
            });
        });

        ui.add_space(8.0);

        // Card 3: Lingshu Native Windows Toolbox
        card(ui, dark, |ui| {
            section_title(ui, "灵枢原生工具箱", "Windows 原生直启工作区内置 .exe 工具", dark);
            for tool in LINGSHU_TOOLS {
                let exe_path = lingshu_tool_path(&ws, tool);
                let exists = !ws.is_empty() && exe_path.is_file();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tool.title).strong());
                    ui.label(RichText::new(tool.subtitle).size(11.5).color(pal.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(exists, egui::Button::new("启动")).clicked() {
                            match launch_lingshu_tool(&ws, tool) {
                                Ok(m) => self.toast = Some((true, m)),
                                Err(e) => self.toast = Some((false, e)),
                            }
                        }
                        if exists {
                            if ui.small_button("目录").clicked() {
                                let _ = reveal_in_explorer(&exe_path.to_string_lossy());
                            }
                            badge(ui, "就绪", pal.ok);
                        } else {
                            badge(ui, "未检出", pal.muted);
                        }
                    });
                });
            }
        });
    }
}
