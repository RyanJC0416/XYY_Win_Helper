#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod clients;
mod config;
mod platform_win;
mod python_bridge;
mod theme;
mod views;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("XYY_Win_Helper")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([920.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        "XYY_Win_Helper",
        options,
        Box::new(|cc| Ok(Box::new(app::XyyWinHelperApp::new(cc)))),
    )
}
