//! Reads source code files from disk.

use crate::{i18n::tr, trf};
use std::{
    collections::HashSet,
    fmt, fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Bounds the reading of a file that pulls in a large tree of headers.
const MAX_HEADERS: usize = 100;
const MAX_HEADER_BYTES: u64 = 1 << 20;

#[derive(Debug)]
pub enum LoadError {
    NotFound,
    NotAFile,
    InvalidUtf8 {
        offset: usize,
    },
    /// Over the reader's limit, both in megabytes.
    TooLarge {
        size: u64,
        limit: u32,
    },
    Read(io::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str(tr("The file does not exist.", "El archivo no existe.")),
            Self::NotAFile => f.write_str(tr(
                "The path is not a regular file.",
                "La ruta no es un archivo normal.",
            )),
            Self::InvalidUtf8 { offset } => f.write_str(&trf!(
                "The file is not valid UTF-8 (first bad byte: {}).",
                "El archivo no es UTF-8 válido (primer byte erróneo: {}).",
                offset
            )),
            Self::TooLarge { size, limit } => f.write_str(&trf!(
                "The file is {} MB, over the limit of {} MB. You can raise it in Settings, Files.",
                "El archivo pesa {} MB y el límite es {} MB. Puedes subirlo en Ajustes, Archivos.",
                size,
                limit
            )),
            Self::Read(error) => f.write_str(&trf!(
                "The file could not be read: {}",
                "No se pudo leer el archivo: {}",
                error
            )),
        }
    }
}

impl std::error::Error for LoadError {}

/// Identifies one saved version of a file.
pub type Stamp = (SystemTime, u64);

/// `None` while the file cannot be inspected, as when an editor is replacing it.
pub fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// Like [`load`], refusing files over `limit` megabytes; zero is no limit.
/// Analysis needs many times the size of the file in memory.
pub fn load_within(path: &Path, limit: u32) -> Result<String, LoadError> {
    let bytes = fs::metadata(path).map_or(0, |metadata| metadata.len());
    if limit > 0 && bytes > u64::from(limit) << 20 {
        let size = bytes.div_ceil(1 << 20);
        return Err(LoadError::TooLarge { size, limit });
    }
    load(path)
}

/// Returns the file contents without a leading byte order mark.
pub fn load(path: &Path) -> Result<String, LoadError> {
    let metadata = fs::metadata(path).map_err(read_error)?;
    // Reading a pipe or device could block the interface indefinitely.
    if !metadata.is_file() {
        return Err(LoadError::NotAFile);
    }
    let bytes = fs::read(path).map_err(read_error)?;
    let mut source = String::from_utf8(bytes).map_err(|error| LoadError::InvalidUtf8 {
        offset: error.utf8_error().valid_up_to(),
    })?;
    if source.starts_with('\u{feff}') {
        source.remove(0);
    }
    Ok(source)
}

/// The local headers of a C or C++ file, directly or through one another.
#[derive(Debug, Default)]
pub struct Headers {
    /// Contents, the most deeply included first.
    pub sources: Vec<String>,
    /// Where each was read from, in the same order.
    pub paths: Vec<PathBuf>,
    /// Names of `#include "..."` lines that could not be read.
    pub missing: Vec<String>,
}

/// Reads what `source` includes with quotes. Names are looked up beside the
/// including file, then in `include` beside or above the first file. System
/// headers, written with angle brackets, are not read.
pub fn headers(path: &Path, source: &str) -> Headers {
    let root = path.parent().unwrap_or(Path::new("")).to_path_buf();
    let mut seen: HashSet<PathBuf> = fs::canonicalize(path).into_iter().collect();
    let mut found = Headers::default();
    let mut pending: Vec<(PathBuf, String)> = quoted_includes(source)
        .map(|name| (root.clone(), name))
        .collect();
    let mut next = 0;
    while next < pending.len() && found.paths.len() < MAX_HEADERS {
        let (folder, name) = pending[next].clone();
        next += 1;
        let candidate = [folder, root.join("include"), root.join("../include")]
            .into_iter()
            .map(|folder| folder.join(&name))
            .find_map(|candidate| {
                let real = fs::canonicalize(&candidate).ok()?;
                let metadata = fs::metadata(&real).ok()?;
                (metadata.is_file() && metadata.len() <= MAX_HEADER_BYTES)
                    .then_some((candidate, real))
            });
        let Some((candidate, real)) = candidate else {
            if !found.missing.contains(&name) {
                found.missing.push(name);
            }
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        let Ok(text) = load(&candidate) else {
            found.missing.push(name);
            continue;
        };
        let folder = candidate.parent().unwrap_or(&root).to_path_buf();
        pending.extend(quoted_includes(&text).map(|name| (folder.clone(), name)));
        found.paths.push(candidate);
        found.sources.push(text);
    }
    found.sources.reverse();
    found.paths.reverse();
    found
}

fn quoted_includes(source: &str) -> impl Iterator<Item = String> {
    source.lines().filter_map(|line| {
        let rest = line.trim_start().strip_prefix('#')?.trim_start();
        let rest = rest
            .strip_prefix("include")?
            .trim_start()
            .strip_prefix('"')?;
        Some(rest.split_once('"')?.0.to_owned())
    })
}

fn read_error(error: io::Error) -> LoadError {
    match error.kind() {
        io::ErrorKind::NotFound => LoadError::NotFound,
        _ => LoadError::Read(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_quoted_includes_once_each() {
        let root = std::env::temp_dir().join(format!("codeatlas-inc-{}", std::process::id()));
        fs::create_dir_all(root.join("include")).unwrap();
        fs::write(root.join("a.h"), "#include \"b.h\"\nint a;").unwrap();
        fs::write(root.join("include/b.h"), "#include \"../a.h\"\nint b;").unwrap();
        let main = "#include <vector>\n # include \"a.h\"\n#include \"gone.h\"\n";
        fs::write(root.join("main.cpp"), main).unwrap();
        let found = headers(&root.join("main.cpp"), main);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.sources.len(), 2);
        assert!(found.sources[0].ends_with("int b;"), "deepest first");
        assert_eq!(found.missing, ["gone.h"]);
    }
}
