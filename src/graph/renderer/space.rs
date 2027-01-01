//! Perspective view of the graph, drawn back to front with `egui::Painter`.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Vec2,
};
use petgraph::graph::NodeIndex;

use super::{
    GraphResponse, GraphView, INCOMING, Link, NODE_SIZE, OUTGOING, category_colors, dash_length,
    edge_color, label,
};
use crate::graph::{CodeGraph, EdgeKind, space::Vec3};

const SEGMENTS: usize = 20;
const GRID_LINES: usize = 12;

enum Item<'a> {
    Edge(&'a Link, Vec<Pos2>),
    Node(NodeIndex, Rect, f32),
}

impl GraphView {
    fn project(&self, rect: Rect, point: Vec3) -> Option<(Pos2, f32, f32)> {
        self.camera
            .project(point, rect.height())
            .map(|p| (rect.center() + egui::vec2(p.x, p.y), p.depth, p.scale))
    }

    fn node_rect(&self, rect: Rect, node: NodeIndex) -> Option<(Rect, f32, f32)> {
        let (center, depth, scale) = self.project(rect, self.positions3[node.index()])?;
        // Distant nodes stay legible and close ones do not cover the view.
        let scale = scale.clamp(0.65, 1.8);
        Some((
            Rect::from_center_size(center, NODE_SIZE * scale),
            depth,
            scale,
        ))
    }

    /// Whether a node stands out from the rest because of the selection.
    fn highlighted(&self, related: &(Vec<bool>, Vec<bool>), node: NodeIndex) -> bool {
        self.selected == Some(node) || related.0[node.index()] || related.1[node.index()]
    }

    /// The frontmost node under the pointer.
    fn hit_space(&self, graph: &CodeGraph, rect: Rect, pointer: Pos2) -> Option<NodeIndex> {
        let related = self.related(graph);
        graph
            .node_indices()
            .filter(|&n| self.visible(graph, n))
            .filter_map(|n| self.node_rect(rect, n).map(|(r, depth, _)| (n, r, depth)))
            .filter(|(_, r, _)| r.contains(pointer))
            .min_by(|a, b| {
                let above = |n| self.highlighted(&related, n);
                above(b.0).cmp(&above(a.0)).then(a.2.total_cmp(&b.2))
            })
            .map(|(n, ..)| n)
    }

    pub(super) fn show_space(&mut self, ui: &mut egui::Ui, graph: &CodeGraph) -> GraphResponse {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if self.fit3_requested {
            let points: Vec<Vec3> = graph
                .node_indices()
                .filter(|&n| self.visible(graph, n))
                .map(|n| self.positions3[n.index()])
                .collect();
            let margin = (NODE_SIZE.x / 2.0 + 20.0, NODE_SIZE.y / 2.0 + 30.0);
            self.camera
                .fit(&points, margin, rect.width(), rect.height());
            self.fit3_requested = false;
        }
        let result = self.interact_space(ui, graph, rect, &response);
        self.paint_space(ui, graph, rect);
        if let Some(node) = response
            .hover_pos()
            .and_then(|p| self.hit_space(graph, rect, p))
        {
            response.on_hover_text_at_pointer(&graph[node].name);
        }
        result
    }

