//! The start at login: a line in the registry of the user, as other programs
//! have it. A service would not do, because it lives outside the desktop.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::{PCWSTR, w};

use super::programs::wide;

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// What the user has turned off in the Task Manager.
const REFUSED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("RemoteAnything");

pub fn is_on() -> bool {
    let mut first = [0u8; 12];
    let mut size = first.len() as u32;
    unsafe {
        let line = RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None);
        let place = Some(first.as_mut_ptr().cast());
        let kind = RRF_RT_REG_BINARY;
        let refused = RegGetValueW(HKEY_CURRENT_USER, REFUSED, NAME, kind, None, place, Some(&mut size));
        line == ERROR_SUCCESS && !(refused == ERROR_SUCCESS && first[0] & 1 == 1)
    }
}

/// Of this very program file, or of the window next to it, which starts the agent.
pub fn set(on: bool) -> std::io::Result<()> {
    let forget = |key| match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        e => Err(std::io::Error::from_raw_os_error(e.0 as i32)),
    };
    forget(REFUSED)?;
    if !on {
        return forget(RUN);
    }
    let me = std::env::current_exe()?;
    let window = me.with_file_name("remoteanything.exe");
    let line = match window.is_file() {
        true => format!("\"{}\" --tray", window.display()),
        false => format!("\"{}\"", me.display()),
    };
    let line = wide(line);
    let size = (line.len() * 2) as u32;
    let set =
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(line.as_ptr().cast()), size) };
    if set == ERROR_SUCCESS { Ok(()) } else { Err(std::io::Error::from_raw_os_error(set.0 as i32)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_on_and_off() {
        let before = is_on();
        set(true).unwrap();
        assert!(is_on());
        set(false).unwrap();
        assert!(!is_on());
        set(false).unwrap();
        if before {
            set(true).unwrap();
        }
    }
}
