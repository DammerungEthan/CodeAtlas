//! Left panel: source code.

use codeatlas::i18n::tr;
use eframe::egui;

use super::zoom;
use crate::app::Document;

pub fn show(ui: &mut egui::Ui, document: Option<&mut Document>) {
    match document {
        Some(document) => {
            ui.horizontal(|ui| {
                ui.heading(tr("Source", "Código"));
                zoom::buttons(ui, &mut document.zoom.source);
            });
            document.source.show(ui, document.zoom.source);
        }
        None => {
            ui.heading(tr("Source", "Código"));
            ui.weak(tr("No file loaded.", "No hay ningún archivo abierto."));
            ui.take_available_space();
        }
    }
}
