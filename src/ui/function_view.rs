//! Functions mode: a searchable list, a gallery of cards and one page per
//! function with its neighborhood, signature, relationships and source.

use codeatlas::graph::{
    CodeGraph, EdgeKind, Neighbor, NodeCategory, category_colors, edge_color, neighbors, node_text,
    petgraph::{Direction, graph::NodeIndex},
};
use codeatlas::{i18n::tr, trf};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, pos2, vec2,
};

use super::{inspector, zoom};
use crate::app::{Action, Document, ViewMode};
use crate::editor::source_view::{highlight_color, scaled};

const CARD: egui::Vec2 = vec2(270.0, 92.0);
/// Neighbors drawn per side; the tables below list all of them.
const MAX_DRAWN: usize = 8;
const ROW: f32 = 46.0;
const CODE_HEIGHT: f32 = 380.0;

/// Nodes with a page of their own that match the search text.
fn listed(graph: &CodeGraph, search: &str) -> Vec<NodeIndex> {
    let needle = search.trim().to_lowercase();
    graph
        .node_indices()
        .filter(|&n| graph[n].category != NodeCategory::External)
        .filter(|&n| graph[n].name.to_lowercase().contains(&needle))
        .collect()
}

fn signature_text(document: &Document, node: NodeIndex) -> String {
    let info = &document.graph[node];
    if info.category == NodeCategory::EntryPoint {
        info.name.clone()
    } else {
        format!("{}({})", info.name, info.parameters.join(", "))
    }
}

/// How many distinct functions call this one, and how many it calls.
fn call_counts(graph: &CodeGraph, node: NodeIndex) -> (usize, usize) {
    let count = |direction| {
        neighbors(graph, node, direction)
            .iter()
            .filter(|n| n.kinds.contains(&EdgeKind::Call))
            .count()
    };
    (count(Direction::Incoming), count(Direction::Outgoing))
}

fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// Left panel: search box and the list of functions.
pub fn list(ui: &mut egui::Ui, document: &mut Document) -> Option<Action> {
    let mut action = None;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.strong(tr("List", "Lista"));
        zoom::buttons(ui, &mut document.zoom.list);
    });
    zoom::apply(ui, document.zoom.list);
    ui.add(
        egui::TextEdit::singleline(&mut document.search)
            .hint_text(tr("Search functions…", "Buscar funciones…"))
            .desired_width(f32::INFINITY),
    );
    let selected = document.view.selected;
    if ui
        .selectable_label(
            selected.is_none(),
            tr("All functions", "Todas las funciones"),
        )
        .clicked()
    {
        action = Some(Action::Overview);
    }
    ui.separator();
    let nodes = listed(&document.graph, &document.search);
    if nodes.is_empty() {
        ui.weak(tr("No matches.", "Sin resultados."));
    }
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        height,
        nodes.len(),
        |ui, rows| {
            for &node in &nodes[rows] {
                let info = &document.graph[node];
                let color = category_colors(info.category, ui.visuals().dark_mode).1;
                ui.horizontal(|ui| {
                    ui.colored_label(color, "●");
                    let text = RichText::new(shorten(&info.name, 34)).monospace();
                    if ui.selectable_label(selected == Some(node), text).clicked() {
                        action = Some(Action::Open(node));
                    }
                });
            }
        },
    );
    action
}

/// Central area of functions mode.
pub fn show(ui: &mut egui::Ui, document: &mut Document) -> Option<Action> {
    match document.view.selected {
        Some(node) => page(ui, document, node),
        None => gallery(ui, document),
    }
}

fn gallery(ui: &mut egui::Ui, document: &mut Document) -> Option<Action> {
    let nodes = listed(&document.graph, &document.search);
    ui.horizontal(|ui| {
        ui.heading(trf!("Functions ({})", "Funciones ({})", nodes.len()));
        zoom::buttons(ui, &mut document.zoom.page);
    });
    let factor = document.zoom.page;
    zoom::apply(ui, factor);
    ui.weak(tr(
        "Click a card to open it.",
        "Haz clic en una tarjeta para abrirla.",
    ));
    ui.add_space(8.0);
    let mut action = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 12.0) * factor;
                for node in nodes {
                    if card(ui, document, node).clicked() {
                        action = Some(Action::Open(node));
                    }
                }
            });
        });
    action
}

