//! Opens the window. A browser built on Chromium shows a page without tabs and
//! address, like a small program; any other one shows it in a tab.

use anyhow::{Context, Result};

pub type Open = fn(&str) -> Result<()>;

pub fn print(address: &str) -> Result<()> {
    println!("{address}");
    Ok(())
}

/// The size a new window gets; browsers remember it later.
#[cfg(any(target_os = "linux", windows))]
fn small(address: &str) -> [String; 4] {
    [
        format!("--app={address}"),
        "--window-size=440,760".into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
    ]
}

#[cfg(target_os = "linux")]
pub fn open(address: &str) -> Result<()> {
    use std::process::{Command, Stdio};
    let start = |program: &str, arguments: &[String]| {
        let mut command = Command::new(program);
        command.args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command.spawn().map(|mut child| drop(std::thread::spawn(move || child.wait())))
    };
    let usual =
        Command::new("xdg-settings").args(["get", "default-web-browser"]).stderr(Stdio::null()).output();
    let usual = usual.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    for program in programs(&usual) {
        if start(program, &small(address)).is_ok() {
            return Ok(());
        }
    }
    start("xdg-open", &[address.to_string()]).context("no browser can be opened")
}

/// Those built on Chromium, the one a person uses first.
#[cfg(any(target_os = "linux", test))]
fn programs(usual: &str) -> Vec<&'static str> {
    const KNOWN: [&str; 7] = [
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "chromium-browser",
        "brave-browser",
        "microsoft-edge",
        "vivaldi-stable",
    ];
    let usual = usual.trim_end_matches(".desktop");
    let mut known = KNOWN.to_vec();
    known.sort_by_key(|name| *name != usual);
    known
}

/// Edge is a part of Windows. If somebody removed it, the usual browser opens.
#[cfg(windows)]
pub fn open(address: &str) -> Result<()> {
    use std::process::Command;
    for folder in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(folder) = std::env::var_os(folder) else { continue };
        let edge = std::path::Path::new(&folder).join(r"Microsoft\Edge\Application\msedge.exe");
        if edge.is_file() && Command::new(edge).args(small(address)).spawn().is_ok() {
            return Ok(());
        }
    }
    let program = Command::new("rundll32").args(["url.dll,FileProtocolHandler", address]).spawn();
    program.map(drop).context("no browser can be opened")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_browser_comes_first() {
        assert_eq!(programs("chromium.desktop")[0], "chromium");
        assert_eq!(programs("firefox.desktop")[0], "google-chrome-stable");
        assert_eq!(programs("").len(), 7);
    }
}
