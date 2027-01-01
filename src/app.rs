//! Top-level application state and window layout.

use std::path::PathBuf;

use codeatlas::{
    analyzer::{self, Analysis, Language, SourceLocation},
    graph::{self, CodeGraph, GraphView, petgraph::graph::NodeIndex},
    services::file_loader,
};
use eframe::egui;

use crate::{
    editor::source_view::SourceView,
    ui::{graph_panel, inspector, sidebar, theme, toolbar},
};

/// A request from a panel to navigate elsewhere.
#[derive(Debug, Clone, Copy)]
pub enum Action {
    /// Show these lines in the source panel.
    Reveal(SourceLocation),
    /// Select a node in the graph and show its source.
    Select(NodeIndex),
    /// The selection changed in the graph; follow it in the source.
    FollowSelection,
}

/// A loaded file with its analysis, computed once when the file is opened.
pub struct Document {
    pub path: PathBuf,
    pub source: SourceView,
    pub analysis: Analysis,
    pub graph: CodeGraph,
    pub view: GraphView,
}

impl Document {
    fn open(path: PathBuf) -> Result<Self, String> {
        let fail = |error: &dyn std::error::Error| format!("{}: {error}", path.display());
        let language = Language::from_path(&path)
            .ok_or_else(|| "Unsupported file type. Open a JavaScript or Python file.".to_owned())?;
        let text = file_loader::load(&path).map_err(|e| fail(&e))?;
        let analysis = analyzer::analyze_with_language(&text, language).map_err(|e| fail(&e))?;
        let graph = graph::build(&analysis);
        let view = GraphView::new(&graph);
        let source = SourceView::new(&text, language);
        Ok(Self {
            path,
            source,
            analysis,
            graph,
            view,
        })
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::Reveal(location) => {
                self.source.reveal(location.start_line, location.end_line);
            }
            Action::Select(node) => {
                self.view.selected = Some(node);
                self.perform(Action::FollowSelection);
            }
            Action::FollowSelection => {
                match self.view.selected.and_then(|n| self.graph[n].location) {
                    Some(location) => self.perform(Action::Reveal(location)),
                    None => self.source.clear_highlight(),
                }
            }
        }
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
            .add_filter("JavaScript and Python", &["js", "mjs", "cjs", "py"])
            .add_filter("Python", &["py"])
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

        let action = egui::Panel::bottom("inspector")
            .resizable(true)
            .default_size(220.0)
            .size_range(80.0..=500.0)
            .show(ui, |ui| inspector::show(ui, self.document.as_ref()))
            .inner;

        egui::Panel::left("source")
            .resizable(true)
            .default_size(440.0)
            .size_range(240.0..=900.0)
            .show(ui, |ui| sidebar::show(ui, self.document.as_mut()));

        let graph_action = egui::CentralPanel::default()
            .show(ui, |ui| graph_panel::show(ui, self.document.as_mut()))
            .inner;

        if let Some(document) = &mut self.document
            && let Some(action) = graph_action.or(action)
        {
            document.perform(action);
            // The source panel was already drawn this frame.
            ui.ctx().request_repaint();
        }

        if open_requested {
            self.pick_file();
        }
    }
}
