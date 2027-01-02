//! Interactive drawing of the code graph with `egui::Painter`.

use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind,
    Vec2, pos2, vec2,
};
use petgraph::{graph::NodeIndex, visit::EdgeRef};

use super::{
    CodeGraph, EdgeKind, NodeCategory, Start, Trail,
    impact::impact,
    layout::layout,
    space::{Camera, Vec3, layout3d},
};
use crate::models::Confidence;

const NODE_SIZE: Vec2 = vec2(190.0, 40.0);
const ZOOM_RANGE: (f32, f32) = (0.1, 3.0);
const MAX_LABEL: usize = 24;

const INCOMING: Color32 = Color32::from_rgb(200, 130, 255);
const OUTGOING: Color32 = Color32::from_rgb(80, 220, 220);
/// Callers that only reach the selection through an unresolved call.
const POSSIBLE: Color32 = Color32::from_rgb(235, 170, 60);

mod space;

/// What the user did to the graph during a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GraphResponse {
    pub selection_changed: bool,
    /// A node was double clicked.
    pub open: Option<NodeIndex>,
}

/// Fixed camera angles of the 3D view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPreset {
    Angle,
    Front,
    /// Looking down; straight down, the rows of a depth would hide each other.
    Above,
}

pub fn edge_color(kind: EdgeKind, dark: bool) -> Color32 {
    let [r, g, b] = if COLOR_SAFE.load(Ordering::Relaxed) {
        // Okabe and Ito's colors.
        match (kind, dark) {
            (EdgeKind::Call, true) => [86, 180, 233],
            (EdgeKind::DataFlow, true) => [240, 228, 66],
            (EdgeKind::Return, true) => [213, 94, 0],
            (EdgeKind::Call, false) => [0, 114, 178],
            (EdgeKind::DataFlow, false) => [160, 120, 0],
            (EdgeKind::Return, false) => [204, 70, 20],
        }
    } else {
        // The light shades would be too pale on a light background.
        match (kind, dark) {
            (EdgeKind::Call, true) => [100, 160, 255],
            (EdgeKind::DataFlow, true) => [255, 170, 70],
            (EdgeKind::Return, true) => [120, 210, 130],
            (EdgeKind::Call, false) => [35, 100, 200],
            (EdgeKind::DataFlow, false) => [190, 105, 0],
            (EdgeKind::Return, false) => [30, 135, 55],
        }
    };
    Color32::from_rgb(r, g, b)
}

static COLOR_SAFE: AtomicBool = AtomicBool::new(false);

/// Chooses line colors that stay apart with any kind of color vision.
pub fn set_color_safe(safe: bool) {
    COLOR_SAFE.store(safe, Ordering::Relaxed);
}

/// How the reader likes the graph drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphStyle {
    /// Multiplies the width of every line.
    pub edge_width: f32,
    pub straight_edges: bool,
    /// Color left to what is unrelated to the selection, from 0 to 1.
    pub fade: f32,
    /// Multiplies the effect of the scroll wheel.
    pub wheel: f32,
    /// Show the key to the line colors.
    pub legend: bool,
}

impl Default for GraphStyle {
    fn default() -> Self {
        Self {
            edge_width: 1.0,
            straight_edges: false,
            fade: 0.35,
            wheel: 1.0,
            legend: true,
        }
    }
}

/// Which parts of the graph are drawn.
#[derive(Debug, Clone, Copy)]
pub struct Filters {
    pub calls: bool,
    pub data_flow: bool,
    pub returns: bool,
    pub external: bool,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            calls: true,
            data_flow: true,
            returns: true,
            external: true,
        }
    }
}

impl Filters {
    fn shows(&self, kind: EdgeKind) -> bool {
        match kind {
            EdgeKind::Call => self.calls,
            EdgeKind::DataFlow => self.data_flow,
            EdgeKind::Return => self.returns,
        }
    }
}

/// All edges of one kind between two nodes, drawn as a single line.
struct Link {
    from: NodeIndex,
    to: NodeIndex,
    kind: EdgeKind,
    /// At least one of the merged edges is resolved.
    resolved: bool,
}

