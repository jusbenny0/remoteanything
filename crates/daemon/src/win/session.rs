//! The session of the user at the screen.

use std::time::Duration;

use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::core::PWSTR;

use crate::error::Failure;

const LOCKED: i32 = 0;
const UNLOCKED: i32 = 1;

/// If it is unknown, that is an error, because what depends on it shows
/// something private.
pub async fn is_locked() -> Result<bool, Failure> {
    let unknown = |e: &dyn std::fmt::Display| Failure::unavailable(format!("the session is unknown: {e}"));
    let flags = unsafe {
        let (mut found, mut size) = (PWSTR::null(), 0);
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut found, &mut size)
            .map_err(|e| unknown(&e))?;
        let info = &*found.0.cast::<WTSINFOEXW>();
        let known = size as usize >= size_of::<WTSINFOEXW>() && info.Level == 1;
        let flags = if known { Some(info.Data.WTSInfoExLevel1.SessionFlags) } else { None };
        WTSFreeMemory(found.0.cast());
        flags
    };
    match flags {
        Some(LOCKED) => Ok(true),
        Some(UNLOCKED) => Ok(false),
        _ => Err(unknown(&"Windows does not tell")),
    }
}

/// Returns when the screen is locked, or when nobody can tell any more.
pub async fn locked() {
    // Only windows are told about it, so this asks.
    while matches!(is_locked().await, Ok(false)) {
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}
