//! What is shown before any file is open.

use std::path::{Path, PathBuf};

use codeatlas::i18n::tr;
use eframe::egui::{self, RichText};

#[derive(Default)]
pub struct Response {
    pub open_requested: bool,
    pub recent: Option<PathBuf>,
}

pub fn show(ui: &mut egui::Ui, recent: &[PathBuf]) -> Response {
    let mut response = Response::default();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.18).max(16.0));
                ui.label(RichText::new("CodeAtlas").size(34.0).strong());
                ui.label(
                    RichText::new(tr(
                        "Open a file. See how it works.",
                        "Abre un archivo. Mira cómo funciona.",
                    ))
                    .size(16.0)
                    .weak(),
                );
                ui.add_space(18.0);
                let open = primary_button(ui, tr("Open file…", "Abrir archivo…"));
                response.open_requested = open.clicked();
                ui.add_space(8.0);
                ui.weak(tr(
                    "or drop a JavaScript, Python or C++ file on the window",
                    "o suelta un archivo JavaScript, Python o C++ en la ventana",
                ));
                if !recent.is_empty() {
                    ui.add_space(26.0);
                    ui.strong(tr("Recent", "Recientes"));
                    ui.add_space(4.0);
                    for path in recent {
                        if recent_entry(ui, path).clicked() {
                            response.recent = Some(path.clone());
                        }
                    }
                }
            });
        });
    response
}

/// A button filled with the accent color, for the main thing to do.
pub fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let fill = ui.visuals().selection.bg_fill;
    let text = RichText::new(text).color(egui::Color32::WHITE);
    ui.add(egui::Button::new(text).fill(fill))
}

/// The name of a recent file; the whole path on hover.
pub fn recent_entry(ui: &mut egui::Ui, path: &Path) -> egui::Response {
    let name = path.file_name().unwrap_or(path.as_os_str());
    ui.link(name.to_string_lossy())
        .on_hover_text(path.display().to_string())
}
