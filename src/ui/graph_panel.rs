//! Central panel: the interactive graph and analysis warnings.

use eframe::egui;

use crate::app::{Action, Document};

pub fn show(ui: &mut egui::Ui, document: Option<&mut Document>) -> Option<Action> {
    let Some(document) = document else {
        ui.centered_and_justified(|ui| ui.weak("Open a JavaScript or Python file to analyze it."));
        return None;
    };
    let mut action = syntax_warnings(ui, document);
    if document.graph.node_count() == 0 {
        ui.centered_and_justified(|ui| ui.weak("No functions or calls found."));
    } else {
        let response = document.view.show(ui, &document.graph);
        if let Some(node) = response.open {
            action = Some(Action::Open(node));
        } else if response.selection_changed {
            action = Some(Action::FollowSelection);
        }
    }
    action
}

/// Lists syntax errors, each one leading to its line.
fn syntax_warnings(ui: &mut egui::Ui, document: &Document) -> Option<Action> {
    let issues = &document.analysis.syntax_issues;
    if issues.is_empty() {
        return None;
    }
    let mut action = None;
    let color = ui.visuals().warn_fg_color;
    let title = format!(
        "{} syntax error(s): results may be incomplete",
        issues.len()
    );
    egui::CollapsingHeader::new(egui::RichText::new(title).color(color))
        .id_salt("syntax_issues")
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(100.0)
                .show(ui, |ui| {
                    for issue in issues {
                        let text = format!("Line {}: {}", issue.location.start_line, issue.message);
                        if ui.link(text).clicked() {
                            action = Some(Action::Reveal(issue.location));
                        }
                    }
                });
        });
    action
}
