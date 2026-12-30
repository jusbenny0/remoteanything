//! Files below a folder.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::missing;
use crate::error::Failure;

pub const OFFERED: bool = false;

/// What is known about something opened or listed.
pub struct About {
    /// Else it is a folder.
    pub is_file: bool,
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
    /// Whether the system hides it. A dot at the beginning is looked at elsewhere.
    pub hidden: bool,
    /// Changes with the content.
    pub stamp: String,
}

/// Opens `rest`, names joined with `/`, below `root`; only a folder if `folder`.
pub fn open(_root: &Path, _rest: &str, _folder: bool) -> io::Result<(File, About)> {
    none()
}

/// Files and folders in a folder, of which `max` are looked at.
pub fn entries(
    _folder: &File,
    _max: usize,
    _wanted: impl Fn(&str) -> bool,
) -> io::Result<Vec<(String, About)>> {
    none()
}

/// Whether the system allows this name. `/` and the like are looked at elsewhere.
pub fn is_name(_: &str) -> bool {
    false
}

/// Endings that run something only on this system.
pub fn runs(_: &str) -> bool {
    true
}

/// Where a file is now.
pub fn path(_file: &File) -> io::Result<PathBuf> {
    none()
}

/// Free bytes where a folder is.
pub fn room(_folder: &File) -> io::Result<u64> {
    none()
}

pub fn exists(_folder: &File, _name: &str) -> bool {
    false
}

/// Makes a new file.
pub fn create(_folder: &File, _name: &str) -> io::Result<File> {
    none()
}

pub fn remove(_folder: &File, _name: &str) {}

/// Gives a file another name, never one that is taken.
pub fn rename(_folder: &File, _from: &str, _to: &str) -> io::Result<()> {
    none()
}

/// Opens it with the application the desktop uses for it.
pub async fn show(_path: &Path) -> Result<(), Failure> {
    missing("opening files is")
}

/// Downloads, Documents and so on.
pub fn usual(_home: &Path) -> Vec<PathBuf> {
    Vec::new()
}

fn none<T>() -> io::Result<T> {
    Err(io::Error::new(ErrorKind::Unsupported, "files are not supported on Windows yet"))
}
