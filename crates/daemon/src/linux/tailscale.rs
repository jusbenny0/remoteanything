//! Where the Tailscale service answers.

use std::io;
use std::path::Path;

use tokio::net::UnixStream;

/// Belongs to the system: only root can put a socket there.
pub const SOCKET: &str = "/run/tailscale/tailscaled.sock";

pub async fn connect(socket: &Path) -> io::Result<UnixStream> {
    UnixStream::connect(socket).await
}
