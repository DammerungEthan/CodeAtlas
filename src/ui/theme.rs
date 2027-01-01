//! Visual theme. CodeAtlas is dark by default.

use eframe::egui;

pub fn apply(ctx: &egui::Context, light: bool) {
    ctx.set_theme(if light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    });
}
