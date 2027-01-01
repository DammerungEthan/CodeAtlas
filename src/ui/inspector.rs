//! Bottom panel: details of the selected node.

use codeatlas::graph::{
    EdgeKind, NodeCategory, edge_color,
    petgraph::{Direction, graph::NodeIndex, visit::EdgeRef},
};
use codeatlas::{i18n::tr, trf};
use eframe::egui;

use super::zoom;
use crate::app::{Action, Document};

pub fn show(ui: &mut egui::Ui, mut document: Option<&mut Document>) -> Option<Action> {
    if let Some(document) = document.as_deref_mut()
        && document.view.selected.is_none()
    {
        ui.horizontal(|ui| {
            ui.heading(tr("Inspector", "Inspector"));
            zoom::buttons(ui, &mut document.zoom.inspector);
        });
        zoom::apply(ui, document.zoom.inspector);
        ui.weak(tr(
            "Select a node to see its details. Double click it to open its page.",
            "Selecciona un nodo para ver sus detalles. Con doble clic se abre su página.",
        ));
        ui.take_available_space();
        return None;
    }
    let Some((document, node)) = document.and_then(|d| d.view.selected.map(|node| (d, node)))
    else {
        ui.heading(tr("Inspector", "Inspector"));
        ui.weak(tr(
            "Select a node to see its details. Double click it to open its page.",
            "Selecciona un nodo para ver sus detalles. Con doble clic se abre su página.",
        ));
        ui.take_available_space();
        return None;
    };
    let mut action = None;
    let mut factor = document.zoom.inspector;
    let info = &document.graph[node];

    ui.horizontal(|ui| {
        ui.heading(&info.name);
        ui.weak(info.category.to_string());
        if info.partial {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr("partial: syntax errors", "parcial: errores de sintaxis"),
            );
        }
        if let Some(location) = info.location {
            let (start, end) = (location.start_line, location.end_line);
            let text = trf!("lines {}–{}", "líneas {}–{}", start, end);
            if ui
                .link(text)
                .on_hover_text(tr("Go to source", "Ir al código"))
                .clicked()
            {
                action = Some(Action::Reveal(location));
            }
        }
        zoom::buttons(ui, &mut factor);
    });
    zoom::apply(ui, factor);

    egui::ScrollArea::vertical()
        .auto_shrink(false)
        // A new selection starts scrolled to the top.
        .id_salt(node)
        .show(ui, |ui| {
            if info.category == NodeCategory::External {
                ui.weak(tr(
                    "Not resolved to a function in this file.",
                    "No corresponde a ninguna función de este archivo.",
                ));
            }
            ui.columns(3, |columns| {
                signature(&mut columns[0], document, node, &mut action);
                relations(
                    &mut columns[1],
                    document,
                    node,
                    Direction::Incoming,
                    &mut action,
                );
                relations(
                    &mut columns[2],
                    document,
                    node,
                    Direction::Outgoing,
                    &mut action,
                );
            });
        });
    document.zoom.inspector = factor;
    action
}

/// Parameters and returned expressions.
pub(super) fn signature(
    ui: &mut egui::Ui,
    document: &Document,
    node: NodeIndex,
    action: &mut Option<Action>,
) {
    // Function nodes share their index with the analysis.
    let Some(function) = document.analysis.functions.get(node.index()) else {
        return;
    };
    ui.strong(tr("Parameters", "Parámetros"));
    if function.parameters.is_empty() {
        ui.weak(tr("none", "ninguno"));
    } else {
        ui.monospace(function.parameters.join(", "));
    }
    for parameter in &function.parameter_uses {
        let uses = if parameter.lines.is_empty() {
            tr("not used", "sin usar").to_owned()
        } else {
            let lines: Vec<_> = parameter.lines.iter().map(ToString::to_string).collect();
            trf!("used on line {}", "usado en la línea {}", lines.join(", "))
        };
        ui.weak(format!("{}: {uses}", parameter.name));
    }

    ui.add_space(6.0);
    ui.strong(tr("Returns", "Devuelve"));
    if function.returns.is_empty() {
        ui.weak(tr("no returned value", "no devuelve ningún valor"));
    }
    for returned in &function.returns {
        ui.horizontal_wrapped(|ui| {
            if line_link(ui, returned.location.start_line) {
                *action = Some(Action::Reveal(returned.location));
            }
            ui.monospace(&returned.summary);
        });
    }
}

/// Edges entering or leaving the node, grouped by kind.
pub(super) fn relations(
    ui: &mut egui::Ui,
    document: &Document,
    node: NodeIndex,
    direction: Direction,
    action: &mut Option<Action>,
) {
    let incoming = direction == Direction::Incoming;
    let titles = if incoming {
        [
            tr("Incoming calls", "Llamadas entrantes"),
            tr("Incoming data", "Datos entrantes"),
            tr("Returned to this node", "Devuelto a este nodo"),
        ]
    } else {
        [
            tr("Outgoing calls", "Llamadas salientes"),
            tr("Outgoing data", "Datos salientes"),
            tr("Returns to callers", "Devuelve a quien llama"),
        ]
    };
    let kinds = [EdgeKind::Call, EdgeKind::DataFlow, EdgeKind::Return];
    for (kind, title) in kinds.into_iter().zip(titles) {
        let mut edges: Vec<_> = document
            .graph
            .edges_directed(node, direction)
            .filter(|e| e.weight().kind == kind)
            .collect();
        edges.sort_by_key(|e| {
            let location = e.weight().location;
            (location.start_line, location.start_column)
        });

        ui.colored_label(edge_color(kind, ui.visuals().dark_mode), title);
        if edges.is_empty() {
            ui.weak(tr("none", "ninguno"));
        }
        for edge in edges {
            let other = if incoming {
                edge.source()
            } else {
                edge.target()
            };
            let weight = edge.weight();
            ui.horizontal_wrapped(|ui| {
                if line_link(ui, weight.location.start_line) {
                    *action = Some(Action::Reveal(weight.location));
                }
                if ui.link(&document.graph[other].name).clicked() {
                    *action = Some(Action::Select(other));
                }
                if let Some(variable) = &weight.variable {
                    ui.monospace(variable);
                }
                ui.weak(weight.confidence.to_string());
            });
        }
        ui.add_space(6.0);
    }
}

fn line_link(ui: &mut egui::Ui, line: usize) -> bool {
    ui.small_button(format!("L{line}"))
        .on_hover_text(tr("Go to source", "Ir al código"))
        .clicked()
}
