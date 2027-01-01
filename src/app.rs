//! Top-level application state and window layout.

use std::path::PathBuf;

use codeatlas::{
    analyzer::{self, Analysis},
    graph::{self, CodeGraph, GraphView},
    services::file_loader,
};
use eframe::egui;

use crate::ui::{graph_panel, inspector, sidebar, theme, toolbar};

/// A loaded file with its analysis, computed once when the file is opened.
pub struct Document {
    pub path: PathBuf,
    pub lines: Vec<String>,
    pub analysis: Analysis,
    pub graph: CodeGraph,
    pub view: GraphView,
}

impl Document {
    fn open(path: PathBuf) -> Result<Self, String> {
        let fail = |error: &dyn std::error::Error| format!("{}: {error}", path.display());
        let source = file_loader::load(&path).map_err(|e| fail(&e))?;
        let analysis = analyzer::analyze(&source).map_err(|e| fail(&e))?;
        let lines = source.lines().map(str::to_owned).collect();
        let graph = graph::build(&analysis);
        let view = GraphView::new(&graph);
        Ok(Self {
            path,
            lines,
            analysis,
            graph,
            view,
        })
    }
}

#[derive(Default)]
pub struct CodeAtlasApp {
    document: Option<Document>,
    error: Option<String>,
}

impl CodeAtlasApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        Self::default()
    }

    fn pick_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("JavaScript", &["js", "mjs", "cjs"])
            .add_filter("All files", &["*"])
            .pick_file()
        else {
            return;
        };
        match Document::open(path) {
            Ok(document) => {
                self.document = Some(document);
                self.error = None;
            }
            // The previously loaded file stays on screen.
            Err(message) => self.error = Some(message),
        }
    }
}

impl eframe::App for CodeAtlasApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Panel order matters: the central panel takes the remaining space.
        let open_requested = egui::Panel::top("toolbar")
            .show(ui, |ui| {
                toolbar::show(ui, self.document.as_mut(), self.error.as_deref())
            })
            .inner;

        egui::Panel::bottom("inspector")
            .resizable(true)
            .default_size(160.0)
            .size_range(80.0..=400.0)
            .show(ui, inspector::show);

        egui::Panel::left("source")
            .resizable(true)
            .default_size(480.0)
            .size_range(240.0..=900.0)
            .show(ui, |ui| sidebar::show(ui, self.document.as_ref()));

        egui::CentralPanel::default().show(ui, |ui| graph_panel::show(ui, self.document.as_mut()));

        if open_requested {
            self.pick_file();
        }
    }
}