    fn interact_space(
        &mut self,
        ui: &egui::Ui,
        graph: &CodeGraph,
        rect: Rect,
        response: &egui::Response,
    ) -> GraphResponse {
        let mut result = GraphResponse::default();
        let shift = ui.input(|i| i.modifiers.shift);
        if response.drag_started() {
            self.dragged = response
                .drag_started_by(PointerButton::Primary)
                .then(|| ui.input(|i| i.pointer.press_origin()))
                .flatten()
                .filter(|_| !shift)
                .and_then(|p| self.hit_space(graph, rect, p));
        }
        if response.dragged() {
            let delta = response.drag_delta();
            if let Some(node) = self.dragged {
                // Moves the node in the plane facing the camera.
                if let Some((_, _, scale)) = self.node_rect(rect, node) {
                    let world = self.camera.unrotate(Vec3::new(delta.x, delta.y, 0.0));
                    let position = &mut self.positions3[node.index()];
                    *position = *position + world * (1.0 / scale.max(1e-3));
                }
            } else if shift
                || response.dragged_by(PointerButton::Secondary)
                || response.dragged_by(PointerButton::Middle)
            {
                self.camera.pan(delta.x, delta.y, rect.height());
            } else {
                self.camera.orbit(delta.x * 0.008, delta.y * 0.008);
            }
        }
        if response.drag_stopped() {
            self.dragged = None;
        }
        if response.hovered() {
            let factor = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta().y * 0.002).exp());
            if factor != 1.0 {
                self.camera.zoom(factor);
            }
        }
        if response.clicked() {
            let clicked = response
                .interact_pointer_pos()
                .and_then(|p| self.hit_space(graph, rect, p));
            if response.double_clicked() {
                result.open = clicked;
            }
            if clicked != self.selected {
                self.selected = clicked;
                result.selection_changed = true;
            }
        }
        result
    }

    /// A floor below the graph, which makes depth and rotation readable.
    fn paint_floor(&self, painter: &egui::Painter, rect: Rect, color: Color32) {
        let Some(&first) = self.positions3.first() else {
            return;
        };
        let (low, high) = self
            .positions3
            .iter()
            .fold((first, first), |(low, high), p| {
                (
                    Vec3::new(low.x.min(p.x), 0.0, low.z.min(p.z)),
                    Vec3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z)),
                )
            });
        let floor = high.y + 110.0;
        let (x0, x1) = (low.x - 200.0, high.x + 200.0);
        let (z0, z1) = (low.z - 250.0, high.z + 250.0);
        let line = |from: Vec3, to: Vec3| {
            // Split so that a line crossing the camera keeps its visible part.
            let mut previous = None;
            for i in 0..=8 {
                let point = self.project(rect, from + (to - from) * (i as f32 / 8.0));
                if let (Some(a), Some((b, ..))) = (previous, point) {
                    painter.line_segment([a, b], Stroke::new(1.0, color));
                }
                previous = point.map(|p| p.0);
            }
        };
        for i in 0..=GRID_LINES {
            let t = i as f32 / GRID_LINES as f32;
            let x = x0 + (x1 - x0) * t;
            let z = z0 + (z1 - z0) * t;
            line(Vec3::new(x, floor, z0), Vec3::new(x, floor, z1));
            line(Vec3::new(x0, floor, z), Vec3::new(x1, floor, z));
        }
    }

    /// Screen points and mean depth of an edge bent to its own side.
    fn edge_path(&self, rect: Rect, link: &Link) -> Option<(Vec<Pos2>, f32)> {
        let from = self.positions3[link.from.index()];
        let to = self.positions3[link.to.index()];
        let (bend, loop_out) = match link.kind {
            EdgeKind::Call => (18.0, 110.0),
            EdgeKind::DataFlow => (60.0, 150.0),
            EdgeKind::Return => (-55.0, 190.0),
        };
        let (a, b) = if link.from == link.to {
            (
                from + Vec3::new(-loop_out, -loop_out, 0.0),
                from + Vec3::new(loop_out, -loop_out, 0.0),
            )
        } else {
            let direction = to - from;
            let up = Vec3::new(0.0, -1.0, 0.0);
            // Perpendicular to the edge and as upright as possible.
            let side = direction
                .cross(up)
                .cross(direction)
                .normalized_or(Vec3::new(0.0, 0.0, 1.0));
            let middle = (from + to) * 0.5 + side * bend;
            (middle, middle)
        };
        let mut points = Vec::with_capacity(SEGMENTS + 1);
        let mut depth = 0.0;
        for i in 0..=SEGMENTS {
            let t = i as f32 / SEGMENTS as f32;
            let u = 1.0 - t;
            let p = from * (u * u * u)
                + a * (3.0 * u * u * t)
                + b * (3.0 * u * t * t)
                + to * (t * t * t);
            let (screen, d, _) = self.project(rect, p)?;
            points.push(screen);
            depth += d;
        }
        Some((points, depth / (SEGMENTS + 1) as f32))
    }

    fn paint_space(&self, ui: &egui::Ui, graph: &CodeGraph, rect: Rect) {
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        self.paint_floor(&painter, rect, Color32::from_white_alpha(12));

        let (incoming, outgoing) = self.related(graph);
        let mut items: Vec<(f32, Item<'_>)> = Vec::new();
        for link in &self.links {
            if self.filters.shows(link.kind)
                && self.visible(graph, link.from)
                && self.visible(graph, link.to)
                && let Some((points, depth)) = self.edge_path(rect, link)
            {
                // Never painted over the nodes it joins.
                let ends = [link.from, link.to]
                    .map(|n| self.node_rect(rect, n).map_or(depth, |(_, d, _)| d));
                items.push((
                    depth.max(ends[0]).max(ends[1]) + 0.5,
                    Item::Edge(link, points),
                ));
            }
        }
        for node in graph.node_indices().filter(|&n| self.visible(graph, n)) {
            if let Some((area, depth, scale)) = self.node_rect(rect, node) {
                items.push((depth, Item::Node(node, area, scale)));
            }
        }
        let related = (incoming, outgoing);
        let above = |item: &Item<'_>| match item {
            Item::Edge(link, _) => self
                .selected
                .is_some_and(|s| s == link.from || s == link.to),
            Item::Node(node, ..) => self.highlighted(&related, *node),
        };
        items.sort_by(|a, b| above(&a.1).cmp(&above(&b.1)).then(b.0.total_cmp(&a.0)));
        let (incoming, outgoing) = related;

        let (near, far) = items.iter().fold((f32::MAX, f32::MIN), |(n, f), (d, _)| {
            (n.min(*d), f.max(*d))
        });
        // Things farther away fade, which reinforces the perspective.
        let fade = |depth: f32| 1.0 - 0.55 * ((depth - near) / (far - near).max(1.0));

        for (depth, item) in items {
            match item {
                Item::Edge(link, points) => {
                    let touches = self
                        .selected
                        .is_some_and(|s| s == link.from || s == link.to);
                    let mut strength = fade(depth);
                    if self.selected.is_some() {
                        strength = if touches { 1.0 } else { 0.1 };
                    }
                    let color = edge_color(link.kind).gamma_multiply(strength * 0.85);
                    let stroke = Stroke::new(if touches { 2.6 } else { 1.4 }, color);
                    // Arrowhead halfway, where no node can hide it.
                    let tip = points[SEGMENTS * 11 / 20];
                    let direction = (tip - points[SEGMENTS * 11 / 20 - 1]).normalized();
                    if link.resolved {
                        painter.add(Shape::line(points, stroke));
                    } else {
                        let dash = dash_length(&points, 7.0);
                        painter.extend(Shape::dashed_line(&points, stroke, dash, dash * 0.7));
                    }
                    if direction != Vec2::ZERO {
                        let size = 9.0;
                        let back = tip - direction * size;
                        let side = direction.rot90() * size * 0.5;
                        painter.add(Shape::convex_polygon(
                            vec![tip, back + side, back - side],
                            color,
                            Stroke::NONE,
                        ));
                    }
                }
                Item::Node(node, area, scale) => {
                    if !area.intersects(rect) {
                        continue;
                    }
                    let info = &graph[node];
                    let index = node.index();
                    let selected = self.selected == Some(node);
                    let related = incoming[index] || outgoing[index];
                    let (fill, border) = category_colors(info.category);
                    let (width, border) = if selected {
                        (3.0, Color32::WHITE)
                    } else if incoming[index] {
                        (2.5, INCOMING)
                    } else if outgoing[index] {
                        (2.5, OUTGOING)
                    } else {
                        (1.0, border)
                    };
                    let strength = if self.selected.is_none() {
                        fade(depth)
                    } else if selected || related {
                        1.0
                    } else {
                        0.25
                    };
                    let corner = CornerRadius::same((9.0 * scale).min(20.0) as u8);
                    // A soft shadow separates the node from what is behind it.
                    painter.rect_filled(
                        area.translate(egui::vec2(0.0, 5.0 * scale)),
                        corner,
                        Color32::from_black_alpha(70),
                    );
                    painter.rect_filled(area, corner, visuals.panel_fill);
                    painter.rect_filled(area, corner, fill.gamma_multiply(strength));
                    painter.rect_stroke(
                        area,
                        corner,
                        Stroke::new(width, border.gamma_multiply(strength)),
                        StrokeKind::Inside,
                    );
                    let font_size = (13.0 * scale).round();
                    if font_size >= 5.0 {
                        painter.text(
                            area.center(),
                            Align2::CENTER_CENTER,
                            label(&info.name),
                            FontId::monospace(font_size),
                            visuals.strong_text_color().gamma_multiply(strength),
                        );
                    }
                }
            }
        }
        painter.text(
            rect.left_bottom() + egui::vec2(8.0, -8.0),
            Align2::LEFT_BOTTOM,
            "Drag: rotate · Right or Shift drag: move · Scroll: zoom · Double click: open function",
            FontId::proportional(12.0),
            visuals.weak_text_color(),
        );
    }
}
