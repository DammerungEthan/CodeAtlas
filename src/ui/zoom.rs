//! Independent zoom of each panel's contents.

use codeatlas::i18n::tr;
use eframe::egui;

const STEP: f32 = 1.15;
const RANGE: (f32, f32) = (0.7, 2.0);

/// Zoom factor of every text panel. The graph keeps its own in its camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    pub source: f32,
    pub inspector: f32,
    /// The function list.
    pub list: f32,
    /// The function gallery and pages.
    pub page: f32,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            source: 1.0,
            inspector: 1.0,
            list: 1.0,
            page: 1.0,
        }
    }
}

fn step(factor: f32, up: bool) -> f32 {
    let next = if up { factor * STEP } else { factor / STEP };
    // Steps back and forth end exactly at the original size.
    let next = if (next - 1.0).abs() < 0.05 { 1.0 } else { next };
    next.clamp(RANGE.0, RANGE.1)
}

/// The - and + buttons, at the right end of the current row. Clicking the
/// percentage restores the original size.
pub fn buttons(ui: &mut egui::Ui, factor: &mut f32) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui
            .small_button(" + ")
            .on_hover_text(tr("Zoom in this panel", "Acercar este panel"))
            .clicked()
        {
            *factor = step(*factor, true);
        }
        let percent = format!("{:.0}%", *factor * 100.0);
        if ui
            .small_button(percent)
            .on_hover_text(tr("Back to 100%", "Volver al 100 %"))
            .clicked()
        {
            *factor = 1.0;
        }
        if ui
            .small_button(" - ")
            .on_hover_text(tr("Zoom out this panel", "Alejar este panel"))
            .clicked()
        {
            *factor = step(*factor, false);
        }
    });
}

/// Scales the text and widgets added to `ui` from now on.
pub fn apply(ui: &mut egui::Ui, factor: f32) {
    let style = ui.style_mut();
    for font in style.text_styles.values_mut() {
        font.size *= factor;
    }
    let spacing = &mut style.spacing;
    spacing.item_spacing *= factor;
    spacing.button_padding *= factor;
    spacing.interact_size *= factor;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_are_bounded_and_reversible() {
        assert_eq!(step(step(1.0, true), false), 1.0);
        assert_eq!(step(step(1.0, false), true), 1.0);
        let mut factor = 1.0;
        for _ in 0..40 {
            factor = step(factor, true);
        }
        assert_eq!(factor, RANGE.1);
        for _ in 0..40 {
            factor = step(factor, false);
        }
        assert_eq!(factor, RANGE.0);
    }
}
