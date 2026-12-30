//! Files below a folder. Every folder on the way is opened and held, so that
//! nobody can put something else in its place meanwhile, and links to other
//! places are refused.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_SHARING_VIOLATION, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_NAME_NORMALIZED, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_DISK, FileAttributeTagInfo, GetDiskFreeSpaceExW,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetFileType, GetFinalPathNameByHandleW,
    MOVE_FILE_FLAGS, MoveFileExW, ReOpenFile,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    AssocIsDangerous, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
    FOLDERID_Pictures, FOLDERID_Videos, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
    SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR};

use super::programs::wide;
use super::{io_error, on_shell_thread};
use crate::error::Failure;

pub const OFFERED: bool = true;

/// Links that lead to another name, as opposed to files that are only stored
/// elsewhere, such as those of OneDrive.
const ANOTHER_NAME: u32 = 0x2000_0000;
/// Between 1601 and 1970, in units of 100 ns.
const EPOCH: i64 = 116_444_736_000_000_000;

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

fn seconds(time: u64) -> i64 {
    (time as i64 - EPOCH).div_euclid(10_000_000)
}

fn number(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

fn handle(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

fn about(file: &File) -> io::Result<About> {
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        if GetFileType(handle(file)) != FILE_TYPE_DISK {
            return Err(ErrorKind::NotFound.into());
        }
        GetFileInformationByHandle(handle(file), &mut i).map_err(io_error)?;
    }
    let time = number(i.ftLastWriteTime.dwHighDateTime, i.ftLastWriteTime.dwLowDateTime);
    let size = number(i.nFileSizeHigh, i.nFileSizeLow);
    let index = number(i.nFileIndexHigh, i.nFileIndexLow);
    Ok(About {
        is_file: i.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0,
        size,
        modified: seconds(time),
        hidden: i.dwFileAttributes & FILE_ATTRIBUTE_HIDDEN.0 != 0,
        stamp: format!("{} {index} {size} {time}", i.dwVolumeSerialNumber),
    })
}

/// Opens one name. As long as it is held, it cannot be renamed or deleted.
fn hold(path: &Path, flags: u32) -> io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.access_mode(FILE_GENERIC_READ.0).share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0);
    let file = options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | flags).open(path);
    file.map_err(|e| match e.raw_os_error() {
        Some(code) if code == ERROR_SHARING_VIOLATION.0 as i32 => {
            io::Error::new(ErrorKind::PermissionDenied, "another program uses it")
        }
        _ => e,
    })
}

/// The same for a name below a folder: never a link to somewhere else.
fn step(path: &Path) -> io::Result<File> {
    let file = hold(path, FILE_FLAG_OPEN_REPARSE_POINT.0)?;
    let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
    let size = size_of_val(&tag) as u32;
    unsafe {
        let place = (&raw mut tag).cast();
        GetFileInformationByHandleEx(handle(&file), FileAttributeTagInfo, place, size).map_err(io_error)?;
    }
    if tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
        return Ok(file);
    }
    if tag.ReparseTag & ANOTHER_NAME != 0 {
        return Err(ErrorKind::NotFound.into());
    }
    // Its content is somewhere else, and the system gets it. The name is still
    // held, so it is the same file.
    hold(path, 0)
}

/// Opens `rest`, names joined with `/`, below `root`; only a folder if `folder`.
pub fn open(root: &Path, rest: &str, folder: bool) -> io::Result<(File, About)> {
    let mut last = hold(root, 0)?;
    // With its real name and a prefix that turns off all special names.
    let mut path = real(&last)?;
    let mut above = Vec::new();
    for name in rest.split('/').filter(|name| !name.is_empty()) {
        path.push(name);
        above.push(std::mem::replace(&mut last, step(&path)?));
    }
    let about = about(&last)?;
    if folder && about.is_file {
        return Err(ErrorKind::NotFound.into());
    }
    if about.is_file {
        // From here on others may rename and delete it, as on other systems.
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let again = unsafe { ReOpenFile(handle(&last), FILE_GENERIC_READ.0, share, Default::default())? };
        last = unsafe { File::from_raw_handle(again.0) };
    }
    Ok((last, about))
}

