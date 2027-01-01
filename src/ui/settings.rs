//! The settings window: sections on the left, their options on the right.

use codeatlas::i18n::{Locale, tr};
use codeatlas::{
    graph::{EdgeKind, edge_color},
    services::settings::{
        Accent, EdgeWidth, FADE_RANGE, FILE_LIMITS, SCALE_RANGE, Settings, Spacing, StartView,
        Theme, WHEEL_RANGE,
    },
    trf,
};
use eframe::egui::{self, RichText, vec2};

use super::theme::accent_color;

const SCALE_STEP: f32 = 0.1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Appearance,
    Graph,
    Code,
    Files,
    Shortcuts,
}

impl Page {
    pub const ALL: [Self; 5] = [
        Self::Appearance,
        Self::Graph,
        Self::Code,
        Self::Files,
        Self::Shortcuts,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Appearance => tr("Appearance", "Apariencia"),
            Self::Graph => tr("Graph", "Grafo"),
            Self::Code => tr("Code", "Código"),
            Self::Files => tr("Files", "Archivos"),
            Self::Shortcuts => tr("Shortcuts", "Atajos"),
        }
    }
}

#[derive(Default)]
pub struct Response {
    pub changed: bool,
    pub clear_recent: bool,
}

/// Draws the window while `open`.
pub fn show(
    ctx: &egui::Context,
    open: &mut bool,
    page: &mut Page,
    settings: &mut Settings,
    recent: usize,
) -> Response {
    let before = *settings;
    let mut response = Response::default();
    egui::Window::new(tr("Settings", "Ajustes"))
        .id(egui::Id::unique("settings_window"))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            // Fits the smallest window the application allows.
            ui.set_width(600.0);
            let height = 360.0;
            // A fixed size, so the footer stays put on every page.
            let body = vec2(600.0, height);
            let layout = egui::Layout::left_to_right(egui::Align::Min);
            ui.allocate_ui_with_layout(body, layout, |ui| {
                ui.set_min_height(height);
                ui.vertical(|ui| {
                    ui.set_width(130.0);
                    for each in Page::ALL {
                        let size = vec2(130.0, 28.0);
                        let item = egui::Button::selectable(*page == each, each.title());
                        if ui.add_sized(size, item).clicked() {
                            *page = each;
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(440.0);
                    // Always visible, so nothing below goes unnoticed.
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    egui::ScrollArea::vertical()
                        .id_salt(page.title())
                        .auto_shrink(false)
                        .max_height(height)
                        .show(ui, |ui| match page {
                            Page::Appearance => appearance(ui, settings),
                            Page::Graph => graph(ui, settings),
                            Page::Code => code(ui, settings),
                            Page::Files => response.clear_recent = files(ui, settings, recent),
                            Page::Shortcuts => shortcuts(ui),
                        });
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .button(tr("Restore all defaults", "Restablecer todo"))
                    .clicked()
                {
                    *settings = Settings::default();
                }
                ui.weak(tr(
                    "Changes apply and are saved at once.",
                    "Los cambios se aplican y guardan al momento.",
                ));
            });
        });
    response.changed = *settings != before;
    response
}

/// A named option with a line saying what it does.
fn option(ui: &mut egui::Ui, title: &str, about: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.strong(title);
    if !about.is_empty() {
        ui.label(RichText::new(about).weak());
    }
    ui.horizontal_wrapped(control);
    ui.add_space(10.0);
}

fn toggle(ui: &mut egui::Ui, value: &mut bool, title: &str, about: &str) {
    ui.checkbox(value, RichText::new(title).strong());
    if !about.is_empty() {
        ui.label(RichText::new(about).weak());
    }
    ui.add_space(10.0);
}

fn choices<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    value: &mut T,
    all: &[T],
    name: impl Fn(T) -> String,
) {
    for &each in all {
        ui.selectable_value(value, each, name(each));
    }
}

fn percent(ui: &mut egui::Ui, value: &mut u32, range: (u32, u32)) {
    ui.add(
        egui::Slider::new(value, range.0..=range.1)
            .suffix(" %")
            .step_by(5.0),
    );
}

fn appearance(ui: &mut egui::Ui, settings: &mut Settings) {
    option(ui, tr("Language", "Idioma"), "", |ui| {
        // Each language is named in itself, to be found from any other.
        for (locale, name) in [(Locale::English, "English"), (Locale::Spanish, "Español")] {
            ui.selectable_value(&mut settings.language, locale, name);
        }
    });
    option(ui, tr("Theme", "Tema"), "", |ui| {
        choices(ui, &mut settings.theme, Theme::ALL, |theme| {
            match theme {
                Theme::Dark => tr("Dark", "Oscuro"),
                Theme::Light => tr("Light", "Claro"),
                Theme::System => tr("Same as the system", "Como el sistema"),
            }
            .to_owned()
        });
    });
    option(ui, tr("Accent color", "Color de acento"), "", |ui| {
        for &accent in Accent::ALL {
            let name = match accent {
                Accent::Blue => tr("Blue", "Azul"),
                Accent::Teal => tr("Teal", "Turquesa"),
                Accent::Violet => tr("Violet", "Violeta"),
                Accent::Amber => tr("Amber", "Ámbar"),
            };
            let chosen = settings.accent == accent;
            let (rect, swatch) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::click());
            ui.painter()
                .circle_filled(rect.center(), 9.0, accent_color(accent));
            if chosen || swatch.hovered() {
                let ring = egui::Stroke::new(2.0, ui.visuals().strong_text_color());
                ui.painter().circle_stroke(rect.center(), 12.0, ring);
            }
            if swatch.on_hover_text(name).clicked() {
                settings.accent = accent;
            }
        }
    });
    option(
        ui,
        tr("Interface size", "Tamaño de la interfaz"),
        "",
        |ui| {
            let scale = &mut settings.interface_scale;
            let mut step = 0.0;
            if ui.button("-").clicked() {
                step = -SCALE_STEP;
            }
            ui.label(format!("{:.0}%", *scale * 100.0));
            if ui.button("+").clicked() {
                step = SCALE_STEP;
            }
            if step != 0.0 {
                // Rounded so repeated steps do not drift.
                let next = ((*scale + step) * 10.0).round() / 10.0;
                *scale = next.clamp(SCALE_RANGE.0, SCALE_RANGE.1);
            }
        },
    );
    toggle(
        ui,
        &mut settings.color_safe,
        tr(
            "Colorblind-safe line colors",
            "Colores de línea aptos para daltonismo",
        ),
        tr(
            "Calls, data and returns stay apart with any kind of color vision.",
            "Llamadas, datos y retornos se distinguen con cualquier tipo de visión del color.",
        ),
    );
}

