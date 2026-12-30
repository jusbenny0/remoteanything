//! Everything that is different on Windows. `linux/` has the same modules.
//!
//! A module that cannot do its work yet says so with `OFFERED`, and then clients
//! do not show what depends on it.

// Every call into the system is unsafe there.
#![allow(unsafe_code)]

pub mod apps;
pub mod audio;
pub mod brightness;
pub mod clipboard;
pub mod disk;
pub mod home;
pub mod input;
pub mod keyboard;
pub mod media;
pub mod net;
pub mod power;
pub mod process;
pub mod processes;
pub mod programs;
pub mod screen;
pub mod session;
pub mod tailscale;
pub mod windows;

use std::fs::OpenOptions;
use std::io;
use std::sync::Once;

use ::windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoIncrementMTAUsage, CoInitializeEx, CoUninitialize,
};
use ::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

use crate::error::Failure;

/// Whether a group of requests works here at all.
pub fn offers(feature: &str) -> bool {
    match feature {
        "apps" => apps::OFFERED,
        "audio" => audio::OFFERED,
        "clipboard" => clipboard::OFFERED,
        "files" => disk::OFFERED,
        "player" => media::OFFERED,
        "power" => power::OFFERED,
        "processes" => processes::OFFERED,
        "screen" => screen::OFFERED,
        _ => true,
    }
}

/// For what this version of the agent cannot do on Windows.
fn missing<T>(what: &str) -> Result<T, Failure> {
    Err(Failure::unavailable(format!("{what} not supported on Windows yet")))
}

/// Makes COM usable on every thread. To be called before anything of it, as
/// often as needed.
pub fn with_com() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if let Err(e) = unsafe { CoIncrementMTAUsage() } {
            tracing::error!("COM does not work: {e}");
        }
    });
}

/// Makes the system tell real pixels, not those of an assumed screen.
pub fn aware() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // Fails if it is set already.
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    });
}

/// Runs something on a thread of its own, as the shell of Windows wants it.
/// Blocks until then. `None` if it panicked.
pub fn on_shell_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let thread = std::thread::spawn(move || {
        let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let result = work();
        if ready.is_ok() {
            unsafe { CoUninitialize() };
        }
        result
    });
    thread.join().ok()
}

/// For files that only the user may read. The directory passes its rights on.
pub fn private() -> OpenOptions {
    OpenOptions::new()
}

pub fn host_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

/// Waits until somebody asks the agent to end.
pub fn end() -> io::Result<impl Future<Output = ()>> {
    use tokio::signal::windows::{ctrl_c, ctrl_close, ctrl_logoff, ctrl_shutdown};
    let (mut c, mut close, mut logoff, mut shutdown) =
        (ctrl_c()?, ctrl_close()?, ctrl_logoff()?, ctrl_shutdown()?);
    Ok(async move {
        tokio::select! {
            _ = c.recv() => {}
            _ = close.recv() => {}
            _ = logoff.recv() => {}
            _ = shutdown.recv() => {}
        }
    })
}
