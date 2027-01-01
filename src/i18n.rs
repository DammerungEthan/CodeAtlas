//! Interface language. Texts are written in place as English and Spanish pairs,
//! so a translation cannot go missing without the code saying so.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    English,
    Spanish,
}

impl Locale {
    /// Spanish when the system says so through the usual variables, which
    /// Windows does not set.
    pub fn of_system() -> Self {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty())
            .map_or(Self::English, |value| {
                if value.starts_with("es") {
                    Self::Spanish
                } else {
                    Self::English
                }
            })
    }
}

static SPANISH: AtomicBool = AtomicBool::new(false);

pub fn set(locale: Locale) {
    SPANISH.store(locale == Locale::Spanish, Ordering::Relaxed);
}

pub fn spanish() -> bool {
    SPANISH.load(Ordering::Relaxed)
}

/// The text of the chosen language.
pub fn tr(english: &'static str, spanish_text: &'static str) -> &'static str {
    if spanish() { spanish_text } else { english }
}

/// `format!` with one format string per language.
#[macro_export]
macro_rules! trf {
    ($english:literal, $spanish:literal $(, $argument:expr)* $(,)?) => {
        if $crate::i18n::spanish() {
            format!($spanish $(, $argument)*)
        } else {
            format!($english $(, $argument)*)
        }
    };
}
