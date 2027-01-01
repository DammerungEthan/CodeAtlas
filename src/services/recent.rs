//! The files opened lately, newest first, one path per line.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

const MAX: usize = 8;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Recent(Vec<PathBuf>);

impl Recent {
    /// A missing or unreadable list is an empty one.
    pub fn load(path: &Path) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        let paths = text.lines().filter(|line| !line.is_empty()).take(MAX);
        Self(paths.map(PathBuf::from).collect())
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // A path that cannot be a line of text is not kept.
        let text: String = self
            .0
            .iter()
            .filter_map(|p| p.to_str())
            .filter(|p| !p.contains(['\n', '\r']))
            .map(|p| format!("{p}\n"))
            .collect();
        fs::write(path, text)
    }

    pub fn add(&mut self, path: PathBuf) {
        self.0.retain(|known| *known != path);
        self.0.insert(0, path);
        self.0.truncate(MAX);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_repeats_and_bounded() {
        let mut recent = Recent::default();
        for name in 0..12 {
            recent.add(PathBuf::from(format!("{name}.js")));
        }
        recent.add(PathBuf::from("5.js"));
        assert_eq!(recent.paths().len(), MAX);
        assert_eq!(recent.paths()[..2], [PathBuf::from("5.js"), "11.js".into()]);
        let file = std::env::temp_dir().join(format!("codeatlas-recent-{}", std::process::id()));
        recent.save(&file).unwrap();
        assert_eq!(Recent::load(&file), recent);
        fs::remove_file(file).unwrap();
    }
}
