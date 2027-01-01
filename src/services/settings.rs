//! The reader's preferences, kept in a small `key = value` file.

use std::{env, fs, io, path::Path, path::PathBuf};

use crate::i18n::Locale;

/// Smallest and largest size of the interface.
pub const SCALE_RANGE: (f32, f32) = (0.7, 2.0);

/// The view a file is opened in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StartView {
    #[default]
    Flat,
    Space,
    Functions,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub language: Locale,
    /// Light colors instead of the dark default.
    pub light: bool,
    pub interface_scale: f32,
    pub start_view: StartView,
    pub calls: bool,
    pub data_flow: bool,
    pub returns: bool,
    pub external: bool,
    /// The grid under the 3D graph.
    pub floor: bool,
    /// Offer to reload when the open file changes on disk.
    pub watch_file: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Locale::of_system(),
            light: false,
            interface_scale: 1.0,
            start_view: StartView::default(),
            calls: true,
            data_flow: true,
            returns: true,
            external: true,
            floor: true,
            watch_file: true,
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
            let (key, value) = (key.trim(), value.trim());
            let flag = match key {
                "light" => &mut settings.light,
                "calls" => &mut settings.calls,
                "data_flow" => &mut settings.data_flow,
                "returns" => &mut settings.returns,
                "external" => &mut settings.external,
                "floor" => &mut settings.floor,
                "watch_file" => &mut settings.watch_file,
                "interface_scale" => {
                    if let Ok(scale) = value.parse::<f32>()
                        && scale.is_finite()
                    {
                        settings.interface_scale = scale.clamp(SCALE_RANGE.0, SCALE_RANGE.1);
                    }
                    continue;
                }
                "language" => {
                    match value {
                        "en" => settings.language = Locale::English,
                        "es" => settings.language = Locale::Spanish,
                        _ => {}
                    }
                    continue;
                }
                "start_view" => {
                    settings.start_view = match value {
                        "3d" => StartView::Space,
                        "functions" => StartView::Functions,
                        _ => StartView::Flat,
                    };
                    continue;
                }
                _ => continue,
            };
            if let Ok(value) = value.parse() {
                *flag = value;
            }
        }
        settings
    }

    fn to_text(self) -> String {
        let view = match self.start_view {
            StartView::Flat => "2d",
            StartView::Space => "3d",
            StartView::Functions => "functions",
        };
        let language = match self.language {
            Locale::English => "en",
            Locale::Spanish => "es",
        };
        format!(
            "language = {language}\nlight = {}\ninterface_scale = {}\nstart_view = {view}\ncalls = {}\ndata_flow = {}\n\
             returns = {}\nexternal = {}\nfloor = {}\nwatch_file = {}\n",
            self.light,
            self.interface_scale,
            self.calls,
            self.data_flow,
            self.returns,
            self.external,
            self.floor,
            self.watch_file,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_is_read_back() {
        let settings = Settings {
            language: Locale::Spanish,
            light: true,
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
}
