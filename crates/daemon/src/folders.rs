//! The folders a device may see. Every path is opened by the kernel below one
//! of them, without following symbolic links, and used through that handle.

use std::io::Read;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use remoteanything_protocol::computer::{Entry, EntryKind, Folder};
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, ResolveFlags, Stat};
use rustix::io::Errno;
use sha2::{Digest, Sha256};

use crate::error::Failure;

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
    pub handle: OwnedFd,
    pub stat: Stat,
}

impl Folders {
    /// Those from the settings, else the usual ones such as Downloads.
    pub fn new(chosen: Option<&[String]>) -> Folders {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let paths = match chosen {
            Some(list) => list.iter().map(|p| expand(p, &home)).collect(),
            None => usual(&home),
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
    pub fn open(&self, path: &str, flags: OFlags) -> Result<Opened, Failure> {
        let missing = || Failure::not_found(format!("there is no {path:?}"));
        let (root, rest) = path.split_once('/').unwrap_or((path, ""));
        let root = &self.0.iter().find(|(name, _)| name == root).ok_or_else(missing)?.1;
        if !rest.is_empty() && !rest.split('/').all(is_name) {
            return Err(missing());
        }
        let explain = |e| match e {
            Errno::ACCESS | Errno::PERM => Failure::failed(format!("{path:?} may not be opened")),
            Errno::NOSYS => Failure::unavailable("files need Linux 5.6 or newer"),
            _ => missing(),
        };
        // Never waits for the other end of a pipe.
        let flags = flags | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let root_flags = OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::RDONLY;
        let root = rustix::fs::open(root, root_flags, Mode::empty()).map_err(explain)?;
        let handle = if rest.is_empty() {
            root
        } else {
            let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
            rustix::fs::openat2(&root, rest, flags, Mode::empty(), resolve).map_err(explain)?
        };
        let stat = rustix::fs::fstat(&handle).map_err(explain)?;
        match FileType::from_raw_mode(stat.st_mode) {
            FileType::RegularFile | FileType::Directory => Ok(Opened { handle, stat }),
            _ => Err(missing()),
        }
    }

    /// Opens a folder.
    pub fn folder(&self, path: &str) -> Result<Opened, Failure> {
        self.open(path, OFlags::RDONLY | OFlags::DIRECTORY)
    }

    /// Opens a file for reading.
    pub fn file(&self, path: &str) -> Result<Opened, Failure> {
        let opened = self.open(path, OFlags::RDONLY)?;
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
                    entries.push(entry(name.clone(), &root.stat).expect("a folder"));
                }
            }
            return Ok(Folder { path: String::new(), entries, next: None });
        }
        let folder = self.folder(path)?;
        for found in Dir::read_from(&folder.handle).map_err(Failure::failed)?.take(MAX_ENTRIES) {
            let found = found.map_err(Failure::failed)?;
            // A name that is not UTF-8 could not be asked for.
            let Ok(name) = found.file_name().to_str() else { continue };
            if !is_name(name) || !hidden && name.starts_with('.') {
                continue;
            }
            let Ok(stat) = rustix::fs::statat(&folder.handle, name, AtFlags::SYMLINK_NOFOLLOW) else {
                continue;
            };
            entries.extend(entry(name.to_string(), &stat));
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

fn entry(name: String, stat: &Stat) -> Option<Entry> {
    let (kind, size) = match FileType::from_raw_mode(stat.st_mode) {
        FileType::Directory => (EntryKind::Folder, 0),
        FileType::RegularFile => (EntryKind::File, stat.st_size as u64),
        _ => return None,
    };
    #[allow(clippy::unnecessary_cast)] // Differs between processors.
    Some(Entry { name, kind, size, modified: stat.st_mtime as i64 })
}

/// A single name, which cannot lead anywhere else.
pub fn is_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && name.len() <= 255 && !name.contains(['/', '\0'])
}

impl Opened {
    pub fn is_file(&self) -> bool {
        FileType::from_raw_mode(self.stat.st_mode) == FileType::RegularFile
    }

    pub fn size(&self) -> u64 {
        self.stat.st_size as u64
    }

    /// Changes with the content.
    pub fn version(&self) -> String {
        let s = &self.stat;
        let all = format!("{} {} {} {}.{}", s.st_dev, s.st_ino, s.st_size, s.st_mtime, s.st_mtime_nsec);
        Sha256::digest(all)[..12].iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Where it is now, for a program that only takes a path.
    pub fn path(&self) -> Result<PathBuf, Failure> {
        use std::os::fd::AsRawFd;
        std::fs::read_link(format!("/proc/self/fd/{}", self.handle.as_raw_fd())).map_err(Failure::failed)
    }
}

/// Whether opening it could run something, judged by name and first bytes.
pub fn is_program(name: &str, handle: OwnedFd) -> bool {
    let ending = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase());
    if ending.is_some_and(|e| PROGRAMS.contains(&e.as_str())) {
        return true;
    }
    let mut start = Vec::new();
    let read = std::fs::File::from(handle).take(64).read_to_end(&mut start);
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

/// What the desktop calls Downloads, Documents and so on.
fn usual(home: &Path) -> Vec<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or(home.join(".config"));
    let text = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let named = |key: &str, english: &str| {
        let line = text.lines().find_map(|l| l.trim().strip_prefix(&format!("XDG_{key}_DIR="))?.into());
        let path: Option<&str> = line.map(|v: &str| v.trim_matches('"'));
        match path {
            Some(p) => p.strip_prefix("$HOME/").map_or_else(|| PathBuf::from(p), |rest| home.join(rest)),
            None => home.join(english),
        }
    };
    [
        named("DOWNLOAD", "Downloads"),
        named("DOCUMENTS", "Documents"),
        named("PICTURES", "Pictures"),
        named("MUSIC", "Music"),
        named("VIDEOS", "Videos"),
        named("DESKTOP", "Desktop"),
    ]
    .into_iter()
    // A folder that is turned off points to the home directory.
    .filter(|p| p != home && *p != home.join("") && p != Path::new("$HOME"))
    .collect()
}

#[cfg(test)]
mod tests {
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

    #[test]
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
        rustix::fs::mknodat(
            rustix::fs::CWD,
            dir.path().join("Shared/pipe"),
            FileType::Fifo,
            Mode::RUSR | Mode::WUSR,
            0,
        )
        .unwrap();
        assert!(f.file("Shared/pipe").is_err());
    }

    #[test]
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
        let list = ["/a/Films".to_string(), "/b/Films".into(), "relative".into()];
        let names: Vec<_> = Folders::new(Some(&list)).0.into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["Films", "Films 2"]);
    }

    #[test]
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