fn card(ui: &mut egui::Ui, document: &Document, node: NodeIndex) -> egui::Response {
    let z = document.zoom.page;
    let (rect, response) = ui.allocate_exact_size(CARD * z, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let info = &document.graph[node];
    let (fill, accent) = category_colors(info.category, ui.visuals().dark_mode);
    let painter = ui.painter_at(rect);
    let corner = CornerRadius::same(10);
    let background = if response.hovered() {
        fill
    } else {
        ui.visuals().faint_bg_color
    };
    painter.rect_filled(rect, corner, background);
    painter.rect_filled(
        Rect::from_min_size(rect.min, vec2(5.0 * z, rect.height())),
        corner,
        accent,
    );
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(1.0, accent.gamma_multiply(0.6)),
        StrokeKind::Inside,
    );
    let left = rect.left() + 16.0 * z;
    let line = |y: f32, text: String, font: FontId, color: Color32| {
        painter.text(
            pos2(left, rect.top() + y * z),
            Align2::LEFT_TOP,
            text,
            font,
            color,
        );
    };
    let strong = ui.visuals().strong_text_color();
    let weak = ui.visuals().weak_text_color();
    line(
        10.0,
        shorten(&info.name, 28),
        FontId::monospace(15.0 * z),
        strong,
    );
    line(
        33.0,
        shorten(&format!("({})", info.parameters.join(", ")), 36),
        FontId::monospace(11.0 * z),
        weak,
    );
    let place = info.location.map_or_else(String::new, |at| {
        trf!(
            " · lines {}–{}",
            " · líneas {}–{}",
            at.start_line,
            at.end_line
        )
    });
    line(
        50.0,
        format!("{}{place}", info.category),
        FontId::proportional(12.0 * z),
        weak,
    );
    let (callers, callees) = call_counts(&document.graph, node);
    line(
        69.0,
        trf!(
            "called by {} · calls {}",
            "la llaman {} · llama a {}",
            callers,
            callees
        ),
        FontId::proportional(12.0 * z),
        edge_color(EdgeKind::Call, ui.visuals().dark_mode),
    );
    response.on_hover_text(signature_text(document, node))
}

/// A titled, framed block that spans the available width.
fn section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style())
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(10)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong(title);
            ui.add_space(6.0);
            content(ui);
        });
    ui.add_space(10.0);
}

fn page(ui: &mut egui::Ui, document: &mut Document, node: NodeIndex) -> Option<Action> {
    ui.horizontal(|ui| zoom::buttons(ui, &mut document.zoom.page));
    zoom::apply(ui, document.zoom.page);
    let mut action = header(ui, document, node);
    ui.add_space(8.0);
    // The bar gets its own space instead of covering the cards.
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        // Each function starts scrolled to the top.
        .id_salt(node)
        .show(ui, |ui| {
            section(ui, tr("Neighborhood", "Vecindario"), |ui| {
                if let Some(other) = diagram(ui, document, node) {
                    action = Some(Action::Open(other));
                }
            });
            section(ui, tr("Details", "Detalles"), |ui| {
                ui.columns(3, |columns| {
                    if document.graph[node].category == NodeCategory::External {
                        columns[0].weak(tr(
                            "Not resolved to a function in this file.",
                            "No corresponde a ninguna función de este archivo.",
                        ));
                    }
                    inspector::signature(&mut columns[0], document, node, &mut action, None);
                    for (column, direction) in [(1, Direction::Incoming), (2, Direction::Outgoing)]
                    {
                        inspector::relations(
                            &mut columns[column],
                            document,
                            node,
                            direction,
                            &mut action,
                        );
                    }
                });
            });
            if let Some(location) = document.graph[node].location {
                section(ui, tr("Source", "Código"), |ui| {
                    code(ui, document, location.start_line, location.end_line);
                });
            }
        });
    action
}

