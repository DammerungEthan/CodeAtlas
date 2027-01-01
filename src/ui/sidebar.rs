//! Left panel: JavaScript source.

use eframe::egui;

use crate::app::Document;

pub fn show(ui: &mut egui::Ui, document: Option<&mut Document>) {
    ui.heading("Source");
    match document {
        Some(document) => document.source.show(ui),
        None => {
            ui.weak("No file loaded.");
            ui.take_available_space();
        }
    }
}
