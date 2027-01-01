//! CodeAtlas: static visualization of JavaScript source code.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod editor;
mod ui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("CodeAtlas")
            // Lets Linux desktops match the window to its launcher icon.
            .with_app_id("codeatlas")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "CodeAtlas",
        options,
        Box::new(|cc| Ok(Box::new(app::CodeAtlasApp::new(cc)))),
    )
}