/// The question the highlight answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Lens {
    /// What is next to the selection.
    #[default]
    Neighbors,
    /// Everything that can reach the selection.
    Impact,
    /// How the function reaches the selection.
    Path(NodeIndex),
    /// Where a parameter or a result travels.
    Value(Start),
}

/// View state for one graph. Positions are in world coordinates.
pub struct GraphView {
    positions: Vec<Pos2>,
    links: Vec<Link>,
    pan: Vec2,
    zoom: f32,
    fit_requested: bool,
    dragged: Option<NodeIndex>,
    positions3: Vec<Vec3>,
    camera: Camera,
    fit3_requested: bool,
    focus_requested: bool,
    /// Draw the graph in perspective.
    pub three_d: bool,
    /// Draw the grid under the 3D graph.
    pub floor: bool,
    pub selected: Option<NodeIndex>,
    /// What the highlight around the selection means.
    pub lens: Lens,
    /// Highlighted instead of the neighbors: the answer to a path or a value.
    pub trail: Option<Trail>,
    pub filters: Filters,
    pub style: GraphStyle,
    /// Factor applied to the distances of the 2D layout.
    spacing: f32,
}

impl GraphView {
    pub fn new(graph: &CodeGraph) -> Self {
        let mut links: Vec<Link> = Vec::new();
        let mut known = HashMap::new();
        for edge in graph.edge_references() {
            let key = (edge.source(), edge.target(), edge.weight().kind);
            let index = *known.entry(key).or_insert_with(|| {
                links.push(Link {
                    from: key.0,
                    to: key.1,
                    kind: key.2,
                    resolved: false,
                });
                links.len() - 1
            });
            links[index].resolved |= edge.weight().confidence == Confidence::Resolved;
        }
        Self {
            positions: initial_positions(graph),
            links,
            pan: Vec2::ZERO,
            zoom: 1.0,
            fit_requested: true,
            dragged: None,
            positions3: layout3d(graph),
            camera: Camera::default(),
            fit3_requested: true,
            focus_requested: false,
            three_d: false,
            floor: true,
            selected: None,
            lens: Lens::default(),
            trail: None,
            filters: Filters::default(),
            style: GraphStyle::default(),
            spacing: 1.0,
        }
    }

    /// Zooms so that every visible node is on screen, on the next frame.
    pub fn fit(&mut self) {
        if self.three_d {
            self.fit3_requested = true;
        } else {
            self.fit_requested = true;
        }
    }

    /// Restores the initial layout, centered at 100 % zoom.
    /// Magnifies the graph around the middle of its panel.
    pub fn zoom_by(&mut self, factor: f32) {
        if self.three_d {
            self.camera.zoom(factor);
        } else {
            let zoom = (self.zoom * factor).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
            self.pan *= zoom / self.zoom;
            self.zoom = zoom;
        }
    }

    /// Brings the selected node and its neighbors close, on the next frame.
    pub fn focus(&mut self) {
        self.focus_requested = true;
    }

    /// Turns the 3D camera to a fixed angle and fits the graph.
    pub fn look(&mut self, preset: ViewPreset) {
        let (yaw, pitch) = match preset {
            ViewPreset::Angle => (Camera::default().yaw, Camera::default().pitch),
            ViewPreset::Front => (0.0, 0.0),
            ViewPreset::Above => (0.0, 0.65),
        };
        self.camera.yaw = yaw;
        self.camera.pitch = pitch;
        self.fit3_requested = true;
    }

    /// Spreads or gathers the 2D nodes, keeping what was dragged in place
    /// relative to the rest.
    pub fn set_spacing(&mut self, spacing: f32) {
        if spacing == self.spacing {
            return;
        }
        let ratio = spacing / self.spacing;
        for position in &mut self.positions {
            *position = (position.to_vec2() * ratio).to_pos2();
        }
        self.spacing = spacing;
        self.fit_requested = true;
    }

