//! Top toolbar: file operations, view mode and graph controls.

use codeatlas::graph::{EdgeKind, edge_color};
use eframe::egui;

use crate::app::{Action, Document, ViewMode};

#[derive(Default)]
pub struct ToolbarResponse {
    pub open_requested: bool,
    pub action: Option<Action>,
}

pub fn show(
    ui: &mut egui::Ui,
    document: Option<&mut Document>,
    error: Option<&str>,
) -> ToolbarResponse {
    let mut response = ToolbarResponse::default();
    ui.horizontal_wrapped(|ui| {
        ui.strong("CodeAtlas");
        ui.separator();
        response.open_requested = ui.button("Open file…").clicked();
        if let Some(document) = document {
            ui.separator();
            for (mode, text) in [
                (ViewMode::Flat, "2D graph"),
                (ViewMode::Space, "3D graph"),
                (ViewMode::Functions, "Functions"),
            ] {
                if ui.selectable_label(document.mode == mode, text).clicked() {
                    response.action = Some(Action::SetMode(mode));
                }
            }
            if document.mode != ViewMode::Functions {
                graph_controls(ui, document);
            }
            ui.separator();
            let name = document.path.file_name().unwrap_or_default();
            ui.weak(name.to_string_lossy())
                .on_hover_text(document.path.display().to_string());
        }
    });
    if let Some(error) = error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    response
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
}
