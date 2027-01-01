//! Top toolbar: file operations, view mode and graph controls.

use codeatlas::graph::{EdgeKind, ViewPreset, edge_color};
use codeatlas::{i18n::tr, trf};
use eframe::egui;

use std::path::PathBuf;

use super::welcome::{primary_button, recent_entry};
use crate::app::{Action, Document, ViewMode, find_id};

#[derive(Default)]
pub struct ToolbarResponse {
    pub open_requested: bool,
    pub reload_requested: bool,
    pub settings_requested: bool,
    pub about_requested: bool,
    /// A file chosen from the recent list.
    pub recent: Option<PathBuf>,
    pub action: Option<Action>,
}

pub fn show(
    ui: &mut egui::Ui,
    document: Option<&mut Document>,
    error: Option<&str>,
    recent: &[PathBuf],
) -> ToolbarResponse {
    let mut response = ToolbarResponse::default();
    ui.horizontal_wrapped(|ui| {
        ui.strong("CodeAtlas");
        ui.separator();
        response.open_requested = primary_button(ui, tr("Open file…", "Abrir archivo…")).clicked();
        if !recent.is_empty() {
            ui.menu_button(tr("Recent", "Recientes"), |ui| {
                for path in recent {
                    if recent_entry(ui, path).clicked() {
                        response.recent = Some(path.clone());
                        ui.close();
                    }
                }
            });
        }
        response.settings_requested = ui.button(tr("Settings", "Ajustes")).clicked();
        response.about_requested = ui.button(tr("About", "Acerca de")).clicked();
        if let Some(document) = document {
            response.reload_requested = ui
                .button(tr("Reload", "Recargar"))
                .on_hover_text(tr(
                    "Read the file again (F5)",
                    "Volver a leer el archivo (F5)",
                ))
                .clicked();
            ui.separator();
            for (mode, text) in [
                (ViewMode::Flat, tr("2D graph", "Grafo 2D")),
                (ViewMode::Space, tr("3D graph", "Grafo 3D")),
                (ViewMode::Functions, tr("Functions", "Funciones")),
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
                ui.weak(trf!("headers: {}", "cabeceras: {}", paths.len()))
                    .on_hover_text(paths.join("\n"));
            }
            if !document.missing_headers.is_empty() {
                let missing = document.missing_headers.join("\n");
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    trf!(
                        "headers not found: {}",
                        "cabeceras no encontradas: {}",
                        document.missing_headers.len()
                    ),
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
            .hint_text(tr("Find node (Ctrl+F)", "Buscar nodo (Ctrl+F)"))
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
        ui.weak(tr("no match", "sin resultados"));
    }
    if let Some(node) = chosen {
        *action = Some(Action::Focus(node));
        document.find.clear();
    }
}

fn graph_controls(ui: &mut egui::Ui, document: &mut Document, action: &mut Option<Action>) {
    ui.separator();
    if ui.button(tr("Fit graph", "Ajustar grafo")).clicked() {
        document.view.fit();
    }
    if ui.button(tr("Reset view", "Restablecer vista")).clicked() {
        document.view.reset(&document.graph);
    }
    let selected = document.view.selected.is_some();
    if ui
        .add_enabled(
            selected,
            egui::Button::new(tr("Focus selection", "Centrar selección")),
        )
        .on_hover_text(tr(
            "Move to the selected node and its neighbors (F)",
            "Ir al nodo seleccionado y sus vecinos (F)",
        ))
        .clicked()
    {
        *action = Some(Action::FocusSelection);
    }
    if document.mode == ViewMode::Space {
        ui.separator();
        for (preset, text) in [
            (ViewPreset::Angle, tr("Angle", "Ángulo")),
            (ViewPreset::Front, tr("Front", "Frente")),
            (ViewPreset::Above, tr("Above", "Arriba")),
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
        (&mut filters.calls, tr("Calls", "Llamadas"), EdgeKind::Call),
        (
            &mut filters.data_flow,
            tr("Data flow", "Datos"),
            EdgeKind::DataFlow,
        ),
        (
            &mut filters.returns,
            tr("Returns", "Retornos"),
            EdgeKind::Return,
        ),
    ] {
        ui.checkbox(
            value,
            egui::RichText::new(text).color(edge_color(kind, dark)),
        );
    }
    ui.checkbox(&mut filters.external, tr("External", "Externos"));
    // The legend on the graph says the same.
    if !document.view.style.legend {
        ui.weak(tr(
            "dashed = not fully resolved",
            "discontinua = no resuelta del todo",
        ));
    }
}
