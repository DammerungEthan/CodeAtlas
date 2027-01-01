//! Central panel: textual analysis results, until the graph view exists.

use eframe::egui;

use crate::app::Document;

pub fn show(ui: &mut egui::Ui, document: Option<&Document>) {
    ui.heading("Functions");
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
            if analysis.functions.is_empty() {
                ui.weak("No functions found.");
            }
            for function in &analysis.functions {
                let partial = if function.partial { " (partial)" } else { "" };
                ui.monospace(format!(
                    "{}({}){partial}",
                    function.name,
                    function.parameters.join(", ")
                ));
                ui.weak(format!(
                    "{}, lines {}–{}",
                    function.kind, function.location.start_line, function.location.end_line
                ));
            }
        });
}