fn graph(ui: &mut egui::Ui, settings: &mut Settings) {
    option(
        ui,
        tr("Room between nodes", "Espacio entre nodos"),
        tr("In the 2D graph.", "En el grafo 2D."),
        |ui| {
            choices(ui, &mut settings.spacing, Spacing::ALL, |spacing| {
                match spacing {
                    Spacing::Compact => tr("Compact", "Compacto"),
                    Spacing::Normal => tr("Normal", "Normal"),
                    Spacing::Wide => tr("Wide", "Amplio"),
                }
                .to_owned()
            });
        },
    );
    option(ui, tr("Line width", "Grosor de las líneas"), "", |ui| {
        choices(ui, &mut settings.edge_width, EdgeWidth::ALL, |width| {
            match width {
                EdgeWidth::Thin => tr("Thin", "Fino"),
                EdgeWidth::Normal => tr("Normal", "Normal"),
                EdgeWidth::Thick => tr("Thick", "Grueso"),
            }
            .to_owned()
        });
    });
    option(
        ui,
        tr("Unrelated nodes", "Nodos sin relación"),
        tr(
            "How visible they stay while another node is selected.",
            "Cuánto se ven mientras hay otro nodo seleccionado.",
        ),
        |ui| percent(ui, &mut settings.fade, FADE_RANGE),
    );
    option(
        ui,
        tr("Scroll wheel speed", "Velocidad de la rueda"),
        tr("When zooming the graph.", "Al acercar y alejar el grafo."),
        |ui| percent(ui, &mut settings.wheel, WHEEL_RANGE),
    );
    toggle(
        ui,
        &mut settings.straight_edges,
        tr("Straight lines", "Líneas rectas"),
        tr(
            "Instead of curves, in the 2D graph. Draws a little faster.",
            "En lugar de curvas, en el grafo 2D. Se dibuja algo más rápido.",
        ),
    );
    toggle(
        ui,
        &mut settings.legend,
        tr("Color legend", "Leyenda de colores"),
        "",
    );
    toggle(
        ui,
        &mut settings.floor,
        tr("Grid under the 3D graph", "Cuadrícula bajo el grafo 3D"),
        "",
    );
    let dark = ui.visuals().dark_mode;
    ui.separator();
    option(
        ui,
        tr("When a file is opened", "Al abrir un archivo"),
        tr(
            "View and relationships shown.",
            "Vista y relaciones que se muestran.",
        ),
        |ui| {
            choices(ui, &mut settings.start_view, StartView::ALL, |view| {
                match view {
                    StartView::Flat => tr("2D graph", "Grafo 2D"),
                    StartView::Space => tr("3D graph", "Grafo 3D"),
                    StartView::Functions => tr("Functions", "Funciones"),
                }
                .to_owned()
            });
        },
    );
    for (value, text, kind) in [
        (
            &mut settings.calls,
            tr("Show calls", "Mostrar llamadas"),
            EdgeKind::Call,
        ),
        (
            &mut settings.data_flow,
            tr("Show data flow", "Mostrar flujo de datos"),
            EdgeKind::DataFlow,
        ),
        (
            &mut settings.returns,
            tr("Show returns", "Mostrar retornos"),
            EdgeKind::Return,
        ),
    ] {
        ui.checkbox(value, RichText::new(text).color(edge_color(kind, dark)));
    }
    ui.checkbox(
        &mut settings.external,
        tr("Show external calls", "Mostrar llamadas externas"),
    );
}

