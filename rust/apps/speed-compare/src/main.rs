#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod charts;
mod theme;

use eframe::egui;
use std::sync::Arc;

fn main() -> eframe::Result<()> {
    app::install_panic_hook();
    let icon_bytes = include_bytes!("../assets/icon.png");
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1240.0, 900.0])
        .with_min_inner_size([1040.0, 720.0])
        .with_title("程序速度对比");
    if let Ok(icon) = eframe::icon_data::from_png_bytes(icon_bytes) {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "程序速度对比",
        options,
        Box::new(|cc| Ok(Box::new(app::SpeedApp::new(cc)))),
    )
}
