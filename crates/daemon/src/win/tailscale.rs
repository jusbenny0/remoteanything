//! Where the Tailscale service answers.

use std::io;
use std::path::Path;

use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

/// Belongs to the system: only administrators can make a pipe there.
pub const SOCKET: &str = r"\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled";

pub async fn connect(socket: &Path) -> io::Result<NamedPipeClient> {
    ClientOptions::new().open(socket)
}
