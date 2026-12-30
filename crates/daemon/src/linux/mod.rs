//! Everything that is different on Linux. `win/` has the same modules.

pub mod apps;
pub mod audio;
pub mod brightness;
pub mod clipboard;
pub mod disk;
pub mod home;
pub mod input;
pub mod keyboard;
pub mod layouts;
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
use std::os::unix::fs::OpenOptionsExt;

use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::fmt::writer::BoxMakeWriter;

use crate::files::Dirs;

/// Ready-made remotes for other systems.
pub const ELSEWHERE: &[&str] = &["vlc-windows", "windows-desktops", "windows-snap"];

/// Whether a group of requests works here at all.
pub fn offers(_feature: &str) -> bool {
    true
}

/// For files that only the user may read.
pub fn private() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.mode(0o600);
    options
}

pub fn host_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default()
}

/// What has to happen before everything else.
pub fn start() {}

/// Where messages go: the journal reads them there.
pub fn log(_dirs: &Dirs) -> BoxMakeWriter {
    BoxMakeWriter::new(io::stderr)
}

/// Waits until somebody asks the agent to end.
pub fn end(_dirs: &Dirs) -> io::Result<impl Future<Output = ()>> {
    let (mut term, mut int) = (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
    Ok(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
    })
}