fn header(ui: &mut egui::Ui, document: &Document, node: NodeIndex) -> Option<Action> {
    let info = &document.graph[node];
    let (fill, accent) = category_colors(info.category, ui.visuals().dark_mode);
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(tr("← All functions", "← Todas las funciones"))
            .clicked()
        {
            action = Some(Action::Overview);
        }
        if ui
            .button(tr("Show in 2D graph", "Ver en el grafo 2D"))
            .clicked()
        {
            action = Some(Action::SetMode(ViewMode::Flat));
        }
        if ui
            .button(tr("Show in 3D graph", "Ver en el grafo 3D"))
            .clicked()
        {
            action = Some(Action::SetMode(ViewMode::Space));
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(&info.name)
                .size(26.0 * document.zoom.page)
                .monospace()
                .strong(),
        );
        egui::Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, accent))
            .corner_radius(8)
            .inner_margin(vec2(8.0, 3.0))
            .show(ui, |ui| ui.label(info.category.to_string()));
        if let Some(at) = info.location {
            ui.weak(trf!(
                "lines {}–{}",
                "líneas {}–{}",
                at.start_line,
                at.end_line
            ));
        }
        if info.partial {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr("partial: syntax errors", "parcial: errores de sintaxis"),
            );
        }
    });
    ui.monospace(shorten(&signature_text(document, node), 160));
    action
}

/// Draws callers on the left, the function in the middle and callees on the
/// right. Returns the neighbor that was clicked.
fn diagram(ui: &mut egui::Ui, document: &Document, node: NodeIndex) -> Option<NodeIndex> {
    let graph = &document.graph;
    let z = document.zoom.page;
    let row = ROW * z;
    let incoming = neighbors(graph, node, Direction::Incoming);
    let outgoing = neighbors(graph, node, Direction::Outgoing);
    if incoming.is_empty() && outgoing.is_empty() {
        ui.weak(tr(
            "Nothing in this file connects to it.",
            "Nada en este archivo se conecta con ella.",
        ));
        return None;
    }
    let rows = incoming.len().max(outgoing.len()).clamp(1, MAX_DRAWN);
    let height = rows as f32 * row + 40.0 * z;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let width = ((rect.width() * 0.26).clamp(110.0, 240.0) * z).min(rect.width() * 0.3);
    let size = vec2(width, 32.0 * z);
    let center = Rect::from_center_size(rect.center(), vec2(width, 44.0 * z));
    let weak = ui.visuals().weak_text_color();
    for (x, align, text) in [
        (rect.left(), Align2::LEFT_TOP, tr("Comes from", "Viene de")),
        (rect.right(), Align2::RIGHT_TOP, tr("Goes to", "Va a")),
    ] {
        painter.text(
            pos2(x, rect.top()),
            align,
            text,
            FontId::proportional(12.0 * z),
            weak,
        );
    }

    let mut clicked = None;
    let mut side = |list: &[Neighbor], left: bool| {
        let shown = list.len().min(MAX_DRAWN);
        let top = rect.center().y - shown as f32 * row / 2.0 + row / 2.0;
        let x = if left {
            rect.left() + width / 2.0
        } else {
            rect.right() - width / 2.0
        };
        for (i, neighbor) in list.iter().take(shown).enumerate() {
            let y = top + i as f32 * row;
            let area = Rect::from_center_size(pos2(x, y), size);
            for kind in &neighbor.kinds {
                // Values returned by a callee travel back towards the center.
                let lane = match kind {
                    EdgeKind::Call => -7.0,
                    EdgeKind::DataFlow => 0.0,
                    EdgeKind::Return => 7.0,
                };
                let (from, to) = if left {
                    (area.right_center(), center.left_center())
                } else {
                    (center.right_center(), area.left_center())
                };
                curve(
                    &painter,
                    from + vec2(0.0, lane),
                    to + vec2(0.0, lane),
                    edge_color(*kind, ui.visuals().dark_mode),
                    neighbor.resolved,
                );
            }
            let id = ui.scope_id().with(("neighbor", left, i));
            let response = ui.interact(area, id, Sense::click());
            let info = &graph[neighbor.node];
            block(
                &painter,
                area,
                &info.name,
                info.category,
                response.hovered(),
                z,
            );
            let tip = trf!("{} (line {})", "{} (línea {})", info.name, neighbor.line);
            if response.on_hover_text(tip).clicked() {
                clicked = Some(neighbor.node);
            }
        }
        if list.len() > shown {
            painter.text(
                pos2(x, top + shown as f32 * row - row / 2.0),
                Align2::CENTER_TOP,
                trf!("+{} more below", "+{} más abajo", list.len() - shown),
                FontId::proportional(12.0 * z),
                weak,
            );
        }
    };
    side(&incoming, true);
    side(&outgoing, false);
    block(
        &painter,
        center,
        &graph[node].name,
        graph[node].category,
        true,
        z,
    );
    painter.rect_stroke(
        center,
        CornerRadius::same(8),
        Stroke::new(2.0, ui.visuals().strong_text_color()),
        StrokeKind::Outside,
    );
    clicked
}

