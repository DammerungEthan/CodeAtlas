//! Perspective view of the graph, drawn back to front with `egui::Painter`.

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, FontId, Galley, Mesh, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    Vec2, epaint::Vertex,
};
use petgraph::graph::NodeIndex;

use super::{
    GraphResponse, GraphView, Link, NODE_SIZE, category_colors, dash_length, edge_color, label,
    node_text, paint_legend,
};
use crate::graph::{
    CodeGraph, EdgeKind,
    space::{Face, Side, Vec3, box_faces},
};

const MAX_SEGMENTS: usize = 18;
const MIN_SEGMENTS: usize = 6;
/// With more edges than this, detail nobody can make out is left out.
const CROWDED: usize = 1500;
const GRID_LINES: usize = 12;

/// Thickness of a node block, in world units.
const NODE_DEPTH: f32 = 60.0;
/// World height of the label on a block.
const LABEL_SIZE: f32 = 16.0;
/// Labels are rasterized larger than shown, so slanted letters stay smooth.
const OVERSAMPLE: f32 = 1.5;
/// Close up, letters are enlarged from this size so the font atlas stays small.
const MAX_FONT_SIZE: f32 = 48.0;
/// Smaller than this on screen, a name is not drawn.
const MIN_FONT_SIZE: f32 = 5.0;

fn half_size() -> Vec3 {
    Vec3::new(NODE_SIZE.x / 2.0, NODE_SIZE.y / 2.0, NODE_DEPTH / 2.0)
}

/// A node block as seen this frame.
struct Block {
    center: Vec3,
    /// The faces turned to the viewer and their outlines on screen.
    faces: Vec<(Face, [Pos2; 4])>,
    bounds: Rect,
    depth: f32,
    scale: f32,
}

impl Block {
    fn contains(&self, point: Pos2) -> bool {
        self.faces.iter().any(|(_, quad)| {
            let mut sides = (0..4).map(|i| {
                let (a, b) = (quad[i], quad[(i + 1) % 4]);
                (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x)
            });
            let first = sides.next().unwrap_or(0.0);
            sides.all(|s| s * first >= 0.0)
        })
    }
}

/// Whether a quad is thinner than a couple of points.
fn is_sliver(quad: &[Pos2; 4]) -> bool {
    let (mut twice_area, mut longest) = (0.0, 0.0_f32);
    for i in 0..4 {
        let (a, b) = (quad[i], quad[(i + 1) % 4]);
        twice_area += a.x * b.y - b.x * a.y;
        longest = longest.max(a.distance(b));
    }
    twice_area.abs() / 2.0 < longest * 2.0
}

/// A filled face with its border. egui joins the corners of a polygon with
/// miters of unlimited length, which shoot far out of a face seen at a slant, so
/// the fill has no joins and each side of the border is drawn on its own.
fn face_shapes(quad: &[Pos2; 4], fill: Color32, border: Stroke) -> Vec<Shape> {
    let mut mesh = Mesh::default();
    for &corner in quad {
        mesh.colored_vertex(corner, fill);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    let mut shapes = vec![Shape::mesh(mesh)];
    for (i, &corner) in quad.iter().enumerate() {
        shapes.push(Shape::line_segment([corner, quad[(i + 1) % 4]], border));
        // Rounds the joint, which thick borders would otherwise leave notched.
        if border.width > 1.5 {
            shapes.push(Shape::circle_filled(
                corner,
                border.width / 2.0,
                border.color,
            ));
        }
    }
    shapes
}

/// Mixes two opaque colors.
fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) as u8;
    Color32::from_rgb(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
    )
}

