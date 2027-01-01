//! Top toolbar: file operations and graph controls.

use codeatlas::graph::{EdgeKind, edge_color};
use eframe::egui;

use crate::app::Document;

/// Returns `true` when the user asks to open a file.
pub fn show(ui: &mut egui::Ui, document: Option<&mut Document>, error: Option<&str>) -> bool {
    let open = ui
        .horizontal_wrapped(|ui| {
            ui.strong("CodeAtlas");
            ui.separator();
            let open = ui.button("Open file…").clicked();
            if let Some(document) = document {
                graph_controls(ui, document);
            }
            open
        })
        .inner;
    if let Some(error) = error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    open
}

fn graph_controls(ui: &mut egui::Ui, document: &mut Document) {
    ui.separator();
    if ui.button("Fit graph").clicked() {
        document.view.fit();
    }
    if ui.button("Reset view").clicked() {
        document.view.reset(&document.graph);
    }
    ui.separator();
    let filters = &mut document.view.filters;
    for (value, text, kind) in [
        (&mut filters.calls, "Calls", EdgeKind::Call),
        (&mut filters.data_flow, "Data flow", EdgeKind::DataFlow),
        (&mut filters.returns, "Returns", EdgeKind::Return),
    ] {
        ui.checkbox(value, egui::RichText::new(text).color(edge_color(kind)));
    }
    ui.checkbox(&mut filters.external, "External");
    ui.weak("dashed = not fully resolved");
    ui.separator();
    let name = document.path.file_name().unwrap_or_default();
    ui.weak(name.to_string_lossy())
        .on_hover_text(document.path.display().to_string());
}
