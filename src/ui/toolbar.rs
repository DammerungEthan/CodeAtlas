//! Top toolbar: file operations and graph controls.

use eframe::egui;

use crate::app::Document;

/// Returns `true` when the user asks to open a file.
pub fn show(ui: &mut egui::Ui, document: Option<&Document>, error: Option<&str>) -> bool {
    let open = ui
        .horizontal(|ui| {
            ui.strong("CodeAtlas");
            ui.separator();
            let open = ui.button("Open file…").clicked();
            if let Some(document) = document {
                ui.weak(document.path.display().to_string());
            }
            open
        })
        .inner;
    if let Some(error) = error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    open
}
