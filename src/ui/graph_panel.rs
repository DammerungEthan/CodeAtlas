//! Central panel: the interactive graph and analysis warnings.

use eframe::egui;

use crate::app::Document;

pub fn show(ui: &mut egui::Ui, document: Option<&mut Document>) {
    let Some(document) = document else {
        ui.centered_and_justified(|ui| ui.weak("Open a JavaScript file to analyze it."));
        return;
    };
    if let Some(first) = document.analysis.syntax_issues.first() {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!(
                "{} syntax error(s), first on line {}: results may be incomplete.",
                document.analysis.syntax_issues.len(),
                first.location.start_line
            ),
        );
    }
    if document.graph.node_count() == 0 {
        ui.centered_and_justified(|ui| ui.weak("No functions or calls found."));
        return;
    }
    document.view.show(ui, &document.graph);
}