    /// Keeps the way the previous version of the file was being looked at.
    pub fn adopt(&mut self, old: &GraphView) {
        self.filters = old.filters;
        self.three_d = old.three_d;
        // The other questions are about nodes of the previous graph.
        if old.lens == Lens::Impact {
            self.lens = Lens::Impact;
        }
        self.pan = old.pan;
        self.zoom = old.zoom;
        self.fit_requested = old.fit_requested;
        self.camera = old.camera;
        self.fit3_requested = old.fit3_requested;
    }

    /// The selected node and its neighbors, when a focus has been requested.
    fn take_focus(&mut self, graph: &CodeGraph) -> Option<Vec<NodeIndex>> {
        let requested = std::mem::take(&mut self.focus_requested);
        let selected = self.selected.filter(|_| requested)?;
        let (incoming, outgoing) = self.related(graph);
        Some(
            graph
                .node_indices()
                .filter(|&n| {
                    let i = n.index();
                    n == selected || (self.visible(graph, n) && (incoming[i] || outgoing[i]))
                })
                .collect(),
        )
    }

    pub fn reset(&mut self, graph: &CodeGraph) {
        if self.three_d {
            self.positions3 = layout3d(graph);
            self.camera = Camera::default();
            self.fit3_requested = true;
            return;
        }
        self.positions = initial_positions(graph)
            .into_iter()
            .map(|p| (p.to_vec2() * self.spacing).to_pos2())
            .collect();
        self.zoom = 1.0;
        self.pan =
            bounds(self.positions.iter().copied()).map_or(Vec2::ZERO, |b| -b.center().to_vec2());
        self.fit_requested = false;
    }

    fn visible(&self, graph: &CodeGraph, node: NodeIndex) -> bool {
        self.filters.external || graph[node].category != NodeCategory::External
    }

    /// Draws the graph in the current mode.
    pub fn show(&mut self, ui: &mut egui::Ui, graph: &CodeGraph) -> GraphResponse {
        if self.selected.is_some_and(|n| !self.visible(graph, n)) {
            self.selected = None;
        }
        if self.three_d {
            self.show_space(ui, graph)
        } else {
            self.show_flat(ui, graph)
        }
    }

    fn show_flat(&mut self, ui: &mut egui::Ui, graph: &CodeGraph) -> GraphResponse {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if self.fit_requested {
            let visible = graph
                .node_indices()
                .filter(|&n| self.visible(graph, n))
                .map(|n| self.positions[n.index()]);
            if let Some(area) = bounds(visible) {
                (self.zoom, self.pan) = fit_transform(area, rect.size());
            }
            self.fit_requested = false;
        }
        if let Some(nodes) = self.take_focus(graph)
            && let Some(area) = bounds(nodes.iter().map(|n| self.positions[n.index()]))
        {
            (self.zoom, self.pan) = fit_transform(area, rect.size());
        }
        let mut result = GraphResponse {
            selection_changed: self.interact(ui, graph, rect, &response),
            open: None,
        };
        if response.double_clicked() {
            result.open = response
                .interact_pointer_pos()
                .and_then(|p| self.hit(graph, rect, p));
        }
        self.paint(ui, graph, rect);

        if let Some(node) = response.hover_pos().and_then(|p| self.hit(graph, rect, p)) {
            response.on_hover_text_at_pointer(&graph[node].name);
        }
        result
    }

    /// Where a node is drawn, once a frame has been shown.
    #[cfg(test)]
    fn screen_position(&self, node: NodeIndex) -> Option<Pos2> {
        // Matches the area of a central panel in the headless test screen.
        let rect = Rect::from_min_max(pos2(8.0, 8.0), pos2(992.0, 692.0));
        if self.three_d {
            self.camera
                .project(self.positions3[node.index()], rect.height())
                .map(|p| rect.center() + vec2(p.x, p.y))
        } else {
            Some(self.to_screen(rect, self.positions[node.index()]))
        }
    }

    fn to_screen(&self, rect: Rect, world: Pos2) -> Pos2 {
        rect.center() + self.pan + world.to_vec2() * self.zoom
    }

