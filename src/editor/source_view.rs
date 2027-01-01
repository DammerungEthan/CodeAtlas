//! Read-only source listing with navigation to a range of lines.

use codeatlas::{analyzer::Language, i18n::tr};
use eframe::egui::{self, Color32, text::LayoutJob};

use super::syntax;

/// Lines kept visible above a jump target.
const CONTEXT_LINES: usize = 3;

/// A copy of a highlighted line with its fonts scaled.
pub fn scaled(job: &LayoutJob, zoom: f32) -> LayoutJob {
    let mut job = job.clone();
    for section in &mut job.sections {
        section.format.font_id.size *= zoom;
    }
    job
}

/// Behind the marked lines.
pub fn highlight_color(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(52, 62, 90)
    } else {
        Color32::from_rgb(205, 220, 250)
    }
}

pub struct SourceView {
    /// Kept to highlight again when the theme changes.
    source: String,
    language: Language,
    light: bool,
    numbers: bool,
    lines: Vec<LayoutJob>,
    /// Inclusive, 1-based range drawn highlighted.
    highlighted: Option<(usize, usize)>,
    jump_to: Option<usize>,
}

impl SourceView {
    pub fn new(source: &str, language: Language) -> Self {
        Self {
            source: source.to_owned(),
            language,
            light: false,
            numbers: true,
            lines: syntax::highlight(source, language, false, true),
            highlighted: None,
            jump_to: None,
        }
    }

    /// Colors the code for a light or dark background, with or without
    /// line numbers.
    pub fn set_style(&mut self, light: bool, numbers: bool) {
        if (light, numbers) != (self.light, self.numbers) {
            (self.light, self.numbers) = (light, numbers);
            self.lines = syntax::highlight(&self.source, self.language, light, numbers);
        }
    }

    /// Highlights the lines and scrolls to the first one on the next frame.
    pub fn reveal(&mut self, first: usize, last: usize) {
        self.highlighted = Some((first, last));
        self.jump_to = Some(first);
    }

    pub fn clear_highlight(&mut self) {
        self.highlighted = None;
    }

    /// Highlighted layout of an inclusive, 1-based range of lines.
    pub fn lines(&self, first: usize, last: usize) -> &[LayoutJob] {
        let end = last.min(self.lines.len());
        let start = first.saturating_sub(1).min(end);
        &self.lines[start..end]
    }

    pub fn highlighted(&self) -> Option<(usize, usize)> {
        self.highlighted
    }

    /// The pending scroll target, for another view of the same source.
    pub fn take_jump(&mut self) -> Option<usize> {
        self.jump_to.take()
    }

    pub fn show(&mut self, ui: &mut egui::Ui, zoom: f32) {
        if self.lines.is_empty() {
            ui.weak(tr("The file is empty.", "El archivo está vacío."));
            ui.take_available_space();
            return;
        }
        let row_height = ui.fonts_mut(|f| f.row_height(&egui::FontId::monospace(13.0 * zoom)));
        let stride = row_height + ui.spacing().item_spacing.y;
        let mut area = egui::ScrollArea::both().auto_shrink(false);
        if let Some(line) = self.jump_to.take() {
            let top = line.saturating_sub(1 + CONTEXT_LINES);
            area = area
                .vertical_scroll_offset(top as f32 * stride)
                .horizontal_scroll_offset(0.0);
        }
        // Only visible rows are laid out, so large files stay responsive.
        area.show_rows(ui, row_height, self.lines.len(), |ui, rows| {
            for index in rows {
                let marked = self
                    .highlighted
                    .is_some_and(|(first, last)| (first..=last).contains(&(index + 1)));
                // Reserve the background so that it is painted under the text.
                let background = ui.painter().add(egui::Shape::Noop);
                let response = ui.add(
                    egui::Label::new(scaled(&self.lines[index], zoom))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
                if marked {
                    let mut rect = response.rect;
                    rect.max.x = ui.clip_rect().max.x;
                    ui.painter().set(
                        background,
                        egui::Shape::rect_filled(rect, 0.0, highlight_color(ui.visuals())),
                    );
                }
            }
        });
    }
}
