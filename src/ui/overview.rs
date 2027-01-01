//! Central panel: textual analysis results, until the graph view exists.

use codeatlas::graph::{EdgeKind, NodeCategory, petgraph::visit::EdgeRef};
use eframe::egui;

use crate::app::Document;

pub fn show(ui: &mut egui::Ui, document: Option<&Document>) {
    ui.heading("Functions and relationships");
    let Some(document) = document else {
        ui.weak("Open a JavaScript file to analyze it.");
        return;
    };
    let analysis = &document.analysis;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            if !analysis.syntax_issues.is_empty() {
                let color = ui.visuals().warn_fg_color;
                ui.colored_label(color, "Syntax errors: results may be incomplete.");
                for issue in &analysis.syntax_issues {
                    ui.colored_label(
                        color,
                        format!("Line {}: {}", issue.location.start_line, issue.message),
                    );
                }
                ui.separator();
            }
            let graph = &document.graph;
            if graph.node_count() == 0 {
                ui.weak("No functions or calls found.");
            }
            for index in graph.node_indices() {
                let node = &graph[index];
                if node.category == NodeCategory::External {
                    continue;
                }
                let partial = if node.partial { " (partial)" } else { "" };
                if node.category == NodeCategory::EntryPoint {
                    ui.monospace(&node.name);
                } else {
                    ui.monospace(format!(
                        "{}({}){partial}",
                        node.name,
                        node.parameters.join(", ")
                    ));
                }
                if let Some(location) = node.location {
                    ui.weak(format!(
                        "{}, lines {}–{}",
                        node.category, location.start_line, location.end_line
                    ));
                }
                if !node.returns.is_empty() {
                    ui.weak(format!("returns: {}", node.returns.join("  |  ")));
                }
                // petgraph yields the newest edge first.
                let mut calls: Vec<_> = graph.edges(index).collect();
                calls.reverse();
                for call in calls {
                    let edge = call.weight();
                    let kind = match edge.kind {
                        EdgeKind::Call => "call",
                        EdgeKind::DataFlow => "data",
                        EdgeKind::Return => "return",
                    };
                    let variable = edge
                        .variable
                        .as_ref()
                        .map_or_else(String::new, |name| format!(" `{name}`"));
                    ui.label(format!(
                        "    {kind}{variable} → {}  (line {}, {})",
                        graph[call.target()].name,
                        edge.location.start_line,
                        edge.confidence
                    ));
                }
            }
        });
}
