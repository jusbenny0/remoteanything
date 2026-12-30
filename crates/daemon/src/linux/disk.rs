//! Files below a folder. The kernel itself opens every path below it, without
//! following symbolic links.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, RenameFlags, ResolveFlags, Stat};
use rustix::io::Errno;

use crate::error::Failure;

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

impl About {
    /// `None` for pipes, devices, links and so on.
    fn new(s: &Stat) -> Option<About> {
        let is_file = match FileType::from_raw_mode(s.st_mode) {
            FileType::Directory => false,
            FileType::RegularFile => true,
            _ => return None,
        };
        #[allow(clippy::unnecessary_cast)] // Differs between processors.
        Some(About {
            is_file,
            size: s.st_size as u64,
            modified: s.st_mtime as i64,
            hidden: false,
            stamp: format!("{} {} {} {}.{}", s.st_dev, s.st_ino, s.st_size, s.st_mtime, s.st_mtime_nsec),
        })
    }
}

/// Opens `rest`, names joined with `/`, below `root`; only a folder if `folder`.
pub fn open(root: &Path, rest: &str, folder: bool) -> io::Result<(File, About)> {
    let explain = |e| match e {
        Errno::ACCESS | Errno::PERM => io::Error::from(ErrorKind::PermissionDenied),
        Errno::NOSYS => io::Error::new(ErrorKind::Unsupported, "files need Linux 5.6 or newer"),
        _ => ErrorKind::NotFound.into(),
    };
    let root_flags = OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::RDONLY;
    let root = rustix::fs::open(root, root_flags, Mode::empty()).map_err(explain)?;
    let handle = if rest.is_empty() {
        root
    } else {
        // Never waits for the other end of a pipe.
        let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
        flags.set(OFlags::DIRECTORY, folder);
        let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
        rustix::fs::openat2(&root, rest, flags, Mode::empty(), resolve).map_err(explain)?
    };
    let stat = rustix::fs::fstat(&handle).map_err(explain)?;
    let about = About::new(&stat).ok_or(ErrorKind::NotFound)?;
    Ok((handle.into(), about))
}

/// Files and folders in a folder, of which `max` are looked at.
pub fn entries(folder: &File, max: usize, wanted: impl Fn(&str) -> bool) -> io::Result<Vec<(String, About)>> {
    let mut entries = Vec::new();
    for found in Dir::read_from(folder)?.take(max) {
        let found = found?;
        // A name that is not UTF-8 could not be asked for.
        let Some(name) = found.file_name().to_str().ok().filter(|name| wanted(name)) else { continue };
        let Ok(stat) = rustix::fs::statat(folder, name, AtFlags::SYMLINK_NOFOLLOW) else { continue };
        entries.extend(About::new(&stat).map(|about| (name.to_string(), about)));
    }
    Ok(entries)
}

/// Whether the system allows this name. `/` and the like are looked at elsewhere.
pub fn is_name(_: &str) -> bool {
    true
}

/// Endings that run something only on this system.
pub fn runs(_: &str) -> bool {
    false
}

/// Where a file is now.
pub fn path(file: &File) -> io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// Free bytes where a folder is.
pub fn room(folder: &File) -> io::Result<u64> {
    let space = rustix::fs::fstatvfs(folder)?;
    Ok(space.f_bavail.saturating_mul(space.f_frsize))
}

pub fn exists(folder: &File, name: &str) -> bool {
    rustix::fs::statat(folder, name, AtFlags::SYMLINK_NOFOLLOW).is_ok()
}

/// Makes a new file.
pub fn create(folder: &File, name: &str) -> io::Result<File> {
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mode = Mode::RUSR | Mode::WUSR | Mode::RGRP | Mode::ROTH;
    Ok(rustix::fs::openat(folder, name, flags, mode)?.into())
}

pub fn remove(folder: &File, name: &str) {
    let _ = rustix::fs::unlinkat(folder, name, AtFlags::empty());
}

/// Gives a file another name, never one that is taken.
pub fn rename(folder: &File, from: &str, to: &str) -> io::Result<()> {
    match rustix::fs::renameat_with(folder, from, folder, to, RenameFlags::NOREPLACE) {
        // Some file systems do not know this; a second name does the same.
        Err(Errno::INVAL | Errno::NOSYS) => {
            Ok(rustix::fs::linkat(folder, from, folder, to, AtFlags::empty())?)
        }
        result => Ok(result?),
    }
}

/// Opens it with the application the desktop uses for it.
pub async fn show(path: &Path) -> Result<(), Failure> {
    // An absolute path, so never an option. The application may live long.
    let mut child = tokio::process::Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| Failure::unavailable(format!("xdg-open: {e}")))?;
    match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
        Ok(Ok(status)) if !status.success() => Err(Failure::failed("no application opens this")),
        _ => Ok(()),
    }
}

/// What the desktop calls Downloads, Documents and so on.
pub fn usual(home: &Path) -> Vec<PathBuf> {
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
