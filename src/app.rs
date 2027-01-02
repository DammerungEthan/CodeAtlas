//! Top-level application state and window layout.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use codeatlas::{
    analyzer::{self, Analysis, Language, SourceLocation},
    graph::{
        self, CodeGraph, GraphStyle, GraphView, NodeCategory, ViewPreset,
        petgraph::graph::NodeIndex,
    },
    i18n::{self, tr},
    services::{
        background::Task,
        file_loader::{self, Stamp},
        recent::Recent,
        settings::{Settings, StartView},
    },
    trf,
};
use eframe::egui;

use crate::{
    editor::source_view::SourceView,
    ui::{
        about, ask, function_view, graph_panel, inspector, settings, sidebar, theme, toolbar,
        welcome, zoom::Zoom,
    },
};

/// How often the open file is checked for changes.
const WATCH_INTERVAL: Duration = Duration::from_secs(1);
/// Matches offered by the graph search.
const MAX_MATCHES: usize = 8;
/// Analyses shorter than this finish without announcing themselves.
const LOADING_NOTICE: Duration = Duration::from_millis(150);

/// The search field of the graph views.
pub fn find_id() -> egui::Id {
    egui::Id::unique("find_node")
}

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
    /// Select a node and move the graph view to it.
    Focus(NodeIndex),
    FocusSelection,
    Look(ViewPreset),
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
    /// Text of the graph search.
    pub find: String,
    /// The version of the file that is loaded or was last dismissed.
    stamp: Option<Stamp>,
    /// Included files whose declarations were read, and their versions.
    pub headers: Vec<(PathBuf, Option<Stamp>)>,
    pub missing_headers: Vec<String>,
    checked: Instant,
    /// The file on disk is newer than what is shown.
    pub changed: bool,
    pub zoom: Zoom,
    /// The answer to the path or value question on screen.
    pub answer: Option<ask::Answer>,
    /// The reading tour, when one is open.
    pub tour: Option<ask::Tour>,
}

