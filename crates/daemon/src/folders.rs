//! The folders a device may see. Every path is opened below one of them, without
//! following links, and used through that handle.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use remoteanything_protocol::computer::{Entry, EntryKind, Folder};
use sha2::{Digest, Sha256};

use crate::error::Failure;
use crate::sys::disk::{self, About};
use crate::sys::programs;

const PAGE: usize = 500;
/// Read for one listing; a folder with more is cut there.
const MAX_ENTRIES: usize = 50_000;
/// Endings that a double click could run instead of showing.
const PROGRAMS: &[&str] = &[
    "desktop",
    "sh",
    "bash",
    "zsh",
    "fish",
    "csh",
    "py",
    "pyw",
    "pyz",
    "pl",
    "rb",
    "lua",
    "js",
    "mjs",
    "jar",
    "jnlp",
    "run",
    "bin",
    "elf",
    "appimage",
    "exe",
    "msi",
    "com",
    "bat",
    "cmd",
    "ps1",
    "vbs",
    "wsf",
    "lnk",
    "url",
    "deb",
    "rpm",
    "flatpak",
    "flatpakref",
    "flatpakrepo",
    "snap",
    "service",
    "kwinscript",
    "plasmoid",
];

pub struct Folders(Vec<(String, PathBuf)>);

/// Something below an allowed folder, opened.
pub struct Opened {
    pub handle: File,
    pub about: About,
}

impl Folders {
    /// Those from the settings, else the usual ones such as Downloads.
    pub fn new(chosen: Option<&[String]>) -> Folders {
        let home = programs::home();
        let paths = match chosen {
            Some(list) => list.iter().map(|p| expand(p, &home)).collect(),
            None => disk::usual(&home),
        };
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for path in paths.into_iter().filter(|p: &PathBuf| p.is_absolute()) {
            let base = path.file_name().map_or("computer".into(), |n| n.to_string_lossy().into_owned());
            let names = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base} {n}")));
            let name = names.into_iter().find(|n| found.iter().all(|(taken, _)| taken != n));
            found.push((name.expect("there is always another number"), path));
        }
        Folders(found)
    }

    /// Opens a path such as `Downloads/a/b.pdf`.
    pub fn open(&self, path: &str) -> Result<Opened, Failure> {
        self.open_as(path, false)
    }

    fn open_as(&self, path: &str, folder: bool) -> Result<Opened, Failure> {
        let missing = || Failure::not_found(format!("there is no {path:?}"));
        let (root, rest) = path.split_once('/').unwrap_or((path, ""));
        let root = &self.0.iter().find(|(name, _)| name == root).ok_or_else(missing)?.1;
        if !rest.is_empty() && !rest.split('/').all(is_name) {
            return Err(missing());
        }
        let opened = disk::open(root, rest, folder).map_err(|e| match e.kind() {
            ErrorKind::PermissionDenied => Failure::failed(format!("{path:?} may not be opened")),
            ErrorKind::Unsupported => Failure::unavailable(e),
            _ => missing(),
        })?;
        Ok(Opened { handle: opened.0, about: opened.1 })
    }

    /// Opens a folder.
    pub fn folder(&self, path: &str) -> Result<Opened, Failure> {
        self.open_as(path, true)
    }

    /// Opens a file for reading.
    pub fn file(&self, path: &str) -> Result<Opened, Failure> {
        let opened = self.open(path)?;
        if !opened.is_file() {
            return Err(Failure::bad_request(format!("{path:?} is a folder")));
        }
        Ok(opened)
    }

    pub fn list(&self, path: &str, hidden: bool, after: Option<&str>) -> Result<Folder, Failure> {
        let mut entries = Vec::new();
        if path.is_empty() {
            for (name, _) in &self.0 {
                if let Ok(root) = self.folder(name) {
                    entries.push(entry(name.clone(), &root.about));
                }
            }
            return Ok(Folder { path: String::new(), entries, next: None });
        }
        let folder = self.folder(path)?;
        let wanted = |name: &str| is_name(name) && (hidden || !name.starts_with('.'));
        for (name, about) in disk::entries(&folder.handle, MAX_ENTRIES, wanted).map_err(Failure::failed)? {
            if hidden || !about.hidden {
                entries.push(entry(name, &about));
            }
        }
        entries.sort_by_cached_key(place);
        if let Some(after) = after {
            let (kind, name) = match after.split_once(':') {
                Some(("folder", name)) => (EntryKind::Folder, name),
                Some(("file", name)) => (EntryKind::File, name),
                _ => return Err(Failure::bad_request("after has to come from next")),
            };
            // Also right if that entry has been deleted meanwhile.
            let last = place(&Entry { name: name.into(), kind, size: 0, modified: 0 });
            entries.retain(|e| place(e) > last);
        }
        let more = entries.len() > PAGE;
        entries.truncate(PAGE);
        let next = entries
            .last()
            .filter(|_| more)
            .map(|e| format!("{}:{}", if e.kind == EntryKind::Folder { "folder" } else { "file" }, e.name));
        Ok(Folder { path: path.into(), entries, next })
    }
}

/// Folders first, then by name.
fn place(e: &Entry) -> (bool, String, String) {
    (e.kind == EntryKind::File, e.name.to_lowercase(), e.name.clone())
}

fn entry(name: String, about: &About) -> Entry {
    let (kind, size) = if about.is_file { (EntryKind::File, about.size) } else { (EntryKind::Folder, 0) };
    Entry { name, kind, size, modified: about.modified }
}

