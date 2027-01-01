//! The settings window.

use codeatlas::i18n::{Locale, tr};
use codeatlas::{
    graph::{EdgeKind, edge_color},
    services::settings::{SCALE_RANGE, Settings, StartView},
};
use eframe::egui;

const SCALE_STEP: f32 = 0.1;

/// Draws the window while `open`. Returns whether a setting changed.
pub fn show(ctx: &egui::Context, open: &mut bool, settings: &mut Settings) -> bool {
    let before = *settings;
    egui::Window::new(tr("Settings", "Ajustes"))
        .id(egui::Id::unique("settings_window"))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.strong(tr("Interface", "Interfaz"));
            ui.horizontal(|ui| {
                ui.label(tr("Size", "Tamaño"));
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
            ui.horizontal(|ui| {
                ui.label(tr("Language", "Idioma"));
                // Each language is named in itself, to be found from any other.
                for (locale, name) in [(Locale::English, "English"), (Locale::Spanish, "Español")]
                {
                    ui.selectable_value(&mut settings.language, locale, name);
                }
            });
            ui.checkbox(&mut settings.light, tr("Light theme", "Tema claro"));
            ui.checkbox(
                &mut settings.floor,
                tr("Grid under the 3D graph", "Cuadrícula bajo el grafo 3D"),
            );
            ui.checkbox(
                &mut settings.watch_file,
                tr(
                    "Notice changes to the open file",
                    "Avisar si cambia el archivo abierto",
                ),
            );

            ui.separator();
            let dark = ui.visuals().dark_mode;
            ui.strong(tr("When a file is opened", "Al abrir un archivo"));
            ui.horizontal(|ui| {
                ui.label(tr("View", "Vista"));
                for (view, text) in [
                    (StartView::Flat, tr("2D graph", "Grafo 2D")),
                    (StartView::Space, tr("3D graph", "Grafo 3D")),
                    (StartView::Functions, tr("Functions", "Funciones")),
                ] {
                    ui.selectable_value(&mut settings.start_view, view, text);
                }
            });
            for (value, text, kind) in [
                (
                    &mut settings.calls,
                    tr("Show calls", "Mostrar llamadas"),
                    EdgeKind::Call,
                ),
                (
                    &mut settings.data_flow,
                    tr("Show data flow", "Mostrar flujo de datos"),
                    EdgeKind::DataFlow,
                ),
                (
                    &mut settings.returns,
                    tr("Show returns", "Mostrar retornos"),
                    EdgeKind::Return,
                ),
            ] {
                ui.checkbox(
                    value,
                    egui::RichText::new(text).color(edge_color(kind, dark)),
                );
            }
            ui.checkbox(
                &mut settings.external,
                tr("Show external calls", "Mostrar llamadas externas"),
            );

            ui.separator();
            if ui
                .button(tr("Restore defaults", "Restablecer valores"))
                .clicked()
            {
                *settings = Settings::default();
            }
        });
    *settings != before
}