impl Document {
    /// Refuses files over `limit` megabytes; zero is no limit.
    pub(crate) fn open(path: PathBuf, limit: u32) -> Result<Self, String> {
        let fail = |error: &dyn std::error::Error| format!("{}: {error}", path.display());
        let language = Language::from_path(&path);
        // Taken before reading, so a change made meanwhile is noticed.
        let stamp = file_loader::stamp(&path);
        let text = file_loader::load_within(&path, limit).map_err(|e| fail(&e))?;
        let included = if language == Language::Cpp {
            file_loader::headers(&path, &text)
        } else {
            file_loader::Headers::default()
        };
        let analysis = analyzer::analyze_with_headers(&text, language, &included.sources)
            .map_err(|e| fail(&e))?;
        let headers = included
            .paths
            .into_iter()
            .map(|path| {
                let stamp = file_loader::stamp(&path);
                (path, stamp)
            })
            .collect();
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
            find: String::new(),
            stamp,
            headers,
            missing_headers: included.missing,
            checked: Instant::now(),
            changed: false,
            zoom: Zoom::default(),
            answer: None,
            tour: None,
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
            Action::Focus(node) => {
                self.view.selected = Some(node);
                self.view.focus();
                self.follow_selection();
            }
            Action::FocusSelection => self.view.focus(),
            Action::Look(preset) => self.view.look(preset),
            Action::SetMode(mode) => {
                self.set_mode(mode);
                if mode != ViewMode::Functions {
                    self.follow_selection();
                }
            }
        }
    }

    /// Nodes of the graph whose name contains the search text, those that start
    /// with it first.
    pub fn matches(&self) -> Vec<NodeIndex> {
        let needle = self.find.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(bool, NodeIndex)> = self
            .graph
            .node_indices()
            .filter(|&n| {
                self.view.filters.external || self.graph[n].category != NodeCategory::External
            })
            .filter_map(|n| {
                let name = self.graph[n].name.to_lowercase();
                name.contains(&needle)
                    .then(|| (!name.starts_with(&needle), n))
            })
            .collect();
        found.sort();
        found
            .into_iter()
            .take(MAX_MATCHES)
            .map(|(_, n)| n)
            .collect()
    }

    /// Notices that the file was saved since it was loaded.
    fn check_file(&mut self) {
        let current = file_loader::stamp(&self.path);
        let header_saved = self.headers.iter().any(|(path, stamp)| {
            let current = file_loader::stamp(path);
            current.is_some() && current != *stamp
        });
        if header_saved || (current.is_some() && current != self.stamp) {
            self.changed = true;
        }
    }

    /// Keeps showing the loaded version until the file changes again.
    fn dismiss_change(&mut self) {
        self.stamp = file_loader::stamp(&self.path);
        for (path, stamp) in &mut self.headers {
            *stamp = file_loader::stamp(path);
        }
        self.changed = false;
    }

    /// Carries the way of looking at the previous version over to this one.
    fn continue_from(&mut self, old: &Document) {
        self.view.adopt(&old.view);
        self.mode = old.mode;
        self.search = old.search.clone();
        self.find = old.find.clone();
        self.zoom = old.zoom;
        // The same function is the one with its name, closest to where it was.
        self.view.selected = old.view.selected.and_then(|previous| {
            let before = &old.graph[previous];
            let line = |n: &graph::Node| n.location.map_or(0, |l| l.start_line);
            self.graph
                .node_indices()
                .filter(|&n| {
                    self.graph[n].name == before.name && self.graph[n].category == before.category
                })
                .min_by_key(|&n| line(&self.graph[n]).abs_diff(line(before)))
        });
        if self.mode != ViewMode::Functions {
            self.follow_selection();
        }
    }

    /// Renames what was named in the previous language when the graph was built.
    fn translate(&mut self) {
        for node in self.graph.node_weights_mut() {
            if node.category == NodeCategory::EntryPoint {
                node.name = graph::top_level_name().to_owned();
            }
        }
    }

    /// Starts a newly opened file the way the reader prefers.
    fn prefer(&mut self, settings: &Settings) {
        let filters = &mut self.view.filters;
        filters.calls = settings.calls;
        filters.data_flow = settings.data_flow;
        filters.returns = settings.returns;
        filters.external = settings.external;
        self.set_mode(match settings.start_view {
            StartView::Flat => ViewMode::Flat,
            StartView::Space => ViewMode::Space,
            StartView::Functions => ViewMode::Functions,
        });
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

/// A file being read and analyzed.
struct Loading {
    path: PathBuf,
    reload: bool,
    started: Instant,
    task: Task<Result<Document, String>>,
}

#[derive(Default)]
pub struct CodeAtlasApp {
    document: Option<Document>,
    error: Option<String>,
    settings: Settings,
    /// Absent in tests and when the system has no place for preferences.
    settings_path: Option<PathBuf>,
    settings_open: bool,
    settings_page: settings::Page,
    recent: Recent,
    /// Beside the settings; absent when they are.
    recent_path: Option<PathBuf>,
    about_open: bool,
    /// Wakes the interface when an analysis ends.
    context: Option<egui::Context>,
    loading: Option<Loading>,
}

impl CodeAtlasApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings_path = Settings::path();
        let settings = settings_path
            .as_deref()
            .map_or_else(Settings::default, Settings::load);
        i18n::set(settings.language);
        graph::set_color_safe(settings.color_safe);
        theme::apply(&cc.egui_ctx, settings.theme, settings.accent);
        cc.egui_ctx.set_zoom_factor(settings.interface_scale);
        let recent_path = settings_path
            .as_ref()
            .map(|path| path.with_file_name("recent.txt"));
        let recent = match &recent_path {
            Some(path) if settings.remember_recent => Recent::load(path),
            _ => Recent::default(),
        };
        let mut app = Self {
            settings,
            settings_path,
            recent,
            recent_path,
            context: Some(cc.egui_ctx.clone()),
            ..Self::default()
        };
        if app.settings.reopen_last
            && let Some(last) = app.recent.paths().first()
        {
            app.open(last.clone());
        }
        app
    }

    fn save_recent(&mut self) {
        if let Some(path) = &self.recent_path
            && let Err(error) = self.recent.save(path)
        {
            self.error = Some(trf!(
                "The recent files could not be saved: {}",
                "No se pudieron guardar los recientes: {}",
                error
            ));
        }
    }

    fn pick_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                tr("Source code", "Código fuente"),
                &[
                    "js", "mjs", "cjs", "py", "cpp", "cc", "cxx", "c++", "hpp", "hh", "hxx", "h++",
                    "h",
                ],
            )
            .add_filter(
                "C++",
                &["cpp", "cc", "cxx", "c++", "hpp", "hh", "hxx", "h++", "h"],
            )
            .add_filter("Python", &["py"])
            .add_filter("JavaScript", &["js", "mjs", "cjs"])
            .add_filter(tr("All files", "Todos los archivos"), &["*"])
            .pick_file()
        else {
            return;
        };
        self.open(path);
    }

    fn open(&mut self, path: PathBuf) {
        self.load(path, false);
    }

    fn reload(&mut self) {
        // Another file is on its way; what is on screen is about to go.
        if self.loading.as_ref().is_some_and(|l| !l.reload) {
            return;
        }
        let Some(document) = &mut self.document else {
            return;
        };
        // The offer to reload is taken; the new version has its own stamp.
        document.dismiss_change();
        let path = document.path.clone();
        self.load(path, true);
    }

    /// Analyzes on another thread, replacing whatever was being loaded.
    fn load(&mut self, path: PathBuf, reload: bool) {
        let context = self.context.clone();
        let job = {
            let path = path.clone();
            let limit = self.settings.max_file_mb;
            move || Document::open(path, limit)
        };
        let wake = move || {
            if let Some(context) = context {
                context.request_repaint();
            }
        };
        match Task::spawn(job, wake) {
            Ok(task) => {
                self.loading = Some(Loading {
                    path,
                    reload,
                    started: Instant::now(),
                    task,
                });
            }
            Err(error) => self.error = Some(format!("{}: {error}", path.display())),
        }
    }

    /// Takes the analysis if it has ended.
    fn collect(&mut self) {
        let Some(result) = self.loading.as_ref().and_then(|l| l.task.poll()) else {
            return;
        };
        self.finish(result);
    }

    fn finish(&mut self, result: Option<Result<Document, String>>) {
        let Some(loading) = self.loading.take() else {
            return;
        };
        let result = result.unwrap_or_else(|| {
            Err(trf!(
                "{}: the analysis stopped unexpectedly",
                "{}: el análisis se detuvo inesperadamente",
                loading.path.display()
            ))
        });
        match result {
            Ok(mut document) => {
                // The language may have changed meanwhile.
                document.translate();
                match &mut self.document {
                    Some(old) if loading.reload => document.continue_from(old),
                    old => {
                        document.prefer(&self.settings);
                        // Panel sizes are the reader's choice, whatever the file.
                        if let Some(old) = old {
                            document.zoom = old.zoom;
                        }
                    }
                }
                let path = document.path.clone();
                self.document = Some(document);
                self.error = None;
                if self.settings.remember_recent {
                    self.recent.add(std::path::absolute(&path).unwrap_or(path));
                    self.save_recent();
                }
            }
            // The previously loaded file stays on screen.
            Err(message) => self.error = Some(message),
        }
    }

    /// Announces a long analysis and offers to abandon it.
    fn show_loading(&mut self, ui: &mut egui::Ui) {
        let Some(loading) = &self.loading else {
            return;
        };
        let elapsed = loading.started.elapsed();
        if elapsed < LOADING_NOTICE {
            ui.ctx().request_repaint_after(LOADING_NOTICE - elapsed);
            return;
        }
        let name = loading.path.file_name().unwrap_or_default();
        let cancel = egui::Panel::top("loading")
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.label(trf!(
                        "Analyzing {}… {} s",
                        "Analizando {}… {} s",
                        name.to_string_lossy(),
                        elapsed.as_secs()
                    ));
                    ui.button(tr("Cancel", "Cancelar")).clicked()
                })
                .inner
            })
            .inner;
        if cancel {
            self.loading = None;
        }
    }

    /// Offers to reload when the file was saved by another program.
    fn watch_file(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(document) = &mut self.document else {
            return false;
        };
        if !self.settings.watch_file || self.loading.is_some() {
            return false;
        }
        if document.checked.elapsed() >= WATCH_INTERVAL {
            document.checked = Instant::now();
            document.check_file();
        }
        // Without input nothing would be redrawn, nor the file checked.
        ui.ctx().request_repaint_after(WATCH_INTERVAL);
        if !document.changed {
            return false;
        }
        egui::Panel::top("file_changed")
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr(
                            "The file was updated on disk. Reload to see the new version?",
                            "El archivo cambió en el disco. ¿Recargar para ver la versión nueva?",
                        ),
                    );
                    let reload = ui.button(tr("Reload (F5)", "Recargar (F5)")).clicked();
                    if ui.button(tr("Keep this one", "Conservar esta")).clicked() {
                        document.dismiss_change();
                    }
                    reload
                })
                .inner
            })
            .inner
    }

    /// F5 reloads, Ctrl+F searches and F focuses the selection. Ctrl+O and
    /// Ctrl+, are read apart, as they work without a file.
    fn shortcuts(&mut self, ctx: &egui::Context) -> (bool, Option<Action>) {
        let typing = ctx.egui_wants_keyboard_input();
        let (reload, find, focus) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::F5),
                i.modifiers.command && i.key_pressed(egui::Key::F),
                i.modifiers.is_none() && i.key_pressed(egui::Key::F),
            )
        });
        if find {
            ctx.memory_mut(|m| m.request_focus(find_id()));
        }
        (reload, (focus && !typing).then_some(Action::FocusSelection))
    }
}

