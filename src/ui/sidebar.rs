//! Left panel: JavaScript source.

use eframe::egui;

use crate::app::Document;

pub fn show(ui: &mut egui::Ui, document: Option<&Document>) {
    ui.heading("Source");
    let Some(document) = document else {
        ui.weak("No file loaded.");
        ui.take_available_space();
        return;
    };
    if document.lines.is_empty() {
        ui.weak("The file is empty.");
        ui.take_available_space();
        return;
    }
    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    let width = document.lines.len().to_string().len();
    // Only visible rows are laid out, so large files stay responsive.
    egui::ScrollArea::both().auto_shrink(false).show_rows(
        ui,
        row_height,
        document.lines.len(),
        |ui, rows| {
            for index in rows {
                let line = format!("{:>width$}  {}", index + 1, document.lines[index]);
                ui.add(
                    egui::Label::new(egui::RichText::new(line).monospace())
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            }
        },
    );
}