    fn hit(&self, graph: &CodeGraph, rect: Rect, pointer: Pos2) -> Option<NodeIndex> {
        // Later nodes are painted on top.
        graph
            .node_indices()
            .rev()
            .filter(|&n| self.visible(graph, n))
            .find(|&n| {
                let center = self.to_screen(rect, self.positions[n.index()]);
                Rect::from_center_size(center, NODE_SIZE * self.zoom).contains(pointer)
            })
    }

    fn interact(
        &mut self,
        ui: &egui::Ui,
        graph: &CodeGraph,
        rect: Rect,
        response: &egui::Response,
    ) -> bool {
        if response.drag_started() {
            self.dragged = ui
                .input(|i| i.pointer.press_origin())
                .and_then(|p| self.hit(graph, rect, p));
        }
        if response.dragged() {
            match self.dragged {
                Some(node) => self.positions[node.index()] += response.drag_delta() / self.zoom,
                None => self.pan += response.drag_delta(),
            }
        }
        if response.drag_stopped() {
            self.dragged = None;
        }

        if let Some(pointer) = response.hover_pos() {
            let speed = 0.002 * self.style.wheel;
            let factor = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta().y * speed).exp());
            if factor != 1.0 {
                // Keep the point under the cursor fixed while zooming.
                let world = (pointer - rect.center() - self.pan) / self.zoom;
                self.zoom = (self.zoom * factor).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
                self.pan = pointer - rect.center() - world * self.zoom;
            }
        }

        if response.clicked() {
            let clicked = response
                .interact_pointer_pos()
                .and_then(|p| self.hit(graph, rect, p));
            if clicked != self.selected {
                self.selected = clicked;
                return true;
            }
        }
        false
    }

    /// Colors of the two groups that [`Self::related_to`] returns.
    fn related_colors(&self) -> (Color32, Color32) {
        if self.lens == Lens::Impact {
            (INCOMING, POSSIBLE)
        } else {
            (INCOMING, OUTGOING)
        }
    }

    /// Whether a link is part of what is highlighted around `focus`.
    fn touches(
        &self,
        focus: Option<NodeIndex>,
        related: &(Vec<bool>, Vec<bool>),
        link: &Link,
    ) -> bool {
        let Some(focus) = focus else {
            return false;
        };
        if let Some(trail) = &self.trail {
            return trail.links.contains(&(link.from, link.to, link.kind));
        }
        if self.lens != Lens::Impact {
            return focus == link.from || focus == link.to;
        }
        let inside = |n: NodeIndex| n == focus || related.0[n.index()] || related.1[n.index()];
        link.kind == EdgeKind::Call && inside(link.from) && inside(link.to)
    }

    /// Which nodes lead to, and follow from, the selected one. In impact mode,
    /// which certainly and which possibly reach it.
    fn related(&self, graph: &CodeGraph) -> (Vec<bool>, Vec<bool>) {
        self.related_to(graph, self.selected)
    }

    fn related_to(&self, graph: &CodeGraph, focus: Option<NodeIndex>) -> (Vec<bool>, Vec<bool>) {
        let mut incoming = vec![false; graph.node_count()];
        let mut outgoing = vec![false; graph.node_count()];
        if let Some(trail) = &self.trail {
            for node in &trail.nodes {
                incoming[node.index()] = focus != Some(*node);
            }
            return (incoming, outgoing);
        }
        if self.lens == Lens::Impact {
            if let Some(focus) = focus {
                let found = impact(graph, focus);
                for reached in found.certain {
                    incoming[reached.node.index()] = true;
                }
                for reached in found.uncertain {
                    outgoing[reached.node.index()] = true;
                }
            }
            return (incoming, outgoing);
        }
        for link in self.links.iter().filter(|l| self.filters.shows(l.kind)) {
            if Some(link.to) == focus {
                incoming[link.from.index()] = true;
            }
            if Some(link.from) == focus {
                outgoing[link.to.index()] = true;
            }
        }
        (incoming, outgoing)
    }

    fn paint(&self, ui: &egui::Ui, graph: &CodeGraph, rect: Rect) {
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();

        let related = self.related(graph);
        let (into, out) = self.related_colors();

        for link in &self.links {
            if !self.filters.shows(link.kind)
                || !self.visible(graph, link.from)
                || !self.visible(graph, link.to)
            {
                continue;
            }
            let touches = self.touches(self.selected, &related, link);
            let mut color = edge_color(link.kind, ui.visuals().dark_mode);
            if self.selected.is_some() && !touches {
                color = color.gamma_multiply(self.style.fade * 0.45);
            }
            let width = if touches { 2.8 } else { 1.5 };
            let width = width * self.style.edge_width;
            let stroke = Stroke::new((width * self.zoom).clamp(0.6, 8.0), color);

            let mut curve = edge_curve(
                self.positions[link.from.index()],
                self.positions[link.to.index()],
                link.kind,
            )
            .map(|p| self.to_screen(rect, p));
            // A loop back to the same node has to stay round.
            if self.style.straight_edges && link.from != link.to {
                let [start, .., end] = curve;
                curve = [
                    start,
                    start.lerp(end, 1.0 / 3.0),
                    start.lerp(end, 2.0 / 3.0),
                    end,
                ];
            }
            if !Rect::from_points(&curve).expand(10.0).intersects(rect) {
                continue;
            }
            let points = if self.style.straight_edges && link.from != link.to {
                vec![curve[0], curve[3]]
            } else {
                sample(curve)
            };
            if link.resolved {
                painter.add(Shape::line(points, stroke));
            } else {
                let dash = dash_length(&points, (7.0 * self.zoom).max(3.0));
                painter.extend(Shape::dashed_line(&points, stroke, dash, dash * 0.7));
            }

            // Arrowhead pointing along the end of the curve.
            let direction = (curve[3] - curve[2]).normalized();
            let size = 9.0 * self.zoom;
            let back = curve[3] - direction * size;
            let side = direction.rot90() * size * 0.5;
            painter.add(Shape::convex_polygon(
                vec![curve[3], back + side, back - side],
                color,
                Stroke::NONE,
            ));
        }

        let (incoming, outgoing) = &related;
        let font_size = (13.0 * self.zoom).round();
        for node in graph.node_indices() {
            if !self.visible(graph, node) {
                continue;
            }
            let center = self.to_screen(rect, self.positions[node.index()]);
            let area = Rect::from_center_size(center, NODE_SIZE * self.zoom);
            if !area.intersects(rect) {
                continue;
            }
            let info = &graph[node];
            let index = node.index();
            let selected = self.selected == Some(node);
            let related = incoming[index] || outgoing[index];
            let dark = visuals.dark_mode;
            let (fill, accent) = category_colors(info.category, dark);
            let border = if selected {
                Stroke::new(3.0, visuals.strong_text_color())
            } else if incoming[index] {
                Stroke::new(2.5, into)
            } else if outgoing[index] {
                Stroke::new(2.5, out)
            } else {
                Stroke::new(1.0, accent.gamma_multiply(0.55))
            };
            let faded = self.selected.is_some() && !selected && !related;
            let dim = |color: Color32| {
                if faded {
                    color.gamma_multiply(self.style.fade)
                } else {
                    color
                }
            };
            let corner = CornerRadius::same((9.0 * self.zoom).min(24.0) as u8);
            painter.rect_filled(area, corner, visuals.panel_fill);
            painter.rect_filled(area, corner, dim(fill));
            // A band of the category color, readable even when zoomed out.
            let band = Rect::from_min_size(area.min, vec2(6.0 * self.zoom, area.height()));
            let left = CornerRadius {
                ne: 0,
                se: 0,
                ..corner
            };
            painter.rect_filled(band, left, dim(accent));
            let border = Stroke::new(border.width, dim(border.color));
            painter.rect_stroke(area, corner, border, StrokeKind::Inside);
            // Text below this size is unreadable noise.
            if font_size >= 5.0 {
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    label(&info.name),
                    FontId::monospace(font_size),
                    dim(node_text(dark)),
                );
            }
        }
        if self.style.legend {
            let corner = rect.left_bottom() + vec2(10.0, -10.0);
            paint_legend(&painter, corner, Align2::LEFT_BOTTOM, visuals);
        }
    }
}

