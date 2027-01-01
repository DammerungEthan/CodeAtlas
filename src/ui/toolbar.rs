//! Top toolbar: file operations, view mode and graph controls.

use codeatlas::graph::{EdgeKind, ViewPreset, edge_color};
use eframe::egui;

use crate::app::{Action, Document, ViewMode, find_id};

#[derive(Default)]
pub struct ToolbarResponse {
    pub open_requested: bool,
    pub reload_requested: bool,
    pub settings_requested: bool,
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
        response.settings_requested = ui.button("Settings").clicked();
        if let Some(document) = document {
            response.reload_requested = ui
                .button("Reload")
                .on_hover_text("Read the file again (F5)")
                .clicked();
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
                graph_controls(ui, document, &mut response.action);
                search(ui, document, &mut response.action);
            }
            ui.separator();
            let name = document.path.file_name().unwrap_or_default();
            ui.weak(name.to_string_lossy())
                .on_hover_text(document.path.display().to_string());
            if !document.headers.is_empty() {
                let paths: Vec<_> = document
                    .headers
                    .iter()
                    .map(|(path, _)| path.display().to_string())
                    .collect();
                ui.weak(format!("headers: {}", paths.len()))
                    .on_hover_text(paths.join("\n"));
            }
            if !document.missing_headers.is_empty() {
                let missing = document.missing_headers.join("\n");
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("headers not found: {}", document.missing_headers.len()),
                )
                .on_hover_text(missing);
            }
        }
    });
    if let Some(error) = error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    response
}

/// Finds a node by name and moves the view to it.
fn search(ui: &mut egui::Ui, document: &mut Document, action: &mut Option<Action>) {
    ui.separator();
    let field = ui.add(
        egui::TextEdit::singleline(&mut document.find)
            .id(find_id())
            .hint_text("Find node (Ctrl+F)")
            .desired_width(150.0),
    );
    let matches = document.matches();
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let mut chosen = matches.first().copied().filter(|_| enter);
    for &node in &matches {
        if ui.small_button(&document.graph[node].name).clicked() {
            chosen = Some(node);
        }
    }
    if !document.find.trim().is_empty() && matches.is_empty() {
        ui.weak("no match");
    }
    if let Some(node) = chosen {
        *action = Some(Action::Focus(node));
        document.find.clear();
    }
}

fn graph_controls(ui: &mut egui::Ui, document: &mut Document, action: &mut Option<Action>) {
    ui.separator();
    if ui.button("Fit graph").clicked() {
        document.view.fit();
    }
    if ui.button("Reset view").clicked() {
        document.view.reset(&document.graph);
    }
    let selected = document.view.selected.is_some();
    if ui
        .add_enabled(selected, egui::Button::new("Focus selection"))
        .on_hover_text("Move to the selected node and its neighbors (F)")
        .clicked()
    {
        *action = Some(Action::FocusSelection);
    }
    if document.mode == ViewMode::Space {
        ui.separator();
        for (preset, text) in [
            (ViewPreset::Angle, "Angle"),
            (ViewPreset::Front, "Front"),
            (ViewPreset::Above, "Above"),
        ] {
            if ui.button(text).clicked() {
                *action = Some(Action::Look(preset));
            }
        }
    }
    ui.separator();
    let dark = ui.visuals().dark_mode;
    let filters = &mut document.view.filters;
    for (value, text, kind) in [
        (&mut filters.calls, "Calls", EdgeKind::Call),
        (&mut filters.data_flow, "Data flow", EdgeKind::DataFlow),
        (&mut filters.returns, "Returns", EdgeKind::Return),
    ] {
        ui.checkbox(
            value,
            egui::RichText::new(text).color(edge_color(kind, dark)),
        );
    }
    ui.checkbox(&mut filters.external, "External");
    ui.weak("dashed = not fully resolved");
}
