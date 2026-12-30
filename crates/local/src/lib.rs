//! How programs of one user talk to the agent on the same computer: a Unix
//! socket on Linux, a named pipe on Windows. What they say is described in
//! `remoteanything_protocol::local` and the same everywhere.

mod dirs;
#[cfg(unix)]
#[path = "unix.rs"]
mod sys;
#[cfg(windows)]
#[path = "windows.rs"]
mod sys;

use std::path::Path;

use anyhow::{Context, Result, bail};
use remoteanything_protocol::local::LocalReply;
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub use dirs::Dirs;
pub use sys::{Incoming, Listener, forget};
#[cfg(windows)]
pub use sys::{private, user};

/// A connection to the agent, as `ractl` and other programs of the user have it.
pub struct Local {
    stream: BufReader<sys::Outgoing>,
}

impl Local {
    pub async fn connect(address: &Path) -> Result<Local> {
        let stream = sys::connect(address)
            .await
            .context("the agent is not running on this computer, `ractl doctor` tells more")?;
        Ok(Local { stream: BufReader::new(stream) })
    }

    pub async fn call(&mut self, request: &impl Serialize) -> Result<LocalReply> {
        let mut line = serde_json::to_string(request)?;
        line.push('\n');
        self.stream.get_mut().write_all(line.as_bytes()).await?;
        line.clear();
        self.stream.read_line(&mut line).await?;
        match serde_json::from_str(&line).context("the agent closed the connection")? {
            LocalReply::Error(message) => bail!("{message}"),
            reply => Ok(reply),
        }
    }
}
