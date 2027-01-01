//! The reader's preferences, kept in a small `key = value` file.

use std::{env, fs, io, path::Path, path::PathBuf};

use crate::i18n::Locale;

/// Smallest and largest size of the interface.
pub const SCALE_RANGE: (f32, f32) = (0.7, 2.0);

/// A setting with a fixed set of values, each written as a word.
macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $word:literal),+ }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
        pub enum $name {
            #[default]
            $($variant),+
        }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            fn word(self) -> &'static str {
                match self {
                    $(Self::$variant => $word),+
                }
            }

            fn read(word: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.word() == word)
            }
        }
    };
}

choice!(
    /// The view a file is opened in.
    StartView { Flat = "2d", Space = "3d", Functions = "functions" }
);
choice!(Theme { Dark = "dark", Light = "light", System = "system" });
choice!(
    /// Color of buttons, selections and links.
    Accent { Blue = "blue", Teal = "teal", Violet = "violet", Amber = "amber" }
);
choice!(
    /// Room between the nodes of the 2D graph.
    Spacing { Normal = "normal", Compact = "compact", Wide = "wide" }
);
choice!(EdgeWidth { Normal = "normal", Thin = "thin", Thick = "thick" });

impl Spacing {
    pub fn factor(self) -> f32 {
        match self {
            Self::Compact => 0.8,
            Self::Normal => 1.0,
            Self::Wide => 1.35,
        }
    }
}

impl EdgeWidth {
    pub fn factor(self) -> f32 {
        match self {
            Self::Thin => 0.65,
            Self::Normal => 1.0,
            Self::Thick => 1.7,
        }
    }
}

/// Percent of their color left to nodes unrelated to the selection.
pub const FADE_RANGE: (u32, u32) = (10, 80);
/// Percent of the normal speed of the scroll wheel over the graph.
pub const WHEEL_RANGE: (u32, u32) = (25, 300);
/// Largest file choices, in megabytes; zero is no limit.
pub const FILE_LIMITS: &[u32] = &[2, 8, 32, 0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub language: Locale,
    pub theme: Theme,
    pub accent: Accent,
    /// Line colors that stay apart with any kind of color vision.
    pub color_safe: bool,
    pub interface_scale: f32,
    pub spacing: Spacing,
    pub edge_width: EdgeWidth,
    pub straight_edges: bool,
    pub fade: u32,
    pub wheel: u32,
    /// The key to the line colors over the graph.
    pub legend: bool,
    /// The grid under the 3D graph.
    pub floor: bool,
    pub line_numbers: bool,
    pub start_view: StartView,
    pub calls: bool,
    pub data_flow: bool,
    pub returns: bool,
    pub external: bool,
    /// Offer to reload when the open file changes on disk.
    pub watch_file: bool,
    pub remember_recent: bool,
    /// Open the last file again when the application starts.
    pub reopen_last: bool,
    pub max_file_mb: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Locale::of_system(),
            theme: Theme::default(),
            accent: Accent::default(),
            color_safe: false,
            interface_scale: 1.0,
            spacing: Spacing::default(),
            edge_width: EdgeWidth::default(),
            straight_edges: false,
            fade: 35,
            wheel: 100,
            legend: true,
            floor: true,
            line_numbers: true,
            start_view: StartView::default(),
            calls: true,
            data_flow: true,
            returns: true,
            external: true,
            watch_file: true,
            remember_recent: true,
            reopen_last: false,
            max_file_mb: 8,
        }
    }
}

impl Settings {
    /// Where the preferences are stored, if the system says where.
    pub fn path() -> Option<PathBuf> {
        let folder = |name| env::var_os(name).map(PathBuf::from);
        let base = if cfg!(windows) {
            folder("APPDATA")?.join("CodeAtlas")
        } else {
            folder("XDG_CONFIG_HOME")
                .filter(|path| path.is_absolute())
                .or_else(|| Some(folder("HOME")?.join(".config")))?
                .join("codeatlas")
        };
        Some(base.join("settings.conf"))
    }

