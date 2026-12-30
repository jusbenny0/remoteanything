//! Finding programs, and who could replace them.

use std::ffi::OsStr;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// The file that is started for a name. Those that cannot be run are passed over.
pub fn program(name: &str, search: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(search)
        .map(|dir| home().join(dir).join(name))
        .find(|file| file.is_file() && rustix::fs::access(file, rustix::fs::Access::EXEC_OK).is_ok())
}

/// Commands run there.
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// Whether a word names a file rather than a program to look for.
pub fn is_path(word: &str) -> bool {
    word.contains('/')
}

/// What a program is called, without its folder.
pub fn command_name(word: &str) -> String {
    word.rsplit('/').next().unwrap_or_default().into()
}

/// Whether the user, and so any program of the user, could put something else there.
pub fn is_replaceable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.uid() != 0 || m.mode() & 0o022 != 0)
}

pub fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.mode() & 0o111 != 0)
}

/// Changes with the content, without reading it. `None` if nothing can tell.
pub fn stamp_of(path: &Path) -> Option<String> {
    let m = std::fs::metadata(path).ok()?;
    Some(format!("{} {} {}.{}", m.len(), m.ino(), m.ctime(), m.ctime_nsec()))
}
