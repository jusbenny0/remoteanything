//! Finding programs, and who could replace them.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The file that is started for a name.
pub fn program(_name: &str, _search: &OsStr) -> Option<PathBuf> {
    None
}

/// Commands run there.
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
}

/// Whether a word names a file rather than a program to look for.
pub fn is_path(word: &str) -> bool {
    word.contains(['/', '\\', ':'])
}

/// Whether the user, and so any program of the user, could put something else there.
pub fn is_replaceable(_path: &Path) -> bool {
    true
}

pub fn is_executable(_path: &Path) -> bool {
    true
}

/// Changes with the content, without reading it. `None` if nothing can tell.
pub fn stamp_of(_path: &Path) -> Option<String> {
    None
}
