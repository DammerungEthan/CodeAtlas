//! Visual theme: CodeAtlas's own colors and shapes over egui's, dark by default.

use codeatlas::services::settings::{Accent, Theme};
use eframe::egui::{self, Color32, CornerRadius, Stroke, vec2};

pub fn apply(ctx: &egui::Context, theme: Theme, accent: Accent) {
    ctx.set_theme(match theme {
        Theme::Dark => egui::ThemePreference::Dark,
        Theme::Light => egui::ThemePreference::Light,
        Theme::System => egui::ThemePreference::System,
    });
    for base in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.set_visuals_of(base, visuals(base == egui::Theme::Dark, accent));
    }
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 5.0);
        style.spacing.button_padding = vec2(9.0, 3.0);
        style.spacing.menu_margin = egui::Margin::same(8);
    });
}

/// The strong shade of an accent: it carries white text in both themes.
pub fn accent_color(accent: Accent) -> Color32 {
    let [r, g, b] = match accent {
        Accent::Blue => [45, 108, 223],
        Accent::Teal => [13, 132, 128],
        Accent::Violet => [124, 82, 214],
        Accent::Amber => [176, 108, 8],
    };
    Color32::from_rgb(r, g, b)
}

fn visuals(dark: bool, accent: Accent) -> egui::Visuals {
    let rgb = |r, g, b| Color32::from_rgb(r, g, b);
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let strong = accent_color(accent);
    // Panels, raised surfaces, the code background and the separating lines.
    let (panel, raised, deep, line) = if dark {
        (
            rgb(22, 24, 30),
            rgb(32, 35, 44),
            rgb(14, 15, 20),
            rgb(46, 50, 62),
        )
    } else {
        (
            rgb(247, 248, 251),
            rgb(255, 255, 255),
            rgb(255, 255, 255),
            rgb(216, 220, 229),
        )
    };
    visuals.panel_fill = panel;
    visuals.window_fill = raised;
    visuals.extreme_bg_color = deep;
    visuals.faint_bg_color = if dark {
        rgb(29, 32, 40)
    } else {
        rgb(238, 240, 245)
    };
    visuals.window_stroke = Stroke::new(1.0, line);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.hyperlink_color = if dark {
        strong.lerp_to_gamma(Color32::WHITE, 0.35)
    } else {
        strong
    };
    visuals.selection.bg_fill = strong;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, line);
    let (idle, hovered, active) = if dark {
        (rgb(37, 40, 50), rgb(50, 54, 68), rgb(60, 65, 82))
    } else {
        (rgb(232, 235, 242), rgb(220, 225, 236), rgb(206, 213, 228))
    };
    for (state, fill) in [
        (&mut widgets.inactive, idle),
        (&mut widgets.hovered, hovered),
        (&mut widgets.active, active),
        (&mut widgets.open, hovered),
    ] {
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.corner_radius = CornerRadius::same(7);
    }
    widgets.hovered.bg_stroke = Stroke::new(1.0, strong.gamma_multiply(0.7));
    widgets.noninteractive.corner_radius = CornerRadius::same(7);
    visuals
}
