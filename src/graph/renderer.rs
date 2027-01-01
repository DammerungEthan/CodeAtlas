//! Interactive drawing of the code graph with `egui::Painter`.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind,
    Vec2, pos2, vec2,
};
use petgraph::{graph::NodeIndex, visit::EdgeRef};

use super::{CodeGraph, EdgeKind, NodeCategory, layout::layout};
use crate::models::Confidence;

const NODE_SIZE: Vec2 = vec2(190.0, 40.0);
const ZOOM_RANGE: (f32, f32) = (0.1, 3.0);
const MAX_LABEL: usize = 24;

const INCOMING: Color32 = Color32::from_rgb(200, 130, 255);
const OUTGOING: Color32 = Color32::from_rgb(80, 220, 220);

pub fn edge_color(kind: EdgeKind) -> Color32 {
    match kind {
        EdgeKind::Call => Color32::from_rgb(100, 160, 255),
        EdgeKind::DataFlow => Color32::from_rgb(255, 170, 70),
        EdgeKind::Return => Color32::from_rgb(120, 210, 130),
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

/// View state for one graph. Positions are in world coordinates.
pub struct GraphView {
    positions: Vec<Pos2>,
    links: Vec<Link>,
    pan: Vec2,
    zoom: f32,
    fit_requested: bool,
    dragged: Option<NodeIndex>,
    pub selected: Option<NodeIndex>,
    pub filters: Filters,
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
            selected: None,
            filters: Filters::default(),
        }
    }

    /// Zooms so that every visible node is on screen, on the next frame.
    pub fn fit(&mut self) {
        self.fit_requested = true;
    }

    /// Restores the initial layout, centered at 100 % zoom.
    pub fn reset(&mut self, graph: &CodeGraph) {
        self.positions = initial_positions(graph);
        self.zoom = 1.0;
        self.pan =
            bounds(self.positions.iter().copied()).map_or(Vec2::ZERO, |b| -b.center().to_vec2());
        self.fit_requested = false;
    }

    fn visible(&self, graph: &CodeGraph, node: NodeIndex) -> bool {
        self.filters.external || graph[node].category != NodeCategory::External
    }

    /// Draws the graph. Returns `true` when a click changed the selection.
    pub fn show(&mut self, ui: &mut egui::Ui, graph: &CodeGraph) -> bool {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if self.selected.is_some_and(|n| !self.visible(graph, n)) {
            self.selected = None;
        }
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
        let changed = self.interact(ui, graph, rect, &response);
        self.paint(ui, graph, rect);

        if let Some(node) = response.hover_pos().and_then(|p| self.hit(graph, rect, p)) {
            response.on_hover_text_at_pointer(&graph[node].name);
        }
        changed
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
            let factor = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta().y * 0.002).exp());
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

    fn paint(&self, ui: &egui::Ui, graph: &CodeGraph, rect: Rect) {
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();

        let mut incoming = vec![false; graph.node_count()];
        let mut outgoing = vec![false; graph.node_count()];
        for link in self.links.iter().filter(|l| self.filters.shows(l.kind)) {
            if Some(link.to) == self.selected {
                incoming[link.from.index()] = true;
            }
            if Some(link.from) == self.selected {
                outgoing[link.to.index()] = true;
            }
        }

        for link in &self.links {
            if !self.filters.shows(link.kind)
                || !self.visible(graph, link.from)
                || !self.visible(graph, link.to)
            {
                continue;
            }
            let touches = self
                .selected
                .is_some_and(|s| s == link.from || s == link.to);
            let mut color = edge_color(link.kind);
            if self.selected.is_some() && !touches {
                color = color.gamma_multiply(0.15);
            }
            let width = if touches { 2.8 } else { 1.5 };
            let stroke = Stroke::new((width * self.zoom).clamp(0.6, 5.0), color);

            let curve = edge_curve(
                self.positions[link.from.index()],
                self.positions[link.to.index()],
                link.kind,
            )
            .map(|p| self.to_screen(rect, p));
            if !Rect::from_points(&curve).expand(10.0).intersects(rect) {
                continue;
            }
            let points = sample(curve);
            if link.resolved {
                painter.add(Shape::line(points, stroke));
            } else {
                let dash = (7.0 * self.zoom).max(3.0);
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
            let (fill, border) = category_colors(info.category);
            let border = if selected {
                Stroke::new(3.0, Color32::WHITE)
            } else if incoming[index] {
                Stroke::new(2.5, INCOMING)
            } else if outgoing[index] {
                Stroke::new(2.5, OUTGOING)
            } else {
                Stroke::new(1.0, border)
            };
            let faded = self.selected.is_some() && !selected && !related;
            let dim = |color: Color32| {
                if faded {
                    color.gamma_multiply(0.35)
                } else {
                    color
                }
            };
            let corner = CornerRadius::same((6.0 * self.zoom).min(20.0) as u8);
            painter.rect_filled(area, corner, visuals.panel_fill);
            painter.rect_filled(area, corner, dim(fill));
            let border = Stroke::new(border.width, dim(border.color));
            painter.rect_stroke(area, corner, border, StrokeKind::Inside);
            // Text below this size is unreadable noise.
            if font_size >= 5.0 {
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    label(&info.name),
                    FontId::monospace(font_size),
                    dim(visuals.strong_text_color()),
                );
            }
        }
    }
}

fn category_colors(category: NodeCategory) -> (Color32, Color32) {
    match category {
        NodeCategory::Function => (
            Color32::from_rgb(36, 52, 78),
            Color32::from_rgb(90, 125, 180),
        ),
        NodeCategory::Method => (
            Color32::from_rgb(58, 42, 78),
            Color32::from_rgb(140, 105, 180),
        ),
        NodeCategory::EntryPoint => (
            Color32::from_rgb(34, 68, 52),
            Color32::from_rgb(90, 165, 125),
        ),
        NodeCategory::External => (Color32::from_rgb(42, 42, 42), Color32::from_gray(110)),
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