fn block(
    painter: &egui::Painter,
    area: Rect,
    name: &str,
    category: NodeCategory,
    lit: bool,
    z: f32,
) {
    let dark = painter.ctx().theme() == egui::Theme::Dark;
    let (fill, border) = category_colors(category, dark);
    let corner = CornerRadius::same(8);
    let fill = if lit { fill } else { fill.gamma_multiply(0.75) };
    painter.rect_filled(area, corner, fill);
    painter.rect_stroke(area, corner, Stroke::new(1.0, border), StrokeKind::Inside);
    let max = ((area.width() - 12.0) / (7.5 * z)) as usize;
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        shorten(name, max),
        FontId::monospace(12.0 * z),
        node_text(dark),
    );
}

fn curve(painter: &egui::Painter, from: Pos2, to: Pos2, color: Color32, resolved: bool) {
    let reach = vec2((to.x - from.x) * 0.5, 0.0);
    let control = [from, from + reach, to - reach, to];
    let points: Vec<Pos2> = (0..=20)
        .map(|i| {
            let t = i as f32 / 20.0;
            let u = 1.0 - t;
            (control[0].to_vec2() * (u * u * u)
                + control[1].to_vec2() * (3.0 * u * u * t)
                + control[2].to_vec2() * (3.0 * u * t * t)
                + control[3].to_vec2() * (t * t * t))
                .to_pos2()
        })
        .collect();
    let stroke = Stroke::new(1.6, color);
    if resolved {
        painter.add(Shape::line(points, stroke));
    } else {
        painter.extend(Shape::dashed_line(&points, stroke, 6.0, 4.0));
    }
    painter.add(Shape::convex_polygon(
        vec![to, to + vec2(-7.0, -3.5), to + vec2(-7.0, 3.5)],
        color,
        Stroke::NONE,
    ));
}