fn code(ui: &mut egui::Ui, settings: &mut Settings) {
    toggle(
        ui,
        &mut settings.line_numbers,
        tr("Line numbers", "Números de línea"),
        "",
    );
    ui.label(
        RichText::new(tr(
            "Each panel has its own - and + buttons to change its text size.",
            "Cada panel tiene sus botones - y + para cambiar el tamaño del texto.",
        ))
        .weak(),
    );
}

/// Returns whether the list of recent files should be emptied.
fn files(ui: &mut egui::Ui, settings: &mut Settings, recent: usize) -> bool {
    toggle(
        ui,
        &mut settings.watch_file,
        tr(
            "Notice changes to the open file",
            "Avisar si cambia el archivo abierto",
        ),
        tr(
            "Offers to reload it when another program saves it.",
            "Ofrece recargarlo cuando otro programa lo guarda.",
        ),
    );
    toggle(
        ui,
        &mut settings.remember_recent,
        tr("Remember recent files", "Recordar archivos recientes"),
        tr(
            "Only their paths, kept on this computer.",
            "Solo sus rutas, guardadas en este equipo.",
        ),
    );
    ui.add_enabled_ui(settings.remember_recent, |ui| {
        toggle(
            ui,
            &mut settings.reopen_last,
            tr(
                "Reopen the last file on start",
                "Reabrir el último archivo al iniciar",
            ),
            "",
        );
    });
    let mut clear = false;
    ui.horizontal(|ui| {
        clear = ui
            .add_enabled(
                recent > 0,
                egui::Button::new(tr("Clear recent files", "Vaciar recientes")),
            )
            .clicked();
        ui.weak(trf!("{} remembered", "{} guardados", recent));
    });
    ui.add_space(10.0);
    option(
        ui,
        tr("Largest file to open", "Archivo más grande que se abre"),
        tr(
            "A very large file can take gigabytes of memory to analyze.",
            "Analizar un archivo muy grande puede ocupar gigas de memoria.",
        ),
        |ui| {
            choices(ui, &mut settings.max_file_mb, FILE_LIMITS, |limit| {
                if limit == 0 {
                    tr("No limit", "Sin límite").to_owned()
                } else {
                    format!("{limit} MB")
                }
            });
        },
    );
    clear
}

fn shortcuts(ui: &mut egui::Ui) {
    egui::Grid::new("shortcuts")
        .striped(true)
        .num_columns(2)
        .spacing(vec2(28.0, 8.0))
        .show(ui, |ui| {
            for (keys, what) in [
                ("Ctrl + O", tr("Open a file", "Abrir un archivo")),
                ("F5", tr("Reload the file", "Recargar el archivo")),
                ("Ctrl + ,", tr("Settings", "Ajustes")),
                ("Ctrl + F", tr("Find a node", "Buscar un nodo")),
                ("F", tr("Focus on the selection", "Centrar la selección")),
                (
                    tr("Double click", "Doble clic"),
                    tr("Open a function's page", "Abrir la página de una función"),
                ),
                (
                    tr("Scroll wheel", "Rueda"),
                    tr("Zoom the graph", "Acercar o alejar el grafo"),
                ),
                (
                    tr("Right or Shift drag", "Botón derecho o Mayús"),
                    tr("Move in 3D", "Mover en 3D"),
                ),
            ] {
                ui.label(RichText::new(keys).monospace());
                ui.label(what);
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_draws_and_leaves_settings_alone() {
        for page in Page::ALL {
            let ctx = egui::Context::default();
            let mut settings = Settings::default();
            let (mut open, mut page) = (true, page);
            let mut changed = false;
            for _ in 0..3 {
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    changed |= show(ui.ctx(), &mut open, &mut page, &mut settings, 3).changed;
                });
                output.textures_delta.clear();
            }
            assert!(open && !changed, "{page:?}");
        }
    }
}
