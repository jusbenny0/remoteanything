//! Unix sockets, which only their owner can open.

use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;

use anyhow::{Context, Result};
use tokio::net::{UnixListener, UnixStream};

pub type Incoming = UnixStream;
pub type Outgoing = UnixStream;

pub async fn connect(address: &Path) -> io::Result<Outgoing> {
    UnixStream::connect(address).await
}

pub struct Listener(UnixListener);

impl Listener {
    /// Fails if another agent is running.
    pub async fn bind(address: &Path) -> Result<Listener> {
        if UnixStream::connect(address).await.is_ok() {
            anyhow::bail!("another remoteanythingd is already running ({})", address.display());
        }
        let _ = std::fs::remove_file(address);
        let listener =
            UnixListener::bind(address).with_context(|| format!("cannot open {}", address.display()))?;
        std::fs::set_permissions(address, std::fs::Permissions::from_mode(0o600))?;
        Ok(Listener(listener))
    }

    /// The next program of the same user.
    pub async fn accept(&mut self) -> io::Result<Incoming> {
        loop {
            let (stream, _) = self.0.accept().await?;
            let me = rustix::process::getuid().as_raw();
            if stream.peer_cred().map(|c| c.uid()).ok() == Some(me) {
                return Ok(stream);
            }
        }
    }
}

/// Leaves nothing behind at the end.
pub fn forget(address: &Path) {
    let _ = std::fs::remove_file(address);
}

pub fn create_private(dir: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

pub fn make_private(dir: &Path) -> io::Result<()> {
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}