impl eframe::App for CodeAtlasApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.collect();
        // Panel order matters: the central panel takes the remaining space.
        let bar =
            egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(10, 7));
        let toolbar = egui::Panel::top("toolbar")
            .frame(bar)
            .show(ui, |ui| {
                toolbar::show(
                    ui,
                    self.document.as_mut(),
                    self.error.as_deref(),
                    self.recent.paths(),
                )
            })
            .inner;

        let (open_key, settings_key) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::O),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma),
            )
        });
        if toolbar.settings_requested || settings_key {
            self.settings_open = !self.settings_open;
        }
        if toolbar.about_requested {
            self.about_open = !self.about_open;
        }
        self.show_settings(ui.ctx());
        if self.about_open {
            about::show(ui.ctx(), &mut self.about_open);
        }
        if let Some(document) = &mut self.document {
            let settings = &self.settings;
            document.view.floor = settings.floor;
            document.view.style = GraphStyle {
                edge_width: settings.edge_width.factor(),
                straight_edges: settings.straight_edges,
                fade: settings.fade as f32 / 100.0,
                wheel: settings.wheel as f32 / 100.0,
                legend: settings.legend,
            };
            document.view.set_spacing(settings.spacing.factor());
            document
                .source
                .set_style(!ui.visuals().dark_mode, settings.line_numbers);
        }

        self.show_loading(ui);
        let reload_offered = self.watch_file(ui);
        let (reload_key, key_action) = self.shortcuts(ui.ctx());

        let mut welcomed = welcome::Response::default();
        let action = match &mut self.document {
            Some(document) if document.mode == ViewMode::Functions => {
                functions_layout(ui, document)
            }
            Some(document) => graph_layout(ui, Some(document)),
            None => {
                welcomed = egui::CentralPanel::default()
                    .show(ui, |ui| welcome::show(ui, self.recent.paths()))
                    .inner;
                None
            }
        };

        if let Some(document) = &mut self.document
            && let Some(action) = toolbar.action.or(action).or(key_action)
        {
            document.perform(action);
            // Panels drawn earlier in this frame are now out of date.
            ui.ctx().request_repaint();
        }

        if toolbar.open_requested || welcomed.open_requested || open_key {
            self.pick_file();
        }
        if let Some(path) = toolbar.recent.or(welcomed.recent) {
            self.open(path);
            ui.ctx().request_repaint();
        }
        if toolbar.reload_requested || reload_offered || reload_key {
            self.reload();
            ui.ctx().request_repaint();
        }
        self.accept_drop(ui);
    }
}

