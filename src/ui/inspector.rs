//! Bottom panel: details of the selected node.

use eframe::egui;

pub fn show(ui: &mut egui::Ui) {
    ui.heading("Inspector");
    ui.weak("No node selected.");
    ui.take_available_space();
}
