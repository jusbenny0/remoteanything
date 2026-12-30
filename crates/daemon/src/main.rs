// Windows opens no black window for it then.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
#[cfg(target_os = "linux")]
use remoteanything_daemon::update;
use remoteanything_daemon::{app::App, config::Config, files::Dirs, input, local, process, server, sys};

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
    /// Turn the start at login on or off, and do nothing else.
    #[cfg(windows)]
    #[arg(long, value_name = "on|off", value_parser = ["on", "off"])]
    autostart: Option<String>,
    /// End the running agent, and do nothing else.
    #[cfg(windows)]
    #[arg(long)]
    quit: bool,
    /// Change the sound output, and do nothing else.
    #[cfg(windows)]
    #[arg(long, value_name = "ID", hide = true)]
    use_output: Option<String>,
    /// Finish an update that has begun.
    #[cfg(target_os = "linux")]
    #[arg(long, hide = true)]
    finish_update: bool,
}

fn main() -> Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(begin());
    process::end(runtime);
    result
}

async fn begin() -> Result<()> {
    sys::start();
    let args = Args::parse();
    #[cfg(windows)]
    if let Some(id) = &args.use_output {
        return Ok(sys::audio::switch_output(id)?);
    }
    let dirs = Dirs::new(args.root.as_deref())?;
    #[cfg(windows)]
    {
        if let Some(on) = &args.autostart {
            return Ok(sys::autostart::set(on == "on")?);
        }
        if args.quit {
            anyhow::ensure!(sys::quit(&dirs), "the agent does not end");
            return Ok(());
        }
    }
    let filter = tracing_subscriber::EnvFilter::try_from_env("REMOTEANYTHING_LOG")
        .unwrap_or_else(|_| "info,mdns_sd=error".into());
    tracing_subscriber::fmt().with_env_filter(filter).with_writer(sys::log(&dirs)).init();
    #[cfg(target_os = "linux")]
    if args.finish_update {
        return update::finish(&dirs).await;
    }
    // Nobody may see what is printed on Windows.
    run(args, dirs).await.inspect_err(|e| {
        if cfg!(windows) {
            tracing::error!("{e:#}");
        }
    })
}

async fn run(args: Args, dirs: Dirs) -> Result<()> {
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

    let end = sys::end(&dirs)?;
    tokio::select! {
        () = server::listen(app.clone()) => {}
        () = app.updates.watch() => {}
        () = end => {}
        () = app.quit.notified() => {}
    }
    app.desk.close().await;
    for socket in [dirs.host_socket(), dirs.agent_socket()] {
        remoteanything_local::forget(&socket);
    }
    Ok(())
}
