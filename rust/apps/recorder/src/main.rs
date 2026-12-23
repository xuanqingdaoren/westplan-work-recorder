#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gantt;
mod theme;

use eframe::egui;
use std::sync::Arc;

fn main() -> eframe::Result<()> {
    app::install_panic_hook();
    let icon_bytes = include_bytes!("../assets/icon.png");
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1320.0, 860.0])
        .with_min_inner_size([1040.0, 660.0])
        .with_title("西部计划工作记录器");
    if let Ok(icon) = eframe::icon_data::from_png_bytes(icon_bytes) {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "西部计划工作记录器",
        options,
        Box::new(|cc| Ok(Box::new(app::RecorderApp::new(cc)))),
    )
}
