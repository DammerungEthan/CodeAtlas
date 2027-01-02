//! The window that says what this program is.

use codeatlas::{i18n::tr, trf};
use eframe::egui;

const REPOSITORY: &str = "https://github.com/DammerungEthan/CodeAtlas";

pub fn show(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new(tr("About", "Acerca de"))
        .id(egui::Id::unique("about_window"))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.heading("CodeAtlas");
            let version = env!("CARGO_PKG_VERSION");
            ui.weak(trf!("Version {}", "Versión {}", version));
            ui.add_space(6.0);
            ui.label(tr(
                "Shows how the functions of a JavaScript, Python or C++ file fit together.",
                "Muestra cómo se relacionan las funciones de un archivo JavaScript, Python o C++.",
            ));
            ui.label(tr(
                "The analysis is static: your code is never executed and never leaves your computer.",
                "El análisis es estático: tu código nunca se ejecuta ni sale de tu equipo.",
            ));
            ui.separator();
            ui.label("© 2026-2027 DammerungEthan, daysunars");
            ui.label(tr("License: Apache 2.0", "Licencia: Apache 2.0"));
            ui.label(tr(
                "Built with Rust, egui, Tree-sitter, petgraph and syntect.",
                "Hecho con Rust, egui, Tree-sitter, petgraph y syntect.",
            ));
            let guide = format!(
                "{REPOSITORY}/blob/main/docs/{}",
                tr("GUIDE.md", "GUIDE.es.md")
            );
            ui.hyperlink_to(
                tr(
                    "How it works and how to read it",
                    "Cómo funciona y cómo interpretarlo",
                ),
                &guide,
            )
            .on_hover_text(&guide);
            ui.hyperlink_to(tr("Source code", "Código fuente"), REPOSITORY)
                .on_hover_text(REPOSITORY);
        });
}
