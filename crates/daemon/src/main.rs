use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use remoteanything_daemon::{app::App, config::Config, files::Dirs, input, local, server, update};
use tokio::signal::unix::{SignalKind, signal};

/// The RemoteAnything agent. Pair a phone with `ractl pair`.
#[derive(Parser)]
#[command(name = "remoteanythingd", version)]
struct Args {
    /// Keep all files below this directory instead of the usual places.
    #[arg(long)]
    root: Option<PathBuf>,
    /// Listen on another port.
    #[arg(long)]
    port: Option<u16>,
    /// Only pretend to suspend, reboot and so on.
    #[arg(long)]
    power_dry_run: bool,
    /// Serve the web client from this directory, for work on it.
    #[arg(long, value_name = "DIR")]
    web: Option<PathBuf>,
    /// Finish an update to this version, which was unpacked already.
    #[arg(long, value_name = "VERSION", hide = true)]
    replace_by: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let filter = tracing_subscriber::EnvFilter::try_from_env("REMOTEANYTHING_LOG")
        .unwrap_or_else(|_| "info,mdns_sd=error".into());
    tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).init();
    let args = Args::parse();
    let dirs = Dirs::new(args.root.as_deref())?;
    if let Some(version) = &args.replace_by {
        return update::replace_by(version, &dirs).await;
    }
    let mut config = Config::load(&dirs.config)?;
    config.port = args.port.unwrap_or(config.port);
    config.web = args.web;
    config.root = args.root;
    config.power_dry_run |= args.power_dry_run;

    let input = input::desktop(config.layouts.clone());
    if let Some(problem) = input::problem() {
        tracing::warn!("mouse and keyboard will not work: {problem}");
    }
    let app = Arc::new(App::new(&dirs, config, input)?);
    local::start(app.clone(), &dirs).await?;

    let (mut term, mut int) = (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
    tokio::select! {
        () = server::listen(app.clone()) => {}
        () = app.updates.watch() => {}
        _ = term.recv() => {}
        _ = int.recv() => {}
    }
    app.desk.close().await;
    for socket in [dirs.host_socket(), dirs.agent_socket()] {
        let _ = std::fs::remove_file(socket);
    }
    Ok(())
}
