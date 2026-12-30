//! `config.toml`. Every setting has a default; the file is optional.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::files;

/// Where the computer announces its name, address and fingerprint over mDNS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Announce {
    /// Only in networks chosen in `remoteanything-setup`.
    Home,
    /// In every local network, including foreign ones.
    Everywhere,
    Off,
}

/// Local networks whose devices may connect. Tailscale does not depend on this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Networks {
    /// Only those chosen in `remoteanything-setup`.
    Home,
    /// All, including foreign ones.
    Everywhere,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Name shown on the phone. Defaults to the host name.
    pub name: String,
    pub port: u16,
    pub networks: Networks,
    /// Network interfaces to listen on besides loopback, whatever network they
    /// are in. Empty means `networks` and Tailscale. Public addresses are never
    /// used either way.
    pub interfaces: Vec<String>,
    pub discovery: Announce,
    /// Folders for devices with the permission `files`, else Downloads,
    /// Documents and so on.
    pub folders: Option<Vec<String>>,
    /// Use a certificate for the Tailscale name that browsers trust. Puts that
    /// name into public logs.
    pub tailscale_https: bool,
    /// Only tests use another one.
    #[serde(skip)]
    pub tailscale_socket: PathBuf,
    /// Ask GitHub once a day whether there is a newer version, and let devices
    /// with the permission `update` install it.
    pub updates: bool,
    /// Only pretend to suspend, reboot and so on.
    pub power_dry_run: bool,
    /// Keyboard layouts such as `cz` or `cz:qwerty`, for desktops whose
    /// layouts cannot be read. KDE Plasma does not need this.
    pub layouts: Vec<String>,
    /// Serve the web client from here instead of the embedded one. Only from
    /// the command line, for work on the client.
    #[serde(skip)]
    pub web: Option<PathBuf>,
    /// The directory given with `--root`.
    #[serde(skip)]
    pub root: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
        let host = host.trim();
        Config {
            name: if host.is_empty() { "computer" } else { host }.to_string(),
            port: remoteanything_protocol::DEFAULT_PORT,
            networks: Networks::Home,
            interfaces: Vec::new(),
            discovery: Announce::Home,
            folders: None,
            tailscale_https: false,
            tailscale_socket: crate::tailscale::SOCKET.into(),
            updates: true,
            power_dry_run: false,
            layouts: Vec::new(),
            web: None,
            root: None,
        }
    }
}

impl Config {
    pub fn load(dir: &Path) -> Result<Config> {
        let path = dir.join("config.toml");
        match files::read_optional(&path)? {
            None => Ok(Config::default()),
            Some(bytes) => toml::from_str(std::str::from_utf8(&bytes)?)
                .with_context(|| format!("{} is not valid", path.display())),
        }
    }
}
