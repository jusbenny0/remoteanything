//! Talks to the daemon on this computer over its Unix socket.

use std::path::Path;

use anyhow::{Context, Result, bail};
use remoteanything_protocol::local::LocalReply;
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

pub struct Local {
    stream: BufReader<UnixStream>,
}

impl Local {
    pub async fn connect(socket: &Path) -> Result<Local> {
        let stream = UnixStream::connect(socket)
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
