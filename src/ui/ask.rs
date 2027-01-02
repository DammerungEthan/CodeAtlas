//! The questions asked from the inspector: path, followed value and reading
//! order.

use codeatlas::graph::{
    CodeGraph, Journey, Lens, Path, Start, Step, StepKind, follow, path,
    petgraph::graph::NodeIndex, reading_order,
};
use codeatlas::{analyzer::SourceLocation, i18n::tr, trf};
use eframe::egui;

use crate::app::{Action, Document};

/// The answer on screen, kept until the question changes.
pub struct Answer {
    lens: Lens,
    to: Option<NodeIndex>,
    found: Found,
}

enum Found {
    /// The way there or, when there is none, the way back.
    Path {
        path: Option<Path>,
        backwards: bool,
    },
    Value(Journey),
}

/// A walk through the functions of the file.
pub struct Tour {
    order: Vec<NodeIndex>,
    at: usize,
    callers_first: bool,
}

impl Tour {
    fn new(graph: &CodeGraph, callers_first: bool) -> Self {
        Self {
            order: reading_order(graph, callers_first),
            at: 0,
            callers_first,
        }
    }
}

/// Computes what the current question asks, and what to highlight for it.
pub fn update(document: &mut Document) {
    let lens = document.view.lens.clone();
    let selected = document.view.selected;
    // The highlight belongs to a selection; clearing it ends the question.
    if selected.is_none() && matches!(lens, Lens::Path(_) | Lens::Value(_)) {
        document.view.lens = Lens::Neighbors;
        document.answer = None;
        document.view.trail = None;
        return;
    }
    // A followed value does not depend on what is selected afterwards.
    let to = match lens {
        Lens::Path(_) => selected,
        _ => None,
    };
    if document
        .answer
        .as_ref()
        .is_some_and(|a| a.lens == lens && a.to == to)
    {
        return;
    }
    let graph = &document.graph;
    let found = match &lens {
        Lens::Path(from) => to.filter(|to| to != from).map(|to| {
            let forward = path(graph, *from, to);
            let backwards = forward.is_none();
            let path = forward.or_else(|| path(graph, to, *from));
            Found::Path { path, backwards }
        }),
        Lens::Value(start) => Some(Found::Value(follow(&document.analysis, graph, start))),
        Lens::Neighbors | Lens::Impact => None,
    };
    document.view.trail = match &found {
        Some(Found::Path { path: Some(p), .. }) => Some(p.trail(graph)),
        Some(Found::Value(journey)) => Some(journey.trail.clone()),
        _ => None,
    };
    document.answer = found.map(|found| Answer { lens, to, found });
}

/// The "Reading order" button.
pub fn tour_button(ui: &mut egui::Ui, document: &mut Document) {
    let button = egui::Button::new(tr("Reading order", "Orden de lectura"))
        .selected(document.tour.is_some());
    let hint = tr(
        "A guided tour of the functions, following the calls",
        "Un recorrido guiado por las funciones siguiendo las llamadas",
    );
    if ui.add(button).on_hover_text(hint).clicked() {
        document.tour = match document.tour {
            Some(_) => None,
            None => Some(Tour::new(&document.graph, false)),
        };
    }
}

/// The tour: where it is, how to move and the whole list.
pub fn tour(ui: &mut egui::Ui, document: &mut Document, action: &mut Option<Action>) {
    let Some(tour) = &mut document.tour else {
        return;
    };
    let count = tour.order.len();
    if count == 0 {
        ui.weak(tr("No functions to read.", "No hay funciones que leer."));
        return;
    }
    let mut go = None;
    let mut callers_first = tour.callers_first;
    ui.horizontal_wrapped(|ui| {
        let previous = egui::Button::new(tr("Previous", "Anterior"));
        if ui.add_enabled(tour.at > 0, previous).clicked() {
            go = Some(tour.at - 1);
        }
        ui.label(format!("{} / {count}", tour.at + 1));
        let next = egui::Button::new(tr("Next", "Siguiente"));
        if ui.add_enabled(tour.at + 1 < count, next).clicked() {
            go = Some(tour.at + 1);
        }
        ui.separator();
        ui.selectable_value(
            &mut callers_first,
            false,
            tr("Leaves first", "Primero las hojas"),
        );
        ui.selectable_value(
            &mut callers_first,
            true,
            tr("Callers first", "Primero quien llama"),
        );
    });
    if callers_first != tour.callers_first {
        *tour = Tour::new(&document.graph, callers_first);
        go = Some(0);
    }
    ui.horizontal_wrapped(|ui| {
        for (index, &node) in tour.order.iter().enumerate() {
            let text = format!("{}. {}", index + 1, document.graph[node].name);
            if ui.selectable_label(index == tour.at, text).clicked() {
                go = Some(index);
            }
        }
    });
    if let Some(index) = go {
        tour.at = index;
        *action = Some(Action::Select(tour.order[index]));
    }
}