    /// A missing or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path).map_or_else(|_| Self::default(), |text| Self::parse(&text))
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, self.to_text())
    }

    /// Lines that are not understood keep the default.
    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            settings.read(key.trim(), value.trim());
        }
        settings
    }

    fn read(&mut self, key: &str, value: &str) {
        fn set<T>(field: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *field = value;
            }
        }
        let flag = || value.parse::<bool>().ok();
        let within =
            |range: (u32, u32)| value.parse::<u32>().ok().map(|n| n.clamp(range.0, range.1));
        match key {
            "language" => set(
                &mut self.language,
                match value {
                    "en" => Some(Locale::English),
                    "es" => Some(Locale::Spanish),
                    _ => None,
                },
            ),
            "theme" => set(&mut self.theme, Theme::read(value)),
            // Written by versions before 0.4.
            "light" => set(
                &mut self.theme,
                flag().map(|light| if light { Theme::Light } else { Theme::Dark }),
            ),
            "accent" => set(&mut self.accent, Accent::read(value)),
            "color_safe" => set(&mut self.color_safe, flag()),
            "interface_scale" => set(
                &mut self.interface_scale,
                value
                    .parse::<f32>()
                    .ok()
                    .filter(|scale| scale.is_finite())
                    .map(|scale| scale.clamp(SCALE_RANGE.0, SCALE_RANGE.1)),
            ),
            "spacing" => set(&mut self.spacing, Spacing::read(value)),
            "edge_width" => set(&mut self.edge_width, EdgeWidth::read(value)),
            "straight_edges" => set(&mut self.straight_edges, flag()),
            "fade" => set(&mut self.fade, within(FADE_RANGE)),
            "wheel" => set(&mut self.wheel, within(WHEEL_RANGE)),
            "legend" => set(&mut self.legend, flag()),
            "floor" => set(&mut self.floor, flag()),
            "line_numbers" => set(&mut self.line_numbers, flag()),
            "start_view" => set(&mut self.start_view, StartView::read(value)),
            "calls" => set(&mut self.calls, flag()),
            "data_flow" => set(&mut self.data_flow, flag()),
            "returns" => set(&mut self.returns, flag()),
            "external" => set(&mut self.external, flag()),
            "watch_file" => set(&mut self.watch_file, flag()),
            "remember_recent" => set(&mut self.remember_recent, flag()),
            "reopen_last" => set(&mut self.reopen_last, flag()),
            "max_file_mb" => set(&mut self.max_file_mb, value.parse().ok()),
            _ => {}
        }
    }

    fn to_text(self) -> String {
        let language = match self.language {
            Locale::English => "en",
            Locale::Spanish => "es",
        };
        let lines: [(&str, &dyn std::fmt::Display); 22] = [
            ("language", &language),
            ("theme", &self.theme.word()),
            ("accent", &self.accent.word()),
            ("color_safe", &self.color_safe),
            ("interface_scale", &self.interface_scale),
            ("spacing", &self.spacing.word()),
            ("edge_width", &self.edge_width.word()),
            ("straight_edges", &self.straight_edges),
            ("fade", &self.fade),
            ("wheel", &self.wheel),
            ("legend", &self.legend),
            ("floor", &self.floor),
            ("line_numbers", &self.line_numbers),
            ("start_view", &self.start_view.word()),
            ("calls", &self.calls),
            ("data_flow", &self.data_flow),
            ("returns", &self.returns),
            ("external", &self.external),
            ("watch_file", &self.watch_file),
            ("remember_recent", &self.remember_recent),
            ("reopen_last", &self.reopen_last),
            ("max_file_mb", &self.max_file_mb),
        ];
        lines
            .iter()
            .map(|(key, value)| format!("{key} = {value}\n"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_is_read_back() {
        let settings = Settings {
            language: Locale::Spanish,
            theme: Theme::System,
            accent: Accent::Amber,
            color_safe: true,
            spacing: Spacing::Wide,
            edge_width: EdgeWidth::Thin,
            straight_edges: true,
            fade: 60,
            wheel: 200,
            legend: false,
            line_numbers: false,
            remember_recent: false,
            reopen_last: true,
            max_file_mb: 0,
            interface_scale: 1.3,
            start_view: StartView::Space,
            returns: false,
            floor: false,
            watch_file: false,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }

    #[test]
    fn bad_lines_keep_the_defaults() {
        let text = "interface_scale = NaN\ncalls = maybe\nunknown = 1\nnonsense";
        assert_eq!(Settings::parse(text), Settings::default());
        assert_eq!(
            Settings::parse("interface_scale = 50").interface_scale,
            SCALE_RANGE.1
        );
    }

    #[test]
    fn older_files_keep_their_theme() {
        assert_eq!(Settings::parse("light = true").theme, Theme::Light);
        assert_eq!(Settings::parse("fade = 999").fade, FADE_RANGE.1);
    }
}
