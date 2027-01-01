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
    ui::{function_view, graph_panel, inspector, sidebar, theme, toolbar},
};

/// How the analysis is presented.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ViewMode {
    /// Layered graph beside the source.
    #[default]
    Flat,
    /// The same graph in perspective.
    Space,
    /// One page per function.
    Functions,
}

/// A request from a panel to navigate elsewhere.
#[derive(Debug, Clone, Copy)]
pub enum Action {
    /// Show these lines in the source panel.
    Reveal(SourceLocation),
    /// Select a node in the graph and show its source.
    Select(NodeIndex),
    /// The selection changed in the graph; follow it in the source.
    FollowSelection,
    /// Show the page of one function.
    Open(NodeIndex),
    /// Show the gallery of all functions.
    Overview,
    SetMode(ViewMode),
}

/// A loaded file with its analysis, computed once when the file is opened.
pub struct Document {
    pub path: PathBuf,
    pub source: SourceView,
    pub analysis: Analysis,
    pub graph: CodeGraph,
    pub view: GraphView,
    pub mode: ViewMode,
    /// Filter of the function list.
    pub search: String,
}

impl Document {
    pub(crate) fn open(path: PathBuf) -> Result<Self, String> {
        let fail = |error: &dyn std::error::Error| format!("{}: {error}", path.display());
        let language = Language::from_path(&path);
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
            mode: ViewMode::default(),
            search: String::new(),
        })
    }

    pub(crate) fn perform(&mut self, action: Action) {
        match action {
            Action::Reveal(location) => {
                // A function page only shows its own lines.
                let inside = self
                    .view
                    .selected
                    .and_then(|n| self.graph[n].location)
                    .is_some_and(|own| {
                        own.start_line <= location.start_line && location.end_line <= own.end_line
                    });
                if self.mode == ViewMode::Functions && !inside {
                    self.set_mode(ViewMode::Flat);
                }
                self.source.reveal(location.start_line, location.end_line);
            }
            Action::Select(node) => {
                if self.mode == ViewMode::Functions {
                    self.perform(Action::Open(node));
                } else {
                    self.view.selected = Some(node);
                    self.follow_selection();
                }
            }
            Action::FollowSelection => self.follow_selection(),
            Action::Open(node) => {
                self.set_mode(ViewMode::Functions);
                self.view.selected = Some(node);
                self.source.clear_highlight();
            }
            Action::Overview => {
                self.view.selected = None;
                self.source.clear_highlight();
            }
            Action::SetMode(mode) => {
                self.set_mode(mode);
                if mode != ViewMode::Functions {
                    self.follow_selection();
                }
            }
        }
    }

    fn set_mode(&mut self, mode: ViewMode) {
        self.mode = mode;
        self.view.three_d = mode == ViewMode::Space;
    }

    /// Brings the selected node's source into view.
    fn follow_selection(&mut self) {
        match self.view.selected.and_then(|n| self.graph[n].location) {
            Some(at) => self.source.reveal(at.start_line, at.end_line),
            None => self.source.clear_highlight(),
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
        let toolbar = egui::Panel::top("toolbar")
            .show(ui, |ui| {
                toolbar::show(ui, self.document.as_mut(), self.error.as_deref())
            })
            .inner;

        let action = match &mut self.document {
            Some(document) if document.mode == ViewMode::Functions => {
                functions_layout(ui, document)
            }
            _ => graph_layout(ui, self.document.as_mut()),
        };

        if let Some(document) = &mut self.document
            && let Some(action) = toolbar.action.or(action)
        {
            document.perform(action);
            // Panels drawn earlier in this frame are now out of date.
            ui.ctx().request_repaint();
        }

        if toolbar.open_requested {
            self.pick_file();
        }
    }
}

fn functions_layout(ui: &mut egui::Ui, document: &mut Document) -> Option<Action> {
    let from_list = egui::Panel::left("functions")
        .resizable(true)
        .default_size(250.0)
        .size_range(180.0..=450.0)
        .show(ui, |ui| function_view::list(ui, document))
        .inner;
    let from_page = egui::CentralPanel::default()
        .show(ui, |ui| function_view::show(ui, document))
        .inner;
    from_page.or(from_list)
}

fn graph_layout(ui: &mut egui::Ui, mut document: Option<&mut Document>) -> Option<Action> {
    let from_inspector = egui::Panel::bottom("inspector")
        .resizable(true)
        .default_size(220.0)
        .size_range(80.0..=500.0)
        .show(ui, |ui| inspector::show(ui, document.as_deref()))
        .inner;

    egui::Panel::left("source")
        .resizable(true)
        .default_size(440.0)
        .size_range(240.0..=900.0)
        .show(ui, |ui| sidebar::show(ui, document.as_deref_mut()));

    let from_graph = egui::CentralPanel::default()
        .show(ui, |ui| graph_panel::show(ui, document))
        .inner;
    from_graph.or(from_inspector)
}