/// Fill and accent colors of a node.
pub fn category_colors(category: NodeCategory, dark: bool) -> (Color32, Color32) {
    let (fill, accent) = match category {
        NodeCategory::Function if dark => ([33, 48, 74], [96, 146, 224]),
        NodeCategory::Method if dark => ([54, 40, 76], [166, 122, 220]),
        NodeCategory::Macro if dark => ([70, 55, 28], [208, 164, 84]),
        NodeCategory::EntryPoint if dark => ([30, 64, 50], [92, 186, 136]),
        NodeCategory::External if dark => ([40, 42, 48], [118, 124, 136]),
        NodeCategory::Function => ([222, 234, 253], [52, 104, 192]),
        NodeCategory::Method => ([237, 228, 251], [124, 78, 184]),
        NodeCategory::Macro => ([251, 239, 214], [164, 118, 30]),
        NodeCategory::EntryPoint => ([217, 242, 229], [34, 134, 88]),
        NodeCategory::External => ([235, 236, 240], [118, 122, 134]),
    };
    let color = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    (color(fill), color(accent))
}

/// Text on a node.
pub fn node_text(dark: bool) -> Color32 {
    if dark {
        Color32::from_gray(240)
    } else {
        Color32::from_rgb(24, 30, 42)
    }
}

