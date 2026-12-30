//! Text of the clipboard. Reads only when asked, and nothing of it is written
//! to a log.

use std::time::Duration;

use remoteanything_protocol::computer::Clipboard;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::{PCWSTR, w};

use super::programs::wide;
use crate::error::Failure;
use crate::session;

pub const OFFERED: bool = true;

/// Longest text that is sent.
const MAX_TEXT: usize = 512 * 1024;
/// The same text in a message, where some characters take six bytes.
const MAX_JSON: usize = 1000 * 1024;
/// Password managers offer these next to a password.
const SECRET: [PCWSTR; 2] =
    [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")];
/// The same if their number is 0.
const MAY_KEEP: PCWSTR = w!("CanIncludeInClipboardHistory");
const TEXT: u32 = CF_UNICODETEXT.0 as u32;

/// Only one program at a time has it open.
struct Open;

impl Open {
    fn new() -> Result<Open, Failure> {
        for _ in 0..50 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Open);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(Failure::failed("another program keeps the clipboard to itself"))
    }

    /// The bytes of one format.
    fn read<T>(&self, format: u32, read: impl FnOnce(&[u8]) -> T) -> Option<T> {
        unsafe {
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let place = GlobalLock(memory);
            if place.is_null() {
                return None;
            }
            let found = read(std::slice::from_raw_parts(place.cast(), GlobalSize(memory)));
            let _ = GlobalUnlock(memory);
            Some(found)
        }
    }

    fn is_secret(&self) -> bool {
        let has = |name| unsafe {
            let format = RegisterClipboardFormatW(name);
            IsClipboardFormatAvailable(format).is_ok().then_some(format)
        };
        SECRET.into_iter().any(|name| has(name).is_some())
            || has(MAY_KEEP)
                .is_some_and(|f| self.read(f, |b| b.iter().take(4).all(|b| *b == 0)) != Some(false))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn read() -> Result<Clipboard, Failure> {
    let open = Open::new()?;
    if open.is_secret() || unsafe { IsClipboardFormatAvailable(TEXT) }.is_err() {
        return Ok(Clipboard::default());
    }
    let too_long = Clipboard { text: None, too_long: true };
    let text = open.read(TEXT, |bytes| {
        let units = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_ne_bytes(*b));
        let units: Vec<u16> = units.take_while(|u| *u != 0).take(MAX_TEXT + 1).collect();
        (units.len() <= MAX_TEXT).then(|| String::from_utf16_lossy(&units).replace("\r\n", "\n"))
    });
    Ok(match text {
        None => Clipboard::default(),
        Some(None) => too_long,
        Some(Some(text)) if text.len() > MAX_TEXT => too_long,
        Some(Some(text)) if serde_json::to_string(&text).map_or(true, |json| json.len() > MAX_JSON) => {
            too_long
        }
        text => Clipboard { text: text.flatten(), too_long: false },
    })
}

fn write(text: &str) -> Result<(), Failure> {
    let units = wide(text.replace("\r\n", "\n").replace('\n', "\r\n"));
    let _open = Open::new()?;
    unsafe {
        EmptyClipboard().map_err(Failure::failed)?;
        if text.is_empty() {
            return Ok(());
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2).map_err(Failure::failed)?;
        let place = GlobalLock(memory).cast::<u16>();
        if place.is_null() {
            return Err(Failure::failed("no memory for the clipboard"));
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), place, units.len());
        let _ = GlobalUnlock(memory);
        // From here on it belongs to the system, unless that refuses it.
        SetClipboardData(TEXT, Some(HANDLE(memory.0))).map(|_| ()).map_err(|e| {
            let _ = GlobalFree(Some(memory));
            Failure::failed(e)
        })
    }
}

pub async fn get() -> Result<Clipboard, Failure> {
    if session::is_locked().await? {
        return Err(Failure::unavailable("the computer is locked"));
    }
    tokio::task::spawn_blocking(read).await.map_err(Failure::failed)?
}

pub async fn set(text: &str) -> Result<(), Failure> {
    let text = text.to_string();
    tokio::task::spawn_blocking(move || write(&text)).await.map_err(Failure::failed)?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test, because there is one clipboard.
    #[test]
    fn keeps_texts_and_hides_secrets() {
        for text in ["Příliš\nžluťoučký 😀", "", "a"] {
            write(text).unwrap();
            assert_eq!(read().unwrap().text.unwrap_or_default(), text);
        }
        write(&"a".repeat(MAX_TEXT + 1)).unwrap();
        assert_eq!(read().unwrap(), Clipboard { text: None, too_long: true });
        write("password").unwrap();
        unsafe {
            let _open = Open::new().unwrap();
            let mark = GlobalAlloc(GMEM_MOVEABLE, 4).unwrap();
            SetClipboardData(RegisterClipboardFormatW(SECRET[0]), Some(HANDLE(mark.0))).unwrap();
        }
        assert_eq!(read().unwrap(), Clipboard::default());
        write("").unwrap();
    }
}