/// Only the lines of the function.
fn code(ui: &mut egui::Ui, document: &mut Document, first: usize, last: usize) {
    let jump = document.source.take_jump();
    let highlighted = document.source.highlighted();
    let lines = document.source.lines(first, last);
    let z = document.zoom.page;
    let row_height = ui.fonts_mut(|f| f.row_height(&FontId::monospace(13.0 * z)));
    let mut area = egui::ScrollArea::both()
        .id_salt("function_code")
        .max_height(CODE_HEIGHT * z)
        // Inside the page scroll area there is no height left to shrink to.
        .min_scrolled_height(CODE_HEIGHT * z);
    if let Some(line) = jump {
        let stride = row_height + ui.spacing().item_spacing.y;
        area = area.vertical_scroll_offset(line.saturating_sub(first + 2) as f32 * stride);
    }
    area.show_rows(ui, row_height, lines.len(), |ui, rows| {
        for index in rows {
            let number = first + index;
            let marked = highlighted.is_some_and(|(a, b)| (a..=b).contains(&number));
            let background = ui.painter().add(Shape::Noop);
            let response = ui.add(
                egui::Label::new(scaled(&lines[index], z)).wrap_mode(egui::TextWrapMode::Extend),
            );
            if marked {
                let mut rect = response.rect;
                rect.max.x = ui.clip_rect().max.x;
                ui.painter().set(
                    background,
                    Shape::rect_filled(rect, 0.0, highlight_color(ui.visuals())),
                );
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn document(file: &str) -> Document {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        Document::open(path, 0).expect("fixture opens")
    }

    fn render(document: &mut Document, width: f32) {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 700.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            egui::Panel::left("list").show(ui, |ui| list(ui, document));
            egui::CentralPanel::default().show(ui, |ui| show(ui, document));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn lists_local_functions_and_searches_them() {
        let document = document("examples/library.js");
        let all = listed(&document.graph, "");
        assert!(
            all.iter()
                .all(|&n| document.graph[n].category != NodeCategory::External)
        );
        let found = listed(&document.graph, " LEND ");
        assert_eq!(found.len(), 1);
        assert_eq!(document.graph[found[0]].name, "lend");
        assert_eq!(call_counts(&document.graph, found[0]), (1, 4));
    }

    #[test]
    fn gallery_and_every_page_render() {
        for file in [
            "examples/library.js",
            "tests/fixtures/example.py",
            "tests/fixtures/empty.js",
            "tests/fixtures/invalid.js",
        ] {
            let mut document = document(file);
            render(&mut document, 1200.0);
            for node in document.graph.node_indices().collect::<Vec<_>>() {
                document.perform(Action::Open(node));
                render(&mut document, 1200.0);
                render(&mut document, 600.0);
                document.zoom.page = 2.0;
                document.zoom.list = 0.7;
                render(&mut document, 600.0);
            }
        }
    }

    #[test]
    fn a_line_outside_the_open_function_moves_to_the_graph() {
        let mut document = document("examples/library.js");
        let lend = listed(&document.graph, "lend")[0];
        document.perform(Action::Open(lend));
        assert_eq!(document.mode, ViewMode::Functions);
        let inside = document.graph[lend].location.unwrap();
        document.perform(Action::Reveal(inside));
        assert_eq!(document.mode, ViewMode::Functions);
        let other = listed(&document.graph, "main")[0];
        document.perform(Action::Reveal(document.graph[other].location.unwrap()));
        assert_eq!(document.mode, ViewMode::Flat);
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    use std::time::Instant;

    #[test]
    #[ignore = "measurement, run with --release -- --ignored --nocapture"]
    fn frame_times_on_a_large_file() {
        for count in [200, 2000] {
            let mut source = String::new();
            for i in 0..count {
                source += &format!(
                    "function f{i}(a) {{ const r = f{}(a); log(r); return r; }}\n",
                    (i + 1) % count
                );
            }
            let path = std::env::temp_dir().join(format!("codeatlas-timing-{count}.js"));
            std::fs::write(&path, source).unwrap();
            let start = Instant::now();
            let mut document = Document::open(path.clone(), 0).unwrap();
            println!("{count} functions: open {:?}", start.elapsed());
            std::fs::remove_file(path).unwrap();

            let ctx = egui::Context::default();
            let log = document
                .graph
                .node_indices()
                .find(|&n| document.graph[n].name == "log")
                .unwrap();
            for (name, action) in [
                ("2D", Action::SetMode(ViewMode::Flat)),
                ("3D", Action::SetMode(ViewMode::Space)),
                ("gallery", Action::SetMode(ViewMode::Functions)),
                ("page", Action::Open(NodeIndex::new(1))),
                ("busiest page", Action::Open(log)),
            ] {
                document.perform(action);
                let mut last = Default::default();
                for _ in 0..4 {
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                        ..Default::default()
                    };
                    let start = Instant::now();
                    let mut output = ctx.run_ui(input, |ui| {
                        if document.mode == ViewMode::Functions {
                            egui::CentralPanel::default().show(ui, |ui| show(ui, &mut document));
                        } else {
                            egui::CentralPanel::default()
                                .show(ui, |ui| document.view.show(ui, &document.graph));
                        }
                    });
                    let _ = ctx.tessellate(std::mem::take(&mut output.shapes), 1.0);
                    last = start.elapsed();
                    output.textures_delta.clear();
                }
                println!("  {name}: {last:?}");
            }
        }
    }
}
