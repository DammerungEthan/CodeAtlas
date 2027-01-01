//! Visual theme. CodeAtlas is dark by default.

use eframe::egui;

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
}
