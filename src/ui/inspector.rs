//! Bottom panel: details of the selected node.

use codeatlas::graph::{
    EdgeKind, Lens, NodeCategory, Reached, Start, edge_color, impact,
    petgraph::{Direction, graph::NodeIndex, visit::EdgeRef},
};
use codeatlas::{analyzer::SourceLocation, i18n::tr, models::Reason, trf};
use eframe::egui;

use super::{ask, zoom};
use crate::app::{Action, Document};

pub fn show(ui: &mut egui::Ui, mut document: Option<&mut Document>) -> Option<Action> {
    if let Some(document) = document.as_deref_mut() {
        ask::update(document);
        if document.view.selected.is_none() {
            let mut action = None;
            ui.horizontal(|ui| {
                ui.heading(tr("Inspector", "Inspector"));
                ask::tour_button(ui, document);
                zoom::buttons(ui, &mut document.zoom.inspector);
            });
            zoom::apply(ui, document.zoom.inspector);
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    if document.tour.is_some() {
                        ask::tour(ui, document, &mut action);
                        return;
                    }
                    ui.weak(tr(
                        "Select a node to see its details. Double click it to open its page.",
                        "Selecciona un nodo para ver sus detalles. Con doble clic se abre su página.",
                    ));
                });
            return action;
        }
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
    let mut lens = document.view.lens.clone();
    let info = document.graph[node].clone();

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
        let by_impact = lens == Lens::Impact;
        let button = egui::Button::new(tr("Impact", "Impacto")).selected(by_impact);
        let hint = tr(
            "What can reach this through calls, directly or indirectly",
            "Qué puede llegar hasta aquí mediante llamadas, directa o indirectamente",
        );
        if ui.add(button).on_hover_text(hint).clicked() {
            lens = if by_impact {
                Lens::Neighbors
            } else {
                Lens::Impact
            };
        }
        let on_path = matches!(lens, Lens::Path(_));
        let button = egui::Button::new(tr("Path from here", "Camino desde aquí")).selected(on_path);
        let hint = tr(
            "Then click another function to see how this one reaches it",
            "Después haz clic en otra función para ver cómo esta llega hasta ella",
        );
        if ui.add(button).on_hover_text(hint).clicked() {
            lens = if on_path {
                Lens::Neighbors
            } else {
                Lens::Path(node)
            };
        }
        if matches!(lens, Lens::Value(_))
            && ui.button(tr("Stop following", "Dejar de seguir")).clicked()
        {
            lens = Lens::Neighbors;
        }
        ask::tour_button(ui, document);
        zoom::buttons(ui, &mut factor);
    });
    zoom::apply(ui, factor);

    let mut start = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        // A new selection starts scrolled to the top.
        .id_salt(node)
        .show(ui, |ui| {
            if document.tour.is_some() {
                ask::tour(ui, document, &mut action);
                ui.separator();
            }
            if info.category == NodeCategory::External {
                ui.weak(tr(
                    "Not resolved to a function in this file.",
                    "No corresponde a ninguna función de este archivo.",
                ));
            }
            match lens {
                Lens::Impact => callers(ui, document, node, &mut action),
                Lens::Path(_) | Lens::Value(_) => ask::answer(ui, document, &mut action),
                Lens::Neighbors => ui.columns(3, |columns| {
                    signature(
                        &mut columns[0],
                        document,
                        node,
                        &mut action,
                        Some(&mut start),
                    );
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
                }),
            }
        });
    if let Some(start) = start {
        lens = Lens::Value(start);
    }
    document.zoom.inspector = factor;
    if document.view.lens != lens {
        document.view.lens = lens;
        // The graph is drawn after this panel, but the text is not.
        ui.ctx().request_repaint();
    }
    ask::update(document);
    action
}

/// Everything that can reach the node, nearest first.
fn callers(ui: &mut egui::Ui, document: &Document, node: NodeIndex, action: &mut Option<Action>) {
    let found = impact(&document.graph, node);
    if found.certain.is_empty() && found.uncertain.is_empty() {
        ui.weak(tr(
            "No caller found in what was analyzed.",
            "No se encontró quién lo llame en lo analizado.",
        ));
        return;
    }
    ui.columns(2, |columns| {
        group(
            &mut columns[0],
            document,
            tr("Reach it", "Llegan hasta aquí"),
            &found.certain,
            action,
        );
        group(
            &mut columns[1],
            document,
            tr(
                "May reach it (through an unresolved or partial call)",
                "Podrían llegar (por una llamada parcial o sin resolver)",
            ),
            &found.uncertain,
            action,
        );
    });
}

fn group(
    ui: &mut egui::Ui,
    document: &Document,
    title: &str,
    reached: &[Reached],
    action: &mut Option<Action>,
) {
    ui.strong(format!("{title}: {}", reached.len()));
    if reached.is_empty() {
        ui.weak(tr("none", "ninguno"));
    }
    for at in reached.chunk_by(|a, b| a.distance == b.distance) {
        let distance = at[0].distance;
        ui.horizontal_wrapped(|ui| {
            ui.weak(if distance == 1 {
                tr("direct:", "directas:").to_owned()
            } else {
                trf!("{} calls away:", "a {} llamadas:", distance)
            });
            for reached in at {
                if ui.link(&document.graph[reached.node].name).clicked() {
                    *action = Some(Action::Select(reached.node));
                }
            }
        });
    }
}

/// Why a relationship is not resolved, with a link to the line that shows it.
fn explain(ui: &mut egui::Ui, reason: Reason, action: &mut Option<Action>) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        ui.weak(format!("↳ {}", reason.why));
        if let Some(line) = reason.line
            && line_link(ui, line)
        {
            *action = Some(Action::Reveal(SourceLocation {
                start_line: line,
                start_column: 1,
                end_line: line,
                end_column: 1,
            }));
        }
    });
}

/// Parameters and returned expressions.
pub(super) fn signature(
    ui: &mut egui::Ui,
    document: &Document,
    node: NodeIndex,
    action: &mut Option<Action>,
    // Where to note a value to follow; pages do not offer it.
    mut follow: Option<&mut Option<Start>>,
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
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("{}: {uses}", parameter.name));
            if let Some(follow) = follow.as_deref_mut()
                && follow_button(ui)
            {
                *follow = Some(Start::Parameter {
                    function: node.index(),
                    name: parameter.name.clone(),
                });
            }
        });
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.strong(tr("Returns", "Devuelve"));
        if let Some(follow) = follow
            && !function.returns.is_empty()
            && follow_button(ui)
        {
            *follow = Some(Start::Result {
                function: node.index(),
            });
        }
    });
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
            if let Some(reason) = weight.reason {
                explain(ui, reason, action);
            }
        }
        ui.add_space(6.0);
    }
}

fn follow_button(ui: &mut egui::Ui) -> bool {
    ui.small_button(tr("follow", "seguir"))
        .on_hover_text(tr(
            "Light up where this value travels",
            "Ilumina por dónde viaja este valor",
        ))
        .clicked()
}

fn line_link(ui: &mut egui::Ui, line: usize) -> bool {
    ui.small_button(format!("L{line}"))
        .on_hover_text(tr("Go to source", "Ir al código"))
        .clicked()
}
