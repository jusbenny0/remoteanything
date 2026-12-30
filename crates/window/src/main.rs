//! `remoteanything`: a small window to connect and remove phones, and the icon
//! next to the clock. Both talk to the agent like `ractl` does; the agent does
//! not need them.

// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod agent;
mod browser;
mod icon;
mod only;
mod owner;
mod server;
mod settings;
mod setup;
mod system;
mod tray;
mod window;
mod words;

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use remoteanything_local::Dirs;

/// Connects phones to this computer. Without options it opens the window.
#[derive(Parser)]
#[command(name = "remoteanything", version)]
struct Args {
    /// Directory given to `remoteanythingd --root`.
    #[arg(long)]
    root: Option<PathBuf>,
    /// Show the code for a phone at once.
    #[arg(long)]
    pair: bool,
    /// Only the icon next to the clock.
    #[arg(long, conflicts_with = "pair")]
    tray: bool,
    /// End the icon, the window and the agent, before an update or removal.
    #[arg(long, conflicts_with_all = ["pair", "tray"])]
    quit: bool,
    /// Print the address of the window instead of opening it, for tests.
    #[arg(long, hide = true)]
    print: bool,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    let _ = system::own();
    if let Err(e) = run(args).await {
        eprintln!("remoteanything: {e:#}");
        std::process::exit(1);
    }
}

async fn quit(dirs: &Dirs) -> Result<()> {
    // The icon first, it would start the agent again on a click.
    for name in ["tray", "window"] {
        for _ in 0..50 {
            if only::Only::claim(dirs, name, only::Wish::Quit)?.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }
    if agent::status(dirs).await.is_some() {
        agent::quit(dirs).await?;
    }
    Ok(())
}

async fn run(args: Args) -> Result<()> {
    let dirs = Dirs::new(args.root.as_deref())?;
    dirs.create()?;
    if args.quit {
        return quit(&dirs).await;
    }
    if args.tray {
        return tray::run(dirs, args.root).await;
    }
    let open = if args.print { browser::print } else { browser::open };
    window::run(dirs, args.root, args.pair, open).await
}