/// The key to the lines, in a small panel anchored at `corner`.
fn paint_legend(painter: &egui::Painter, corner: Pos2, anchor: Align2, visuals: &egui::Visuals) {
    let tr = crate::i18n::tr;
    let entries = [
        (Some(EdgeKind::Call), tr("call", "llamada")),
        (Some(EdgeKind::DataFlow), tr("data", "dato")),
        (Some(EdgeKind::Return), tr("return", "retorno")),
        (None, tr("not certain", "no segura")),
    ];
    let font = FontId::proportional(12.0);
    let text = visuals.weak_text_color();
    let galleys =
        entries.map(|(_, name)| painter.layout_no_wrap(name.to_owned(), font.clone(), text));
    let width: f32 = galleys.iter().map(|g| g.size().x + 38.0).sum();
    let area = anchor.anchor_size(corner, vec2(width + 8.0, 24.0));
    painter.rect(
        area,
        CornerRadius::same(8),
        visuals.window_fill,
        visuals.window_stroke,
        StrokeKind::Inside,
    );
    let mut x = area.left() + 10.0;
    let middle = area.center().y;
    for ((kind, _), galley) in entries.into_iter().zip(galleys) {
        let line = [pos2(x, middle), pos2(x + 18.0, middle)];
        match kind {
            Some(kind) => {
                let color = edge_color(kind, visuals.dark_mode);
                painter.line_segment(line, Stroke::new(2.5, color));
            }
            None => {
                let stroke = Stroke::new(2.0, text);
                painter.extend(Shape::dashed_line(&line, stroke, 5.0, 3.0));
            }
        }
        let size = galley.size();
        painter.galley(pos2(x + 23.0, middle - size.y / 2.0), galley, text);
        x += size.x + 38.0;
    }
}

fn label(name: &str) -> String {
    match name.char_indices().nth(MAX_LABEL) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name.to_owned(),
    }
}

fn initial_positions(graph: &CodeGraph) -> Vec<Pos2> {
    layout(graph).into_iter().map(|(x, y)| pos2(x, y)).collect()
}

/// Area covered by nodes centered on `centers`.
fn bounds(centers: impl Iterator<Item = Pos2>) -> Option<Rect> {
    centers
        .map(|c| Rect::from_center_size(c, NODE_SIZE))
        .reduce(Rect::union)
}

/// Zoom and pan that show `area` inside a viewport. Never magnifies.
fn fit_transform(area: Rect, viewport: Vec2) -> (f32, Vec2) {
    let usable = (viewport - Vec2::splat(60.0)).max(Vec2::splat(1.0));
    let zoom = (usable.x / area.width())
        .min(usable.y / area.height())
        .clamp(ZOOM_RANGE.0, 1.0);
    (zoom, -area.center().to_vec2() * zoom)
}