enum Item<'a> {
    Edge(&'a Link, Vec<Pos2>),
    Node(NodeIndex, &'a Block),
}

impl GraphView {
    fn project(&self, rect: Rect, point: Vec3) -> Option<(Pos2, f32, f32)> {
        self.camera
            .project(point, rect.height())
            .map(|p| (rect.center() + egui::vec2(p.x, p.y), p.depth, p.scale))
    }

    fn node_block(&self, rect: Rect, node: NodeIndex) -> Option<Block> {
        let center = self.positions3[node.index()];
        let (_, depth, scale) = self.project(rect, center)?;
        // Blocks have a fixed size in the scene: a size kept on screen would
        // make them pile up when zooming out.
        let half = half_size();
        let eye = self.camera.eye();
        let mut faces = Vec::with_capacity(3);
        let mut bounds = Rect::NOTHING;
        for face in box_faces(center, half) {
            if !face.faces(eye) {
                continue;
            }
            let mut quad = [Pos2::ZERO; 4];
            for (screen, corner) in quad.iter_mut().zip(face.corners) {
                *screen = self.project(rect, corner)?.0;
                bounds.extend_with(*screen);
            }
            // A face seen edge-on is a sliver whose outline grows long spikes.
            if !is_sliver(&quad) {
                faces.push((face, quad));
            }
        }
        Some(Block {
            center,
            faces,
            bounds,
            depth,
            scale,
        })
    }

    /// Whether a node stands out from the rest around the focused one.
    fn highlighted(
        focus: Option<NodeIndex>,
        related: &(Vec<bool>, Vec<bool>),
        node: NodeIndex,
    ) -> bool {
        focus == Some(node) || related.0[node.index()] || related.1[node.index()]
    }

    /// The frontmost node under the pointer.
    fn hit_space(&self, graph: &CodeGraph, rect: Rect, pointer: Pos2) -> Option<NodeIndex> {
        let related = self.related(graph);
        graph
            .node_indices()
            .filter(|&n| self.visible(graph, n))
            .filter_map(|n| self.node_block(rect, n).map(|b| (n, b)))
            .filter(|(_, b)| b.contains(pointer))
            .min_by(|a, b| {
                let above = |n| Self::highlighted(self.selected, &related, n);
                above(b.0)
                    .cmp(&above(a.0))
                    .then(a.1.depth.total_cmp(&b.1.depth))
            })
            .map(|(n, _)| n)
    }

    pub(super) fn show_space(&mut self, ui: &mut egui::Ui, graph: &CodeGraph) -> GraphResponse {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if self.fit3_requested {
            let points: Vec<Vec3> = graph
                .node_indices()
                .filter(|&n| self.visible(graph, n))
                .flat_map(|n| box_faces(self.positions3[n.index()], half_size()))
                .flat_map(|face| face.corners)
                .collect();
            let margin = (24.0, 36.0);
            self.camera
                .fit(&points, margin, rect.width(), rect.height());
            self.fit3_requested = false;
        }
        if let Some(nodes) = self.take_focus(graph) {
            let points: Vec<Vec3> = nodes
                .iter()
                .flat_map(|n| box_faces(self.positions3[n.index()], half_size()))
                .flat_map(|face| face.corners)
                .collect();
            self.camera
                .fit(&points, (40.0, 40.0), rect.width(), rect.height());
        }
        let result = self.interact_space(ui, graph, rect, &response);
        let hovered = response
            .hover_pos()
            .filter(|_| !response.dragged())
            .and_then(|p| self.hit_space(graph, rect, p));
        // Pointing at a node previews its connections until one is selected.
        self.paint_space(ui, graph, rect, self.selected.or(hovered));
        if let Some(node) = hovered {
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
                if let Some((_, _, scale)) = self.project(rect, self.positions3[node.index()]) {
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
            let factor = ui.input(|i| {
                i.zoom_delta() * (i.smooth_scroll_delta().y * 0.002 * self.style.wheel).exp()
            });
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
        let floor = self.positions3.iter().fold(f32::MIN, |low, p| low.max(p.y)) + 110.0;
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

    /// Screen points and mean depth of an edge bent to its own side, or `None`
    /// when no part of it can be seen.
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
        // The curve stays inside the hull of these four, so they tell whether it
        // can be seen and about how long it is, before sampling it.
        let hull = [
            self.project(rect, from)?.0,
            self.project(rect, a)?.0,
            self.project(rect, b)?.0,
            self.project(rect, to)?.0,
        ];
        if !Rect::from_points(&hull).expand(8.0).intersects(rect) {
            return None;
        }
        let length: f32 = hull.windows(2).map(|p| p[0].distance(p[1])).sum();
        let most = if self.links.len() > CROWDED {
            MIN_SEGMENTS + 2
        } else {
            MAX_SEGMENTS
        };
        let segments = ((length / 16.0) as usize).clamp(MIN_SEGMENTS, most);
        let mut points = Vec::with_capacity(segments + 1);
        let mut depth = 0.0;
        for i in 0..=segments {
            let t = i as f32 / segments as f32;
            let u = 1.0 - t;
            let p = from * (u * u * u)
                + a * (3.0 * u * u * t)
                + b * (3.0 * u * t * t)
                + to * (t * t * t);
            let (screen, d, _) = self.project(rect, p)?;
            points.push(screen);
            depth += d;
        }
        Some((points, depth / (segments + 1) as f32))
    }

    fn paint_space(&self, ui: &egui::Ui, graph: &CodeGraph, rect: Rect, focus: Option<NodeIndex>) {
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        if self.floor {
            let grid = if visuals.dark_mode {
                Color32::from_white_alpha(12)
            } else {
                Color32::from_black_alpha(28)
            };
            self.paint_floor(&painter, rect, grid);
        }

        let crowded = self.links.len() > CROWDED;
        let related = self.related_to(graph, focus);
        let touches_focus = |link: &Link| self.touches(focus, &related, link);
        let (into, out) = self.related_colors();
        let blocks: Vec<Option<Block>> = graph
            .node_indices()
            .map(|n| {
                self.visible(graph, n)
                    .then(|| self.node_block(rect, n))
                    .flatten()
            })
            .collect();
        // Every label is laid out before any is drawn: laying out can grow the
        // font atlas, which changes the texture coordinates.
        let labels: Vec<Option<Arc<Galley>>> = graph
            .node_indices()
            .map(|n| {
                let block = blocks[n.index()].as_ref()?;
                let shown = LABEL_SIZE * block.scale;
                let size = (shown * OVERSAMPLE).round().min(MAX_FONT_SIZE);
                (shown >= MIN_FONT_SIZE && block.bounds.intersects(rect)).then(|| {
                    painter.layout_no_wrap(
                        label(&graph[n].name),
                        FontId::monospace(size),
                        Color32::WHITE,
                    )
                })
            })
            .collect();
        let atlas = ui.ctx().fonts(|f| f.font_image_resolution());
        let mut items: Vec<(f32, Item<'_>)> = Vec::new();
        for link in &self.links {
            if self.filters.shows(link.kind)
                && self.visible(graph, link.from)
                && self.visible(graph, link.to)
                && let Some((points, depth)) = self.edge_path(rect, link)
            {
                // Never painted over the nodes it joins.
                let ends = [link.from, link.to]
                    .map(|n| blocks[n.index()].as_ref().map_or(depth, |b| b.depth));
                items.push((
                    depth.max(ends[0]).max(ends[1]) + 0.5,
                    Item::Edge(link, points),
                ));
            }
        }
        for node in graph.node_indices() {
            if let Some(block) = &blocks[node.index()]
                && block.bounds.intersects(rect)
            {
                items.push((block.depth, Item::Node(node, block)));
            }
        }
        // What belongs to the focused node is drawn over everything else.
        let above = |item: &Item<'_>| match item {
            Item::Edge(link, _) => touches_focus(link),
            Item::Node(node, _) => Self::highlighted(focus, &related, *node),
        };
        items.sort_by(|a, b| above(&a.1).cmp(&above(&b.1)).then(b.0.total_cmp(&a.0)));
        let (incoming, outgoing) = &related;

        let (near, far) = items.iter().fold((f32::MAX, f32::MIN), |(n, f), (d, _)| {
            (n.min(*d), f.max(*d))
        });
        // Things farther away fade, which reinforces the perspective.
        // Less on a light background, where faded blocks would hide their names.
        let most = if visuals.dark_mode { 0.55 } else { 0.15 };
        let fade = |depth: f32| 1.0 - most * ((depth - near) / (far - near).max(1.0));

        for (depth, item) in items {
            match item {
                Item::Edge(link, points) => {
                    let touches = touches_focus(link);
                    let mut strength = fade(depth);
                    if focus.is_some() {
                        strength = if touches { 1.0 } else { self.style.fade * 0.3 };
                    }
                    let color =
                        edge_color(link.kind, visuals.dark_mode).gamma_multiply(strength * 0.85);
                    // Lines and arrows shrink with distance, like what they join.
                    let near_end = blocks[link.to.index()]
                        .as_ref()
                        .map_or(1.0, |b| b.scale.clamp(0.3, 1.0));
                    let width = if touches { 2.6 } else { 1.4 } * self.style.edge_width;
                    let stroke = Stroke::new(width * near_end.max(0.6), color);
                    // Arrowhead halfway, where no node can hide it.
                    let middle = (points.len() * 11 / 20).max(1);
                    let tip = points[middle];
                    let direction = (tip - points[middle - 1]).normalized();
                    // On a very short edge the arrow would be all there is.
                    let long = points[0].distance(points[points.len() - 1]) > 16.0;
                    if link.resolved {
                        painter.add(Shape::line(points, stroke));
                    } else {
                        // Background edges of a dense graph get fewer, longer dashes.
                        let dash = if crowded && !touches {
                            let ends = points[0].distance(points[points.len() - 1]);
                            dash_length(&points, (ends / 12.0).max(7.0))
                        } else {
                            dash_length(&points, 7.0)
                        };
                        painter.extend(Shape::dashed_line(&points, stroke, dash, dash * 0.7));
                    }
                    if long && (touches || !crowded) && direction != Vec2::ZERO {
                        let size = 9.0 * near_end;
                        let back = tip - direction * size;
                        let side = direction.rot90() * size * 0.5;
                        painter.add(Shape::convex_polygon(
                            vec![tip, back + side, back - side],
                            color,
                            Stroke::NONE,
                        ));
                    }
                }
                Item::Node(node, block) => {
                    let info = &graph[node];
                    let index = node.index();
                    let selected = focus == Some(node);
                    let related = incoming[index] || outgoing[index];
                    let (fill, border) = category_colors(info.category, visuals.dark_mode);
                    let (width, border) = if selected {
                        (3.0, visuals.strong_text_color())
                    } else if incoming[index] {
                        (2.5, into)
                    } else if outgoing[index] {
                        (2.5, out)
                    } else {
                        (1.0, border)
                    };
                    let strength = if focus.is_none() {
                        fade(depth)
                    } else if selected || related {
                        1.0
                    } else {
                        self.style.fade * 0.72
                    };
                    // Blocks stay opaque; fading blends them into the background.
                    let tone = |color| mix(visuals.panel_fill, color, strength);
                    let base = mix(fill, border, 0.15);
                    for (face, quad) in &block.faces {
                        // Light from above makes each side read differently.
                        let lit = match face.side {
                            Side::Top => mix(base, Color32::WHITE, 0.16),
                            Side::Front | Side::Back => base,
                            Side::Left | Side::Right => mix(base, Color32::BLACK, 0.4),
                            Side::Bottom => mix(base, Color32::BLACK, 0.55),
                        };
                        let border = Stroke::new(width, tone(border));
                        painter.extend(face_shapes(quad, tone(lit), border));
                    }
                    if let Some(galley) = &labels[index] {
                        let color = tone(node_text(visuals.dark_mode));
                        self.paint_label(&painter, rect, block, galley, color, atlas);
                    }
                }
            }
        }
        if self.style.legend {
            let corner = rect.left_top() + egui::vec2(10.0, 10.0);
            paint_legend(&painter, corner, Align2::LEFT_TOP, visuals);
        }
        painter.text(
            rect.left_bottom() + egui::vec2(8.0, -8.0),
            Align2::LEFT_BOTTOM,
            crate::i18n::tr(
                "Drag: rotate · Right or Shift drag: move · Scroll: zoom · Double click: open function",
                "Arrastrar: girar · Botón derecho o Mayús: mover · Rueda: zoom · Doble clic: abrir función",
            ),
            FontId::proportional(12.0),
            visuals.weak_text_color(),
        );
    }

    /// Writes the name on the front or back face, in perspective. Seen almost
    /// edge-on it would be unreadable, so then it faces the viewer instead.
    fn paint_label(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        block: &Block,
        galley: &Galley,
        color: Color32,
        atlas: [usize; 2],
    ) {
        // World units per point of the laid out text.
        let font_size = galley.job.sections[0].format.font_id.size;
        let unit = (LABEL_SIZE / font_size).min((NODE_SIZE.x - 14.0) / galley.size().x);
        let readable = block.faces.iter().find(|(face, quad)| {
            matches!(face.side, Side::Front | Side::Back)
                && quad[0].distance(quad[1]) > galley.size().x * unit * block.scale * 0.55
        });
        let Some((face, _)) = readable else {
            let size = (LABEL_SIZE * block.scale).round().min(MAX_FONT_SIZE);
            painter.text(
                block.bounds.center(),
                Align2::CENTER_CENTER,
                &galley.job.text,
                FontId::monospace(size),
                color,
            );
            return;
        };
        let (right, z) = if face.side == Side::Front {
            (1.0, -NODE_DEPTH / 2.0)
        } else {
            (-1.0, NODE_DEPTH / 2.0)
        };
        let origin = block.center + Vec3::new(0.0, 0.0, z);
        let middle = galley.rect.center();
        let mut mesh = Mesh::default();
        for row in &galley.rows {
            let first = mesh.vertices.len() as u32;
            for vertex in &row.visuals.mesh.vertices {
                let offset = (row.pos + vertex.pos.to_vec2()) - middle;
                let at = origin + Vec3::new(offset.x * unit * right, offset.y * unit, 0.0);
                let Some((pos, ..)) = self.project(rect, at) else {
                    return;
                };
                mesh.vertices.push(Vertex {
                    pos,
                    uv: egui::pos2(vertex.uv.x / atlas[0] as f32, vertex.uv.y / atlas[1] as f32),
                    color,
                });
            }
            mesh.indices
                .extend(row.visuals.mesh.indices.iter().map(|i| first + i));
        }
        painter.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analyzer::analyze, graph::build};
    use eframe::egui::epaint::{ClippedShape, TessellationOptions, Tessellator};

    #[test]
    fn borders_stay_on_faces_seen_at_a_slant() {
        // The underside of a wide block seen from just below it.
        let quad = [(40.0, 40.0), (330.0, 44.0), (320.0, 50.0), (75.0, 37.0)]
            .map(|(x, y)| egui::pos2(x, y));
        let allowed = Rect::from_points(&quad).expand(3.0);
        let shapes = face_shapes(&quad, Color32::GRAY, Stroke::new(3.0, Color32::WHITE))
            .into_iter()
            .map(|shape| ClippedShape {
                clip_rect: Rect::EVERYTHING,
                transform_after_tessellation: Default::default(),
                shape,
            })
            .collect();
        let drawn = Tessellator::new(1.0, TessellationOptions::default(), [1, 1], Vec::new())
            .tessellate_shapes(shapes);
        for primitive in drawn {
            let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
                panic!("only meshes are expected");
            };
            for vertex in mesh.vertices {
                assert!(allowed.contains(vertex.pos), "{:?}", vertex.pos);
            }
        }
    }

    /// Zooming has to scale blocks and the gaps between them alike, or they pile
    /// up when zooming out and leave holes when zooming in.
    #[test]
    fn blocks_keep_their_proportion_to_the_graph_at_every_zoom() {
        let source: String = (0..12).map(|i| format!("function f{i}() {{}}\n")).collect();
        let graph = build(&analyze(&source).unwrap());
        let mut view = GraphView::new(&graph);
        view.camera.yaw = 0.0;
        view.camera.pitch = 0.0;
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 500.0));
        // Width of a block compared with the distance between two of them.
        let proportion = |view: &GraphView| {
            let a = view.node_block(rect, NodeIndex::new(0)).expect("seen");
            let b = view.node_block(rect, NodeIndex::new(1)).expect("seen");
            a.bounds.width() / a.bounds.center().distance(b.bounds.center())
        };
        let mut found = Vec::new();
        for distance in [700.0, 1500.0, 6000.0, 20_000.0] {
            view.camera.distance = distance;
            found.push(proportion(&view));
        }
        let (low, high) = found
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), &p| (l.min(p), h.max(p)));
        assert!(high / low < 1.1, "{found:?}");
    }
}