/// Files and folders in a folder, of which `max` are looked at.
pub fn entries(folder: &File, max: usize, wanted: impl Fn(&str) -> bool) -> io::Result<Vec<(String, About)>> {
    let mut entries = Vec::new();
    for found in std::fs::read_dir(real(folder)?)?.take(max) {
        let found = found?;
        // A name that is not proper Unicode could not be asked for.
        let Some(name) = found.file_name().to_str().filter(|name| wanted(name)).map(str::to_string) else {
            continue;
        };
        let Ok(m) = found.metadata() else { continue };
        if m.file_type().is_symlink() {
            continue;
        }
        let (is_file, hidden) = (m.is_file(), m.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 != 0);
        let modified = seconds(m.last_write_time());
        entries.push((name, About { is_file, size: m.file_size(), modified, hidden, stamp: String::new() }));
    }
    Ok(entries)
}

/// Whether the system allows this name, and means a file by it.
pub fn is_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |device: &str| {
        let number = stem.strip_prefix(device).map(|n| n.chars().collect::<Vec<_>>());
        matches!(number.as_deref(), Some(['0'..='9' | '¹' | '²' | '³']))
    };
    let is_device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        || numbered("COM")
        || numbered("LPT");
    !is_device
        && !name.ends_with(['.', ' '])
        && name.encode_utf16().count() <= 255
        && !name.chars().any(|c| c.is_control() || "\\:*?\"<>|".contains(c))
}

/// Endings that run something only on this system.
pub fn runs(ending: &str) -> bool {
    const MORE: [&str; 24] = [
        "appref-ms",
        "application",
        "appx",
        "appxbundle",
        "chm",
        "cpl",
        "diagcab",
        "gadget",
        "hta",
        "inf",
        "iso",
        "img",
        "library-ms",
        "msc",
        "msix",
        "msixbundle",
        "pif",
        "ps1",
        "reg",
        "scf",
        "scr",
        "search-ms",
        "url",
        "website",
    ];
    MORE.contains(&ending) || unsafe { AssocIsDangerous(&HSTRING::from(format!(".{ending}"))) }.as_bool()
}

/// Where a file is now, as the system calls it: `\\?\C:\...`.
fn real(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0; 1024];
    loop {
        let count = unsafe { GetFinalPathNameByHandleW(handle(file), &mut buffer, FILE_NAME_NORMALIZED) };
        match count as usize {
            0 => return Err(io::Error::last_os_error()),
            n if n < buffer.len() => {
                use std::os::windows::ffi::OsStringExt;
                return Ok(std::ffi::OsString::from_wide(&buffer[..n]).into());
            }
            n => buffer.resize(n + 1, 0),
        }
    }
}

/// Where a file is now, as programs understand it.
pub fn path(file: &File) -> io::Result<PathBuf> {
    let real = real(file)?;
    let text = real.to_string_lossy();
    Ok(match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(share), _) => format!(r"\\{share}").into(),
        (_, Some(path)) => path.into(),
        _ => real,
    })
}

/// Free bytes where a folder is.
pub fn room(folder: &File) -> io::Result<u64> {
    let mut free = 0;
    let path = wide(real(folder)?);
    unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut free), None, None) }.map_err(io_error)?;
    Ok(free)
}

/// Its folder is held, so the path stays right.
fn inside(folder: &File, name: &str) -> io::Result<PathBuf> {
    Ok(real(folder)?.join(name))
}

pub fn exists(folder: &File, name: &str) -> bool {
    inside(folder, name).is_ok_and(|path| path.symlink_metadata().is_ok())
}

/// Makes a new file.
pub fn create(folder: &File, name: &str) -> io::Result<File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(inside(folder, name)?)
}

pub fn remove(folder: &File, name: &str) {
    let _ = inside(folder, name).and_then(std::fs::remove_file);
}