impl CodeAtlasApp {
    fn show_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let before = self.settings;
        let response = settings::show(
            ctx,
            &mut self.settings_open,
            &mut self.settings_page,
            &mut self.settings,
            self.recent.paths().len(),
        );
        let forget = before.remember_recent && !self.settings.remember_recent;
        if response.clear_recent || forget {
            self.recent.clear();
            self.save_recent();
        }
        if !response.changed {
            return;
        }
        let now = self.settings;
        if now.language != before.language {
            i18n::set(now.language);
            if let Some(document) = &mut self.document {
                document.translate();
            }
        }
        if (now.theme, now.accent) != (before.theme, before.accent) {
            theme::apply(ctx, now.theme, now.accent);
        }
        graph::set_color_safe(now.color_safe);
        if now.interface_scale != before.interface_scale {
            ctx.set_zoom_factor(now.interface_scale);
        }
        if let Some(path) = &self.settings_path
            && let Err(error) = self.settings.save(path)
        {
            self.error = Some(trf!(
                "The settings could not be saved: {}",
                "No se pudieron guardar los ajustes: {}",
                error
            ));
        }
        ctx.request_repaint();
    }

    /// Opens a file dragged onto the window.
    fn accept_drop(&mut self, ui: &egui::Ui) {
        let (hovering, dropped) = ui.ctx().input(|i| {
            (
                !i.raw.hovered_files.is_empty(),
                i.raw.dropped_files.first().map(|f| f.path().to_path_buf()),
            )
        });
        if let Some(path) = dropped {
            self.open(path);
            ui.ctx().request_repaint();
        } else if hovering {
            let screen = ui.ctx().content_rect();
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("drop_hint"),
            ));
            painter.rect_filled(screen, 0.0, egui::Color32::from_black_alpha(190));
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                tr("Drop the file to open it", "Suelta el archivo para abrirlo"),
                egui::FontId::proportional(26.0),
                egui::Color32::WHITE,
            );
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
        .show(ui, |ui| inspector::show(ui, document.as_deref_mut()))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Waits for the analysis, as a few frames of the interface would.
    fn settle(app: &mut CodeAtlasApp) {
        let result = app.loading.as_ref().and_then(|l| l.task.wait());
        app.finish(result);
    }

    fn node(document: &Document, name: &str) -> NodeIndex {
        document
            .graph
            .node_indices()
            .find(|&n| document.graph[n].name == name)
            .unwrap_or_else(|| panic!("{name}"))
    }

    #[test]
    fn a_saved_file_is_noticed_and_reloading_keeps_the_place() {
        let path = std::env::temp_dir().join(format!("codeatlas-{}.js", std::process::id()));
        fs::write(&path, "function a() { b(); }\nfunction b() {}\n").unwrap();
        let mut app = CodeAtlasApp::default();
        app.open(path.clone());
        settle(&mut app);
        let document = app.document.as_mut().unwrap();
        document.perform(Action::SetMode(ViewMode::Space));
        document.view.filters.external = false;
        document.perform(Action::Select(node(document, "b")));
        document.check_file();
        assert!(!document.changed);

        fs::write(
            &path,
            "function c() {}\nfunction a() { b(); c(); }\nfunction b() {}\n",
        )
        .unwrap();
        document.check_file();
        assert!(document.changed);
        app.reload();
        settle(&mut app);

        let document = app.document.as_ref().unwrap();
        assert!(!document.changed);
        assert_eq!(document.mode, ViewMode::Space);
        assert!(document.view.three_d && !document.view.filters.external);
        assert_eq!(document.view.selected, Some(node(document, "b")));

        // A failed reload keeps what was on screen.
        fs::remove_file(&path).unwrap();
        app.reload();
        settle(&mut app);
        assert!(app.error.is_some());
        assert_eq!(app.document.unwrap().graph.node_count(), 3);
    }

    #[test]
    fn a_newer_or_cancelled_load_discards_the_earlier_one() {
        let path = std::env::temp_dir().join(format!("codeatlas-l{}.js", std::process::id()));
        fs::write(&path, "function a() {}\n").unwrap();
        let mut app = CodeAtlasApp::default();
        app.open(PathBuf::from("does-not-exist.js"));
        app.open(path.clone());
        settle(&mut app);
        assert!(app.error.is_none() && app.document.is_some());

        app.open(PathBuf::from("does-not-exist.js"));
        app.loading = None;
        settle(&mut app);
        assert!(app.error.is_none() && app.document.is_some());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn reloading_does_not_cancel_the_file_being_opened() {
        let temp =
            |name| std::env::temp_dir().join(format!("codeatlas-{name}{}.js", std::process::id()));
        let (old, new) = (temp("old"), temp("new"));
        fs::write(&old, "function a() {}\n").unwrap();
        fs::write(&new, "function b() {}\n").unwrap();
        let mut app = CodeAtlasApp::default();
        app.open(old.clone());
        settle(&mut app);
        app.open(new.clone());
        app.reload();
        settle(&mut app);
        assert_eq!(app.document.unwrap().path, new);
        fs::remove_file(old).unwrap();
        fs::remove_file(new).unwrap();
    }

    #[test]
    fn files_over_the_limit_are_refused_and_recent_ones_are_kept() {
        let path = std::env::temp_dir().join(format!("codeatlas-big{}.js", std::process::id()));
        fs::write(
            &path,
            format!("function a() {{}}\n//{}\n", "x".repeat(2 << 20)),
        )
        .unwrap();
        let mut app = CodeAtlasApp::default();
        app.open(path.clone());
        settle(&mut app);
        assert!(app.document.is_some(), "the default limit allows it");

        let mut app = CodeAtlasApp::default();
        app.settings.max_file_mb = 2;
        app.open(path.clone());
        settle(&mut app);
        assert!(app.document.is_none() && app.error.is_some());
        assert!(app.recent.paths().is_empty(), "a failed file is not recent");

        app.settings.max_file_mb = 0;
        app.open(path.clone());
        settle(&mut app);
        assert_eq!(app.recent.paths(), std::slice::from_ref(&path));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn dismissing_a_change_waits_for_the_next_one() {
        let path = std::env::temp_dir().join(format!("codeatlas-d{}.js", std::process::id()));
        fs::write(&path, "function a() {}\n").unwrap();
        let mut document = Document::open(path.clone(), 0).unwrap();
        fs::write(&path, "function a() { a(); }\n").unwrap();
        document.check_file();
        document.dismiss_change();
        document.check_file();
        assert!(!document.changed);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn search_puts_prefixes_first_and_follows_the_external_filter() {
        let path = std::env::temp_dir().join(format!("codeatlas-s{}.js", std::process::id()));
        fs::write(
            &path,
            "function reload() {}\nfunction load() { console.load(); }\n",
        )
        .unwrap();
        let mut document = Document::open(path.clone(), 0).unwrap();
        fs::remove_file(path).unwrap();
        let names = |document: &Document| -> Vec<String> {
            document
                .matches()
                .iter()
                .map(|&n| document.graph[n].name.clone())
                .collect()
        };
        assert!(names(&document).is_empty());
        document.find = " LOA".into();
        assert_eq!(names(&document), ["load", "reload", "console.load"]);
        document.view.filters.external = false;
        assert_eq!(names(&document), ["load", "reload"]);
    }
}