/// Cubic Bézier control points of an edge, in world coordinates.
/// Grows the dashes of very long edges: thousands of them per edge would make
/// a large graph unusable.
fn dash_length(points: &[Pos2], preferred: f32) -> f32 {
    let length: f32 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
    preferred.max(length / 50.0)
}

fn edge_curve(from: Pos2, to: Pos2, kind: EdgeKind) -> [Pos2; 4] {
    let half = NODE_SIZE / 2.0;
    // Separates the different kinds of edge between the same two nodes.
    let lane = match kind {
        EdgeKind::Call => -8.0,
        EdgeKind::DataFlow => 0.0,
        EdgeKind::Return => 8.0,
    };
    if from == to {
        let start = from + vec2(-30.0 + lane, -half.y);
        let end = from + vec2(30.0 + lane, -half.y);
        return [
            start,
            start + vec2(-20.0, -45.0),
            end + vec2(20.0, -45.0),
            end,
        ];
    }
    let dx = to.x - from.x;
    if dx.abs() < half.x {
        // Same column: bulge sideways so other nodes are not crossed.
        let side = if kind == EdgeKind::Return { -1.0 } else { 1.0 };
        let start = from + vec2(side * half.x, lane);
        let end = to + vec2(side * half.x, lane);
        let bulge = vec2(side * (50.0 + (to.y - from.y).abs() * 0.15), 0.0);
        return [start, start + bulge, end + bulge, end];
    }
    let side = dx.signum();
    let start = from + vec2(side * half.x, lane);
    let end = to + vec2(-side * half.x, lane);
    let reach = vec2((end.x - start.x) / 2.0, 0.0);
    [start, start + reach, end - reach, end]
}

