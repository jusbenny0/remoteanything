//! Questions to the agent, over the same local channel as `ractl`.

use anyhow::{Result, bail};
use remoteanything_local::Dirs;
use remoteanything_local::Local;
use remoteanything_protocol::local::{HostRequest, LocalReply, Status};

pub async fn connect(dirs: &Dirs) -> Result<Local> {
    Local::connect(&dirs.host_socket()).await
}

pub async fn ask(dirs: &Dirs, request: HostRequest) -> Result<LocalReply> {
    connect(dirs).await?.call(&request).await
}

/// `None` when it is not running.
pub async fn status(dirs: &Dirs) -> Option<Status> {
    match ask(dirs, HostRequest::Status).await {
        Ok(LocalReply::Status(status)) => Some(status),
        _ => None,
    }
}

/// Ends the agent, also its connections. It starts again at the next login.
pub async fn quit(dirs: &Dirs) -> Result<()> {
    let mut agent = connect(dirs).await?;
    // It may be gone before it answers.
    let _ = agent.call(&HostRequest::Quit).await;
    for _ in 0..50 {
        if connect(dirs).await.is_err() {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    bail!("the agent does not end")
}
