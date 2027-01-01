//! The settings window.

use codeatlas::{
    graph::{EdgeKind, edge_color},
    services::settings::{SCALE_RANGE, Settings, StartView},
};
use eframe::egui;

const SCALE_STEP: f32 = 0.1;

/// Draws the window while `open`. Returns whether a setting changed.
pub fn show(ctx: &egui::Context, open: &mut bool, settings: &mut Settings) -> bool {
    let before = *settings;
    egui::Window::new("Settings")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.strong("Interface");
            ui.horizontal(|ui| {
                ui.label("Size");
                let scale = &mut settings.interface_scale;
                let mut step = 0.0;
                if ui.button("-").clicked() {
                    step = -SCALE_STEP;
                }
                ui.label(format!("{:.0}%", *scale * 100.0));
                if ui.button("+").clicked() {
                    step = SCALE_STEP;
                }
                if step != 0.0 {
                    // Rounded so repeated steps do not drift.
                    let next = ((*scale + step) * 10.0).round() / 10.0;
                    *scale = next.clamp(SCALE_RANGE.0, SCALE_RANGE.1);
                }
            });
            ui.checkbox(&mut settings.light, "Light theme");
            ui.checkbox(&mut settings.floor, "Grid under the 3D graph");
            ui.checkbox(&mut settings.watch_file, "Notice changes to the open file");

            ui.separator();
            let dark = ui.visuals().dark_mode;
            ui.strong("When a file is opened");
            ui.horizontal(|ui| {
                ui.label("View");
                for (view, text) in [
                    (StartView::Flat, "2D graph"),
                    (StartView::Space, "3D graph"),
                    (StartView::Functions, "Functions"),
                ] {
                    ui.selectable_value(&mut settings.start_view, view, text);
                }
            });
            for (value, text, kind) in [
                (&mut settings.calls, "Show calls", EdgeKind::Call),
                (
                    &mut settings.data_flow,
                    "Show data flow",
                    EdgeKind::DataFlow,
                ),
                (&mut settings.returns, "Show returns", EdgeKind::Return),
            ] {
                ui.checkbox(
                    value,
                    egui::RichText::new(text).color(edge_color(kind, dark)),
                );
            }
            ui.checkbox(&mut settings.external, "Show external calls");

            ui.separator();
            if ui.button("Restore defaults").clicked() {
                *settings = Settings::default();
            }
        });
    *settings != before
}
