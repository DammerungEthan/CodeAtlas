//! Left panel: source code.

use eframe::egui;

use super::zoom;
use crate::app::Document;

pub fn show(ui: &mut egui::Ui, document: Option<&mut Document>) {
    match document {
        Some(document) => {
            ui.horizontal(|ui| {
                ui.heading("Source");
                zoom::buttons(ui, &mut document.zoom.source);
            });
            document.source.show(ui, document.zoom.source);
        }
        None => {
            ui.heading("Source");
            ui.weak("No file loaded.");
            ui.take_available_space();
        }
    }
}
