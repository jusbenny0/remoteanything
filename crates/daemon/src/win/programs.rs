//! Finding programs, and who could replace them.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HANDLE};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_ACCESS_RIGHTS, FILE_ADD_FILE, FILE_APPEND_DATA, FILE_DELETE_CHILD,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_WRITE_DATA, WRITE_DAC, WRITE_OWNER,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{FSCTL_READ_FILE_USN_DATA, USN_RECORD_V2};

/// Programs, in the order in which the system prefers them.
const PROGRAMS: [&str; 4] = ["com", "exe", "bat", "cmd"];
/// Files that something else runs.
const SCRIPTS: [&str; 8] = ["ps1", "vbs", "js", "wsf", "py", "pyw", "msc", "msi"];

/// Text for the system, with the zero at the end.
pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

fn has_ending(path: &Path, endings: &[&str]) -> bool {
    path.extension().is_some_and(|e| endings.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

/// The file that is started for a name. Only folders of the search path count,
/// not the present one or that of the agent, where Windows would look first.
pub fn program(name: &str, search: &OsStr) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let name = if name == "python3" { "python" } else { name };
    let is_program = |file: &PathBuf| std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() > 0);
    let whole = has_ending(Path::new(name), &PROGRAMS).then(|| name.to_string());
    let names: Vec<String> =
        whole.into_iter().chain(PROGRAMS.iter().map(|ending| format!("{name}.{ending}"))).collect();
    std::env::split_paths(search)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| names.iter().map(|name| dir.join(name)).find(is_program))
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

/// Whether the system would let us do one of these with it. Only a clear no
/// counts as one.
fn may(path: &Path, rights: &[FILE_ACCESS_RIGHTS]) -> bool {
    rights.iter().any(|right| {
        let mut options = std::fs::OpenOptions::new();
        // Asks for the right and does nothing with it.
        let opened =
            options.access_mode(right.0).share_mode(7).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(path);
        opened.err().and_then(|e| e.raw_os_error()) != Some(ERROR_ACCESS_DENIED.0 as i32)
    })
}

/// Whether the user, and so any program of the user, could put something else
/// there: another content, another file, or another folder above it.
pub fn is_replaceable(path: &Path) -> bool {
    let Ok(path) = path.canonicalize() else { return path.exists() };
    may(&path, &[FILE_WRITE_DATA, FILE_APPEND_DATA, DELETE, WRITE_DAC, WRITE_OWNER])
        || path.parent().is_some_and(|dir| may(dir, &[FILE_ADD_FILE]))
        // Nobody replaces the root of a disk.
        || path.ancestors().skip(1).filter(|dir| dir.parent().is_some()).any(|dir| {
            may(dir, &[DELETE, FILE_DELETE_CHILD, WRITE_DAC, WRITE_OWNER])
        })
}

pub fn is_executable(path: &Path) -> bool {
    has_ending(path, &PROGRAMS) || has_ending(path, &SCRIPTS)
}

/// Changes with the content, without reading it. `None` if nothing can tell.
///
/// Anybody can set the times of a file, so the journal of the disk is asked,
/// which numbers every change.
pub fn stamp_of(path: &Path) -> Option<String> {
    let file = std::fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES.0).open(path).ok()?;
    let mut answer = [0u64; 128];
    let mut size = 0;
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            FSCTL_READ_FILE_USN_DATA,
            None,
            0,
            Some(answer.as_mut_ptr().cast()),
            size_of_val(&answer) as u32,
            Some(&mut size),
            None,
        )
        .ok()?;
    }
    if (size as usize) < size_of::<USN_RECORD_V2>() {
        return None;
    }
    let record = unsafe { &*answer.as_ptr().cast::<USN_RECORD_V2>() };
    // 0 means that the disk has no journal.
    if record.MajorVersion != 2 || record.Usn == 0 {
        return None;
    }
    let len = file.metadata().ok()?.file_size();
    Some(format!("{len} {} {}", record.FileReferenceNumber, record.Usn))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpreters_are_recognised() {
        assert_eq!(command_name(r"C:\Python\Python3.14.EXE"), "python3.14");
        assert_eq!((command_name("bash"), command_name("py.exe")), ("bash".into(), "python".into()));
    }

    #[test]
    fn finds_programs_only_on_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let search = dir.path().as_os_str();
        std::fs::write(dir.path().join("Tool.EXE"), "x").unwrap();
        std::fs::write(dir.path().join("python.exe"), "x").unwrap();
        std::fs::write(dir.path().join("empty.exe"), "").unwrap();
        std::fs::write(dir.path().join("note.txt"), "x").unwrap();
        assert!(program("tool", search).is_some() && program("tool.exe", search).is_some());
        assert!(program("python3", search).unwrap().ends_with("python.exe"));
        for missing in ["empty", "note", "note.txt", "cmd", ""] {
            assert!(program(missing, search).is_none(), "{missing}");
        }
        assert!(program("cmd", &std::env::var_os("PATH").unwrap()).is_some());
        assert!(is_path(r"a\b") && is_path("a/b") && is_path("c:a") && !is_path("a.exe"));
    }

    #[test]
    fn a_changed_file_has_another_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.exe");
        std::fs::write(&file, "one").unwrap();
        assert!(is_replaceable(&file) && is_executable(&file));
        // Without a journal everything is read, so there is nothing to compare.
        let Some(before) = stamp_of(&file) else { return };
        assert_eq!(stamp_of(&file), Some(before.clone()));
        let times = std::fs::metadata(&file).unwrap().modified().unwrap();
        std::fs::write(&file, "two").unwrap();
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(times).unwrap();
        assert_ne!(stamp_of(&file), Some(before));
    }
}
