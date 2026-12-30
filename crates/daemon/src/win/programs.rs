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

/// What a program is called, without its folder and ending. Other programs that
/// run scripts are called by one of the usual names.
pub fn command_name(word: &str) -> String {
    let name = word.rsplit(['/', '\\', ':']).next().unwrap_or_default().to_lowercase();
    match name.strip_suffix(".exe").unwrap_or(&name) {
        "py" | "pyw" | "pythonw" => "python".into(),
        "cscript" | "wscript" => "node".into(),
        name => name.into(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpreters_are_recognised() {
        assert_eq!(command_name(r"C:\Python\Python3.14.EXE"), "python3.14");
        assert_eq!((command_name("bash"), command_name("py.exe")), ("bash".into(), "python".into()));
    }
}
