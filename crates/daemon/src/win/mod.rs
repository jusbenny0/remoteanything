//! Everything that is different on Windows. `linux/` has the same modules.
//!
//! A module that cannot do its work yet says so with `OFFERED`, and then clients
//! do not show what depends on it.

// Every call into the system is unsafe there.
#![allow(unsafe_code)]

pub mod apps;
pub mod audio;
pub mod autostart;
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
use std::os::windows::io::AsRawHandle;
use std::sync::{Mutex, Once};
use std::time::Duration;

use ::windows::Win32::Foundation::WIN32_ERROR;
use ::windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use ::windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
};
use ::windows::core::HSTRING;
use process::Owned;
use sha2::{Digest, Sha256};
use tokio::signal::windows::{ctrl_c, ctrl_close, ctrl_logoff, ctrl_shutdown};
use tracing_subscriber::fmt::writer::BoxMakeWriter;

use ::windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoIncrementMTAUsage, CoInitializeEx, CoUninitialize,
};
use ::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

use crate::error::Failure;
use crate::files::Dirs;

/// Larger logs are started again.
const MAX_LOG: u64 = 1024 * 1024;

/// Ready-made remotes for programs, commands and shortcuts that Windows does
/// not have. VLC does not tell Windows what it plays and has one of its own.
pub const ELSEWHERE: &[&str] = &[
    "audacious",
    "brightness",
    "cmus",
    "disc",
    "evince",
    "feh",
    "files",
    "gwenview",
    "ir-volume",
    "jriver",
    "kde-launcher",
    "konsole",
    "magnifier",
    "monitor",
    "mpd",
    "okular",
    "okular-read",
    "performance",
    "plasma-desktops",
    "plasma-windows",
    "rhythmbox",
    "steam",
    "sway",
    "terminal",
    "vlc",
    "windows",
    "workspaces",
    "zathura",
];

/// An error of the system as the standard library knows it. Without this its
/// kind is lost.
pub fn io_error(e: ::windows::core::Error) -> io::Error {
    WIN32_ERROR::from_error(&e).map_or_else(|| e.into(), |code| io::Error::from_raw_os_error(code.0 as i32))
}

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

/// What has to happen before everything else.
pub fn start() {
    // Without a window of its own, but messages belong into the one it was
    // started from. Fails if there is none.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    aware();
}

/// Where messages go: to whoever started it, else into a file.
pub fn log(dirs: &Dirs) -> BoxMakeWriter {
    if !io::stderr().as_raw_handle().is_null() {
        return BoxMakeWriter::new(io::stderr);
    }
    let path = dirs.state.join("agent.log");
    let is_long = std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG);
    let mut options = OpenOptions::new();
    options.create(true).write(true).truncate(is_long).append(!is_long);
    match dirs.create().map_err(io::Error::other).and_then(|()| options.open(path)) {
        Ok(file) => BoxMakeWriter::new(Mutex::new(file)),
        Err(_) => BoxMakeWriter::new(io::sink),
    }
}

/// The name of the signal that ends the agent of these directories.
fn signal(dirs: &Dirs) -> HSTRING {
    // Such a name cannot contain the path itself, and `run` differs for everybody.
    let path = dirs.runtime.to_string_lossy().to_lowercase();
    let hash: String = Sha256::digest(path)[..16].iter().map(|b| format!("{b:02x}")).collect();
    HSTRING::from(format!(r"Local\remoteanything-{hash}-end"))
}

/// Waits until somebody asks the agent to end.
pub fn end(dirs: &Dirs) -> io::Result<impl Future<Output = ()>> {
    let security = remoteanything_local::private()?;
    let event = unsafe { CreateEventW(Some(&security.attributes()), true, false, &signal(dirs)) }
        .map_err(io_error)?;
    let (event, (sender, asked)) = (Owned(event), tokio::sync::oneshot::channel());
    std::thread::spawn(move || {
        let event = event;
        unsafe { WaitForSingleObject(event.0, INFINITE) };
        let _ = sender.send(());
    });
    let (mut c, mut close, mut logoff, mut shutdown) =
        (ctrl_c()?, ctrl_close()?, ctrl_logoff()?, ctrl_shutdown()?);
    Ok(async move {
        tokio::select! {
            _ = asked => {}
            _ = c.recv() => {}
            _ = close.recv() => {}
            _ = logoff.recv() => {}
            _ = shutdown.recv() => {}
        }
    })
}

/// Ends the running agent, and waits for that. True if none runs any more.
pub fn quit(dirs: &Dirs) -> bool {
    for _ in 0..100 {
        let Ok(event) = (unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &signal(dirs)) }) else {
            return true;
        };
        let event = Owned(event);
        let _ = unsafe { SetEvent(event.0) };
        drop(event);
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}