/// A single name, which cannot lead anywhere else.
pub fn is_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name.len() <= 255
        && !name.contains(['/', '\0'])
        && disk::is_name(name)
}

impl Opened {
    pub fn is_file(&self) -> bool {
        self.about.is_file
    }

    pub fn size(&self) -> u64 {
        self.about.size
    }

    /// Changes with the content.
    pub fn version(&self) -> String {
        Sha256::digest(&self.about.stamp)[..12].iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Where it is now, for a program that only takes a path.
    pub fn path(&self) -> Result<PathBuf, Failure> {
        disk::path(&self.handle).map_err(Failure::failed)
    }
}

/// Whether opening it could run something, judged by name and first bytes.
pub fn is_program(name: &str, handle: File) -> bool {
    let ending = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase());
    if ending.is_some_and(|e| PROGRAMS.contains(&e.as_str()) || disk::runs(&e)) {
        return true;
    }
    let mut start = Vec::new();
    let read = handle.take(64).read_to_end(&mut start);
    read.is_err()
        || [&b"#!"[..], b"\x7fELF", b"MZ"].iter().any(|magic| start.starts_with(magic))
        || start.windows(15).any(|w| w == b"[Desktop Entry]")
}

fn expand(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with('/') => home.join(&rest[1..]),
        _ => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    use super::*;

    fn folders() -> (tempfile::TempDir, Folders) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Shared");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(dir.path().join("secret"), "secret").unwrap();
        for name in ["b.txt", "A.txt", ".hidden", "sub/c.txt"] {
            std::fs::write(root.join(name), name).unwrap();
        }
        symlink("../secret", root.join("link")).unwrap();
        symlink("..", root.join("up")).unwrap();
        symlink("sub", root.join("inside")).unwrap();
        let folders = Folders::new(Some(&[root.display().to_string()]));
        (dir, folders)
    }

    /// `mklink` makes both kinds, and only administrators may.
    #[cfg(windows)]
    fn symlink(to: &str, link: PathBuf) -> std::io::Result<()> {
        if to == "../secret" {
            std::os::windows::fs::symlink_file(r"..\secret", link)
        } else {
            std::os::windows::fs::symlink_dir(to, link)
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "there are no files on Windows yet")]
    fn nothing_leads_outside() {
        let (dir, f) = folders();
        assert!(f.file("Shared/sub/c.txt").is_ok() && f.folder("Shared/sub").is_ok());
        let secret = dir.path().join("secret").display().to_string();
        for bad in [
            "Shared/link",
            "Shared/up/secret",
            "Shared/inside/c.txt",
            "Shared/../secret",
            "Shared/sub/../../secret",
            "Shared//b.txt",
            "Shared/./b.txt",
            "Shared/none",
            "Other",
            "..",
            "/",
            &secret,
            "Shared/a\0b",
        ] {
            assert!(f.file(bad).is_err() && f.folder(bad).is_err(), "{bad:?}");
        }
        assert!(f.file("Shared/sub").is_err() && f.folder("Shared/b.txt").is_err());
        // A pipe would block, and is no file.
        #[cfg(unix)]
        rustix::fs::mknodat(
            rustix::fs::CWD,
            dir.path().join("Shared/pipe"),
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
            0,
        )
        .unwrap();
        assert!(f.file("Shared/pipe").is_err(), "also where there is none");
    }

    #[test]
    #[cfg_attr(windows, ignore = "there are no files on Windows yet")]
    fn lists_in_order_and_in_pages() {
        let (dir, f) = folders();
        let names = |f: &Folder| f.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&f.list("", false, None).unwrap()), ["Shared"]);
        assert_eq!(names(&f.list("Shared", false, None).unwrap()), ["sub", "A.txt", "b.txt"]);
        assert_eq!(names(&f.list("Shared", true, None).unwrap()), ["sub", ".hidden", "A.txt", "b.txt"]);
        let many = dir.path().join("Shared/sub");
        for i in 0..PAGE + 20 {
            std::fs::write(many.join(format!("{i:04}")), "").unwrap();
        }
        let first = f.list("Shared/sub", false, None).unwrap();
        let next = first.next.clone().unwrap();
        std::fs::remove_file(many.join(&first.entries.last().unwrap().name)).unwrap();
        let second = f.list("Shared/sub", false, Some(&next)).unwrap();
        assert_eq!((first.entries.len(), second.entries.len(), second.next.clone()), (PAGE, 21, None));
        assert!(second.entries.iter().all(|e| !first.entries.contains(e)));
        assert!(f.list("Shared", false, Some("x")).is_err());
    }

    #[test]
    fn same_names_get_a_number() {
        let root = if cfg!(windows) { "C:" } else { "" };
        let list = [format!("{root}/a/Films"), format!("{root}/b/Films"), "relative".into()];
        let names: Vec<_> = Folders::new(Some(&list)).0.into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["Films", "Films 2"]);
    }

    #[test]
    #[cfg_attr(windows, ignore = "there are no files on Windows yet")]
    fn programs_are_recognised() {
        let (dir, f) = folders();
        let is = |name: &str, content: &[u8]| {
            std::fs::write(dir.path().join("Shared").join(name), content).unwrap();
            is_program(name, f.file(&format!("Shared/{name}")).unwrap().handle)
        };
        assert!(!is("a.pdf", b"%PDF") && !is("film.mkv", b"") && !is("note", b"text"));
        assert!(is("a.SH", b"") && is("a.txt", b"#!/bin/sh") && is("tool", b"\x7fELF"));
        assert!(is("x", b"# hi\n[Desktop Entry]\nExec=a"));
    }
}
