use egui::{Color32, FontData, FontDefinitions, FontFamily, Frame, Margin, RichText, Rounding, Stroke, Ui};
use std::fs;
use std::path::Path;

pub struct Palette {
    pub accent: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
    pub muted: Color32,
    pub card_bg: Color32,
    pub card_border: Color32,
    pub log_bg: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            accent: Color32::from_rgb(86, 156, 255),
            ok: Color32::from_rgb(72, 207, 132),
            warn: Color32::from_rgb(245, 180, 72),
            err: Color32::from_rgb(244, 102, 102),
            muted: Color32::from_rgb(155, 162, 175),
            card_bg: Color32::from_rgb(30, 33, 40),
            card_border: Color32::from_rgb(55, 60, 72),
            log_bg: Color32::from_rgb(18, 20, 25),
        }
    } else {
        Palette {
            accent: Color32::from_rgb(28, 108, 232),
            ok: Color32::from_rgb(24, 152, 82),
            warn: Color32::from_rgb(206, 128, 16),
            err: Color32::from_rgb(214, 58, 58),
            muted: Color32::from_rgb(108, 116, 128),
            card_bg: Color32::from_rgb(252, 253, 255),
            card_border: Color32::from_rgb(220, 226, 236),
            log_bg: Color32::from_rgb(245, 247, 251),
        }
    }
}

/// Load a CJK-capable system font so Chinese UI labels never render as tofu boxes.
pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let candidates: &[&str] = &[
        // Windows standard CJK fonts
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
        r"C:\Windows\Fonts\Deng.ttf",
        // macOS fallback (for local development / testing)
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        // Linux fallback
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    ];

    for path_str in candidates {
        let p = Path::new(path_str);
        if p.is_file() {
            if let Ok(bytes) = fs::read(p) {
                let name = "sys_cjk".to_owned();
                fonts.font_data.insert(name.clone(), FontData::from_owned(bytes));
                if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                    fam.insert(0, name.clone());
                }
                if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                    fam.push(name);
                }
                break;
            }
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context, dark: bool) {
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.window_rounding = Rounding::same(8.0);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);
    visuals.widgets.active.rounding = Rounding::same(6.0);
    ctx.set_visuals(visuals);
}

pub fn card(ui: &mut Ui, dark: bool, add_contents: impl FnOnce(&mut Ui)) {
    let p = palette(dark);
    Frame::none()
        .fill(p.card_bg)
        .stroke(Stroke::new(1.0_f32, p.card_border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 30);
    Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 90)))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).strong().color(color));
        });
}

pub fn section_title(ui: &mut Ui, title: &str, subtitle: &str, dark: bool) {
    let p = palette(dark);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(14.5).strong());
        if !subtitle.is_empty() {
            ui.label(RichText::new(subtitle).size(11.5).color(p.muted));
        }
    });
    ui.add_space(4.0);
}

pub fn log_box(ui: &mut Ui, id_salt: &str, lines: &[String], height: f32, dark: bool) {
    let p = palette(dark);
    Frame::none()
        .fill(p.log_bg)
        .stroke(Stroke::new(1.0_f32, p.card_border))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::same(8.0))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(id_salt)
                .max_height(height)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if lines.is_empty() {
                        ui.label(RichText::new("（暂无日志输出）").size(11.5).color(p.muted));
                    } else {
                        for line in lines {
                            let color = if line.contains("[FAIL]") || line.contains("[ERROR]") || line.contains("[BLOCK]") || line.contains("Exception") {
                                p.err
                            } else if line.contains("[WARN]") {
                                p.warn
                            } else if line.contains("[OK]") {
                                p.ok
                            } else {
                                ui.visuals().text_color()
                            };
                            ui.label(RichText::new(line).monospace().size(11.5).color(color));
                        }
                    }
                });
        });
}
