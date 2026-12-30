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

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Name shown on the phone. Defaults to the host name.
    pub name: String,
    pub port: u16,
    /// Network interfaces to listen on besides loopback. Empty means physical
    /// ones and Tailscale. Public addresses are never used either way.
    pub interfaces: Vec<String>,
    pub discovery: Announce,
    /// Only pretend to suspend, reboot and so on.
    pub power_dry_run: bool,
    /// Keyboard layouts such as `cz` or `cz:qwerty`, for desktops whose
    /// layouts cannot be read. KDE Plasma does not need this.
    pub layouts: Vec<String>,
    /// Serve the web client from here instead of the embedded one. Only from
    /// the command line, for work on the client.
    #[serde(skip)]
    pub web: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
        let host = host.trim();
        Config {
            name: if host.is_empty() { "computer" } else { host }.to_string(),
            port: remoteanything_protocol::DEFAULT_PORT,
            interfaces: Vec::new(),
            discovery: Announce::Home,
            power_dry_run: false,
            layouts: Vec::new(),
            web: None,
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