/// Gives a file another name, never one that is taken.
pub fn rename(folder: &File, from: &str, to: &str) -> io::Result<()> {
    let (from, to) = (wide(inside(folder, from)?), wide(inside(folder, to)?));
    // Unlike the function of the standard library, this one replaces nothing.
    unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVE_FILE_FLAGS(0)) }
        .map_err(io_error)?;
    Ok(())
}

/// Opens it with the application the desktop uses for it.
pub async fn show(path: &Path) -> Result<(), Failure> {
    let path = path.to_path_buf();
    let work = move || on_shell_thread(move || run(path.as_os_str()));
    let opened = tokio::task::spawn_blocking(work).await.map_err(Failure::failed)?;
    opened.unwrap_or_else(|| Ok(())).map_err(|e| {
        tracing::debug!("cannot open a file: {e}");
        Failure::failed("no application opens this")
    })
}

/// Opens a file, or something else that the desktop knows by a name.
pub fn run(what: &std::ffi::OsStr) -> windows::core::Result<()> {
    let what = wide(what);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(what.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
}

/// Downloads, Documents and so on, wherever the user has them.
pub fn usual(home: &Path) -> Vec<PathBuf> {
    let known = |id: &windows::core::GUID| unsafe {
        let found = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = found.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(found.0.cast()));
        path
    };
    let all = [
        &FOLDERID_Downloads,
        &FOLDERID_Documents,
        &FOLDERID_Pictures,
        &FOLDERID_Music,
        &FOLDERID_Videos,
        &FOLDERID_Desktop,
    ];
    all.into_iter().filter_map(known).filter(|p| p != home).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_mean_something_else() {
        for good in ["a.txt", "console.txt", "com.txt", "COM10", ".hidden", "ž 😀", "nul-1"] {
            assert!(is_name(good), "{good}");
        }
        for bad in
            ["a:b", "a\\b", "a.", "a ", "NUL", "nul.txt", "com1", "LPT9.a", "COM¹", "a?", "a\nb", "aux .c"]
        {
            assert!(!is_name(bad), "{bad}");
        }
        assert!(runs("scr") && runs("exe") && runs("lnk") && !runs("txt") && !runs("pdf"));
    }

    /// A junction needs no rights, so any program of the user can make one.
    #[test]
    fn links_lead_nowhere() {
        let dir = tempfile::tempdir().unwrap();
        let (root, secret) = (dir.path().join("root"), dir.path().join("secret"));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir(&secret).unwrap();
        std::fs::write(secret.join("a.txt"), "secret").unwrap();
        std::fs::write(root.join("sub/b.txt"), "open").unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([root.join("link"), secret.clone()])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        assert!(std::fs::read(root.join("link/a.txt")).is_ok());
        assert!(open(&root, "link", true).is_err() && open(&root, "link/a.txt", false).is_err());
        let (folder, about) = open(&root, "", true).unwrap();
        assert!(!about.is_file);
        let names: Vec<_> = entries(&folder, 10, |_| true).unwrap().into_iter().map(|e| e.0).collect();
        assert_eq!(names, ["sub"]);
        assert!(open(&root, "sub/b.txt", true).is_err());

        let (file, about) = open(&root, "sub/b.txt", false).unwrap();
        assert_eq!((about.is_file, about.size), (true, 4));
        // Others may still rename a file that is being read.
        std::fs::rename(root.join("sub/b.txt"), root.join("sub/c.txt")).unwrap();
        assert!(path(&file).unwrap().ends_with("sub/c.txt"));
    }

    #[test]
    fn a_new_file_replaces_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, _) = open(dir.path(), "", true).unwrap();
        drop(create(&folder, "a").unwrap());
        drop(create(&folder, "b").unwrap());
        assert!(create(&folder, "a").is_err());
        assert_eq!(rename(&folder, "a", "b").unwrap_err().kind(), ErrorKind::AlreadyExists);
        rename(&folder, "a", "c").unwrap();
        remove(&folder, "b");
        assert!(exists(&folder, "c") && !exists(&folder, "a") && !exists(&folder, "b"));
        assert!(room(&folder).unwrap() > 0);
        // The folder that is worked in stays where it is.
        assert!(std::fs::rename(dir.path(), dir.path().with_extension("away")).is_err());
    }
}
