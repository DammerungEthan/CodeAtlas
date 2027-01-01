//! Central panel: the interactive graph and analysis warnings.

use codeatlas::{graph::GraphView, i18n::tr, trf};
use eframe::egui;

use crate::app::{Action, Document};

pub fn show(ui: &mut egui::Ui, document: Option<&mut Document>) -> Option<Action> {
    let Some(document) = document else {
        ui.centered_and_justified(|ui| {
            ui.weak(tr(
                "Open or drop a JavaScript, Python or C++ file to analyze it.",
                "Abre o suelta un archivo JavaScript, Python o C++ para analizarlo.",
            ))
        });
        return None;
    };
    let mut action = syntax_warnings(ui, document);
    if document.graph.node_count() == 0 {
        ui.centered_and_justified(|ui| {
            ui.weak(tr(
                "No functions or calls found.",
                "No se encontraron funciones ni llamadas.",
            ))
        });
    } else {
        let area = ui.available_rect_before_wrap();
        let response = document.view.show(ui, &document.graph);
        zoom_buttons(ui, area, &mut document.view);
        if let Some(node) = response.open {
            action = Some(Action::Open(node));
        } else if response.selection_changed {
            action = Some(Action::FollowSelection);
        }
    }
    action
}

/// - and + over the top right corner of the graph.
fn zoom_buttons(ui: &mut egui::Ui, area: egui::Rect, view: &mut GraphView) {
    let size = egui::vec2(28.0, 24.0);
    let plus = egui::Rect::from_min_size(area.right_top() + egui::vec2(-36.0, 8.0), size);
    let minus = plus.translate(egui::vec2(-34.0, 0.0));
    for (rect, text, hint, factor) in [
        (
            minus,
            "-",
            tr("Zoom out the graph", "Alejar el grafo"),
            1.0 / 1.2,
        ),
        (plus, "+", tr("Zoom in the graph", "Acercar el grafo"), 1.2),
    ] {
        if ui
            .put(rect, egui::Button::new(text))
            .on_hover_text(hint)
            .clicked()
        {
            view.zoom_by(factor);
            ui.ctx().request_repaint();
        }
    }
}

/// Lists syntax errors, each one leading to its line.
fn syntax_warnings(ui: &mut egui::Ui, document: &Document) -> Option<Action> {
    let issues = &document.analysis.syntax_issues;
    if issues.is_empty() {
        return None;
    }
    let mut action = None;
    let color = ui.visuals().warn_fg_color;
    let title = trf!(
        "{} syntax error(s): results may be incomplete",
        "{} error(es) de sintaxis: los resultados pueden estar incompletos",
        issues.len()
    );
    egui::CollapsingHeader::new(egui::RichText::new(title).color(color))
        .id_salt("syntax_issues")
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(100.0)
                .show(ui, |ui| {
                    for issue in issues {
                        let message = match issue.message.strip_prefix("Missing ") {
                            Some(what) => trf!("Missing {}", "Falta {}", what),
                            None => tr("Syntax error", "Error de sintaxis").to_owned(),
                        };
                        let line = issue.location.start_line;
                        let text = trf!("Line {}: {}", "Línea {}: {}", line, message);
                        if ui.link(text).clicked() {
                            action = Some(Action::Reveal(issue.location));
                        }
                    }
                });
        });
    action
}
