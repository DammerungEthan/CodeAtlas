//! Reads JavaScript source files from disk.

use std::{fmt, fs, io, path::Path};

#[derive(Debug)]
pub enum LoadError {
    NotFound,
    NotAFile,
    InvalidUtf8 { offset: usize },
    Read(io::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "The file does not exist."),
            Self::NotAFile => write!(f, "The path is not a regular file."),
            Self::InvalidUtf8 { offset } => {
                write!(f, "The file is not valid UTF-8 (first bad byte: {offset}).")
            }
            Self::Read(error) => write!(f, "The file could not be read: {error}"),
        }
    }
}

impl std::error::Error for LoadError {}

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

fn read_error(error: io::Error) -> LoadError {
    match error.kind() {
        io::ErrorKind::NotFound => LoadError::NotFound,
        _ => LoadError::Read(error),
    }
}