/// The answer about a path or a followed value.
pub fn answer(ui: &mut egui::Ui, document: &Document, action: &mut Option<Action>) {
    let name = |node: NodeIndex| document.graph[node].name.as_str();
    match &document.view.lens {
        Lens::Path(from) => {
            let from = *from;
            let Some(Answer {
                to: Some(to),
                found: Found::Path { path, backwards },
                ..
            }) = &document.answer
            else {
                ui.label(trf!(
                    "Click another function to see how {} reaches it.",
                    "Haz clic en otra función para ver cómo {} llega hasta ella.",
                    name(from)
                ));
                return;
            };
            let (start, end) = if *backwards { (*to, from) } else { (from, *to) };
            let Some(path) = path else {
                ui.label(trf!(
                    "No calls lead from {} to {}, or back.",
                    "Ninguna llamada lleva de {} a {}, ni al revés.",
                    name(from),
                    name(*to)
                ));
                return;
            };
            if *backwards {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    trf!(
                        "{} does not reach {}; this is the way back.",
                        "{} no llega a {}; este es el camino inverso.",
                        name(from),
                        name(*to)
                    ),
                );
            }
            ui.strong(format!("{} → {}", name(start), name(end)));
            if !path.certain {
                ui.weak(tr(
                    "Goes through a call that is not resolved.",
                    "Pasa por una llamada parcial o sin resolver.",
                ));
            }
            for &call in &path.calls {
                let (Some((caller, callee)), Some(edge)) = (
                    document.graph.edge_endpoints(call),
                    document.graph.edge_weight(call),
                ) else {
                    continue;
                };
                ui.horizontal_wrapped(|ui| {
                    line(ui, edge.location, action);
                    node_link(ui, document, caller, action);
                    ui.label("→");
                    node_link(ui, document, callee, action);
                    ui.weak(edge.confidence.to_string());
                    if let Some(reason) = edge.reason {
                        ui.weak(format!("· {}", reason.why));
                    }
                });
            }
        }
        Lens::Value(start) => {
            let title = match start {
                Start::Parameter { function, name } => trf!(
                    "Following the parameter {} of {}",
                    "Siguiendo el parámetro {} de {}",
                    name,
                    document.analysis.functions[*function].name
                ),
                Start::Result { function } => trf!(
                    "Following the result of {}",
                    "Siguiendo el resultado de {}",
                    document.analysis.functions[*function].name
                ),
            };
            ui.strong(title);
            let Some(Answer {
                found: Found::Value(journey),
                ..
            }) = &document.answer
            else {
                return;
            };
            if journey.steps.is_empty() {
                ui.weak(tr(
                    "It was not seen passed on or used by a caller.",
                    "No se vio que se pase a otra función ni que lo use quien llama.",
                ));
            }
            for step in &journey.steps {
                ui.horizontal_wrapped(|ui| value_step(ui, document, step, action));
            }
        }
        Lens::Neighbors | Lens::Impact => {}
    }
}

fn value_step(ui: &mut egui::Ui, document: &Document, step: &Step, action: &mut Option<Action>) {
    line(ui, step.location, action);
    node_link(ui, document, step.from, action);
    match step.kind {
        StepKind::Into => {
            ui.label("→");
            node_link(ui, document, step.to, action);
            if let Some(parameter) = &step.parameter {
                ui.weak(tr("as", "como"));
                ui.monospace(parameter);
            }
        }
        StepKind::Back => {
            ui.label(tr("returns to", "vuelve a"));
            node_link(ui, document, step.to, action);
        }
        StepKind::Lost => {
            ui.label("→");
            node_link(ui, document, step.to, action);
            ui.weak(tr("not followed further", "no se sigue más allá"));
        }
    }
    ui.weak(step.confidence.to_string());
}

fn line(ui: &mut egui::Ui, location: SourceLocation, action: &mut Option<Action>) {
    if ui
        .small_button(format!("L{}", location.start_line))
        .on_hover_text(tr("Go to source", "Ir al código"))
        .clicked()
    {
        *action = Some(Action::Reveal(location));
    }
}

fn node_link(ui: &mut egui::Ui, document: &Document, node: NodeIndex, action: &mut Option<Action>) {
    if ui.link(&document.graph[node].name).clicked() {
        *action = Some(Action::Select(node));
    }
}