fn sample([a, b, c, d]: [Pos2; 4]) -> Vec<Pos2> {
    const SEGMENTS: usize = 24;
    (0..=SEGMENTS)
        .map(|i| {
            let t = i as f32 / SEGMENTS as f32;
            let u = 1.0 - t;
            (a.to_vec2() * (u * u * u)
                + b.to_vec2() * (3.0 * u * u * t)
                + c.to_vec2() * (3.0 * u * t * t)
                + d.to_vec2() * (t * t * t))
                .to_pos2()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analyzer::analyze, graph::build};

    /// Runs one headless frame that draws the view.
    fn frame(
        ctx: &egui::Context,
        view: &mut GraphView,
        graph: &CodeGraph,
        events: Vec<egui::Event>,
        time: f64,
    ) -> GraphResponse {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut response = GraphResponse::default();
        let mut output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| response = view.show(ui, graph));
        });
        output.textures_delta.clear();
        response
    }

    fn click(at: Pos2) -> [Vec<egui::Event>; 2] {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        [
            vec![egui::Event::PointerMoved(at), button(true)],
            vec![button(false)],
        ]
    }

    fn sample_graph() -> CodeGraph {
        build(
            &analyze(
                "function a() { return b(); }\nfunction b() { a(); c(c()); }\nfunction c(x) { return x; }\na(); log();",
            )
            .unwrap(),
        )
    }

    #[test]
    fn clicking_a_node_selects_it_in_both_modes() {
        let graph = sample_graph();
        for three_d in [false, true] {
            let ctx = egui::Context::default();
            let mut view = GraphView::new(&graph);
            view.three_d = three_d;
            // Two frames so that the panel size and the fit settle.
            frame(&ctx, &mut view, &graph, vec![], 0.0);
            frame(&ctx, &mut view, &graph, vec![], 0.1);
            let node = NodeIndex::new(2);
            let at = view.screen_position(node).expect("node on screen");
            let [press, release] = click(at);
            frame(&ctx, &mut view, &graph, press, 0.2);
            let response = frame(&ctx, &mut view, &graph, release, 0.25);
            assert_eq!(view.selected, Some(node), "three_d={three_d}");
            assert!(response.selection_changed);
            assert_eq!(response.open, None);

            let [press, release] = click(at);
            frame(&ctx, &mut view, &graph, press, 0.3);
            let response = frame(&ctx, &mut view, &graph, release, 0.35);
            assert_eq!(response.open, Some(node), "double click, three_d={three_d}");
        }
    }

    #[test]
    fn focusing_centers_the_selection_in_both_modes() {
        let graph = sample_graph();
        for three_d in [false, true] {
            let ctx = egui::Context::default();
            let mut view = GraphView::new(&graph);
            view.three_d = three_d;
            frame(&ctx, &mut view, &graph, vec![], 0.0);
            // A node without neighbors ends up in the middle of the panel.
            let lonely = graph
                .node_indices()
                .find(|&n| graph.neighbors_undirected(n).count() == 1)
                .expect("a leaf");
            view.selected = Some(lonely);
            let neighbor = graph.neighbors_undirected(lonely).next().expect("neighbor");
            view.focus();
            frame(&ctx, &mut view, &graph, vec![], 0.1);
            let a = view.screen_position(lonely).expect("on screen");
            let b = view.screen_position(neighbor).expect("on screen");
            let middle = a.lerp(b, 0.5);
            assert!(
                middle.distance(pos2(500.0, 350.0)) < 80.0,
                "three_d={three_d} {middle:?}"
            );
        }
    }

    #[test]
    fn zooming_moves_nodes_away_from_the_middle_in_both_modes() {
        let graph = sample_graph();
        for three_d in [false, true] {
            let ctx = egui::Context::default();
            let mut view = GraphView::new(&graph);
            view.three_d = three_d;
            frame(&ctx, &mut view, &graph, vec![], 0.0);
            let middle = pos2(500.0, 350.0);
            let node = graph.node_indices().next().expect("node");
            let before = view
                .screen_position(node)
                .expect("on screen")
                .distance(middle);
            view.zoom_by(1.2);
            let after = view
                .screen_position(node)
                .expect("on screen")
                .distance(middle);
            assert!(after > before, "three_d={three_d} {before} {after}");
        }
    }

    #[test]
    fn preset_angles_keep_every_node_on_screen() {
        let graph = sample_graph();
        let ctx = egui::Context::default();
        let mut view = GraphView::new(&graph);
        view.three_d = true;
        for preset in [ViewPreset::Front, ViewPreset::Above, ViewPreset::Angle] {
            view.look(preset);
            frame(&ctx, &mut view, &graph, vec![], 0.0);
            for node in graph.node_indices() {
                let at = view.screen_position(node).expect("visible");
                assert!(at.x > 0.0 && at.x < 1000.0 && at.y > 0.0 && at.y < 700.0);
            }
        }
    }

    #[test]
    fn an_empty_or_filtered_graph_draws_without_panicking() {
        let ctx = egui::Context::default();
        for graph in [CodeGraph::new(), sample_graph()] {
            let mut view = GraphView::new(&graph);
            view.filters = Filters {
                calls: false,
                data_flow: false,
                returns: false,
                external: false,
            };
            for three_d in [false, true] {
                view.three_d = three_d;
                view.fit();
                frame(&ctx, &mut view, &graph, vec![], 0.0);
                view.reset(&graph);
                frame(&ctx, &mut view, &graph, vec![], 0.1);
            }
        }
    }

    #[test]
    fn fit_centers_and_shrinks_the_area() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(2000.0, 500.0));
        let (zoom, pan) = fit_transform(area, vec2(1060.0, 660.0));
        assert_eq!(zoom, 0.5);
        assert_eq!(pan, vec2(-500.0, -125.0));
    }

    #[test]
    fn fit_never_magnifies() {
        let area = Rect::from_center_size(Pos2::ZERO, NODE_SIZE);
        assert_eq!(fit_transform(area, vec2(1000.0, 800.0)).0, 1.0);
    }

    #[test]
    fn edges_start_and_end_on_node_borders() {
        let [start, .., end] = edge_curve(Pos2::ZERO, pos2(300.0, 0.0), EdgeKind::DataFlow);
        assert_eq!((start, end), (pos2(95.0, 0.0), pos2(205.0, 0.0)));
    }
}
