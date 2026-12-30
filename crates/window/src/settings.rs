//! The page about the network. Its values live where `ractl` and
//! `remoteanything-setup` keep them, `config.toml` and `home-networks`; here is no
//! other copy.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use toml_edit::{DocumentMut, value};

/// What `config.toml` says, or what holds without it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settings {
    pub port: u16,
    /// Every private network, also foreign ones.
    pub everywhere: bool,
    /// Phones find the computer by its name.
    pub search: bool,
    /// `interfaces` is set, and then the networks do not count.
    pub interfaces: bool,
}

fn document(config: &Path) -> Result<DocumentMut> {
    let path = config.join("config.toml");
    match std::fs::read_to_string(&path) {
        Ok(text) => text.parse().with_context(|| format!("{} is not valid", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn read(document: &DocumentMut) -> Settings {
    let word = |key: &str| document.get(key).and_then(|v| v.as_str());
    let port = document.get("port").and_then(|v| v.as_integer()).and_then(|n| n.try_into().ok());
    Settings {
        port: port.unwrap_or(remoteanything_protocol::DEFAULT_PORT),
        everywhere: word("networks") == Some("everywhere"),
        search: word("discovery") != Some("off"),
        interfaces: document.get("interfaces").and_then(|v| v.as_array()).is_some_and(|a| !a.is_empty()),
    }
}

/// What a person set on the page.
#[derive(Debug, Clone, Deserialize)]
pub struct Wanted {
    pub port: u16,
    pub everywhere: bool,
    pub search: bool,
    pub tailscale: bool,
    pub home: Vec<String>,
    pub forget: Vec<String>,
}

pub fn load(config: &Path) -> Result<Settings> {
    Ok(read(&document(config)?))
}

/// The new `config.toml`, on the disk beside the one that holds.
#[derive(Debug)]
pub struct Ready {
    new: PathBuf,
    path: PathBuf,
}

impl Ready {
    pub fn save(self) -> Result<()> {
        std::fs::rename(&self.new, &self.path)
            .with_context(|| format!("cannot replace {}", self.path.display()))
    }
}

impl Drop for Ready {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.new);
    }
}

/// Changes only what differs; the rest of the file stays as somebody wrote it.
/// Nothing if the agent does not have to read it again.
pub fn prepare(config: &Path, wanted: &Wanted) -> Result<Option<Ready>> {
    let mut document = document(config)?;
    let now = read(&document);
    if wanted.port != now.port {
        document["port"] = value(i64::from(wanted.port));
    }
    if wanted.everywhere != now.everywhere {
        document["networks"] = value(if wanted.everywhere { "everywhere" } else { "home" });
    }
    if wanted.search != now.search {
        document["discovery"] = value(if wanted.search { "home" } else { "off" });
    }
    if read(&document) == now {
        return Ok(None);
    }
    let path = config.join("config.toml");
    let ready = Ready { new: path.with_extension("new"), path };
    let Ready { new, path } = &ready;
    std::fs::write(new, document.to_string()).with_context(|| format!("cannot write {}", new.display()))?;
    // Permissions of a file that somebody made stay.
    if let Ok(old) = std::fs::metadata(path) {
        std::fs::set_permissions(new, old.permissions())?;
    }
    Ok(Some(ready))
}

/// Below 1024 only the administrator may listen.
pub fn check(wanted: &Wanted) -> Result<()> {
    if wanted.port < 1024 {
        bail!("the port must be a number from 1024 to 65535");
    }
    Ok(())
}

/// The port, if the installer for Windows left it closed: its rule is for the usual
/// one, see `packaging/windows/setup.iss`.
pub fn unopened(windows: bool, port: u16) -> Option<u16> {
    (windows && port != remoteanything_protocol::DEFAULT_PORT).then_some(port)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tailscale {
    /// `missing`, `login`, `off` or `running`.
    pub state: &'static str,
    pub address: Option<String>,
}

pub async fn tailscale() -> Tailscale {
    let is = |state| Tailscale { state, address: None };
    let output = quiet("tailscale").args(["status", "--json"]).output();
    let Ok(Ok(output)) = tokio::time::timeout(std::time::Duration::from_secs(5), output).await else {
        return is("missing");
    };
    read_tailscale(&output.stdout).unwrap_or(is("off"))
}

fn read_tailscale(json: &[u8]) -> Option<Tailscale> {
    let status: serde_json::Value = serde_json::from_slice(json).ok()?;
    let state = match status["BackendState"].as_str()? {
        "Running" => "running",
        "NeedsLogin" => "login",
        _ => "off",
    };
    let address = status["Self"]["TailscaleIPs"][0].as_str().filter(|_| state == "running");
    Some(Tailscale { state, address: address.map(String::from) })
}

/// What `ractl doctor` finds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub level: String,
    pub key: String,
    pub text: String,
    pub fix: Vec<String>,
}

pub async fn doctor(root: Option<&Path>) -> Result<Vec<Finding>> {
    let program = crate::system::own()?.with_file_name(if cfg!(windows) { "ractl.exe" } else { "ractl" });
    let mut command = quiet(program);
    if let Some(root) = root {
        command.arg("--root").arg(root);
    }
    let output = command.args(["doctor", "--json"]).output().await.context("cannot start ractl")?;
    serde_json::from_slice(&output.stdout).context("ractl doctor did not finish")
}

fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command.stdin(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // no console window
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(port: u16, everywhere: bool, search: bool) -> Wanted {
        Wanted { port, everywhere, search, tailscale: true, home: vec![], forget: vec![] }
    }

    #[test]
    fn only_another_port_on_windows_is_left_closed() {
        assert_eq!(unopened(true, 9001), Some(9001));
        assert_eq!((unopened(true, 9797), unopened(false, 9001)), (None, None));
    }

    fn write(config: &Path, wanted: &Wanted) -> Result<bool> {
        let ready = prepare(config, wanted)?;
        ready.map(Ready::save).transpose().map(|done| done.is_some())
    }

    #[test]
    fn only_what_changed_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        assert!(!write(dir.path(), &wanted(9797, false, true)).unwrap());
        assert!(!path.exists(), "defaults need no file");
        std::fs::write(&path, "# mine\nname = \"desk\" # here\ndiscovery = \"everywhere\"\n").unwrap();
        assert!(!write(dir.path(), &wanted(9797, false, true)).unwrap(), "everywhere is on too");
        assert!(write(dir.path(), &wanted(9001, true, true)).unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\nname = \"desk\" # here\ndiscovery = \"everywhere\"\n"), "{text}");
        assert!(text.contains("port = 9001") && text.contains("networks = \"everywhere\""));
        assert_eq!(load(dir.path()).unwrap().port, 9001);
        // Until it is put in place nothing holds, and it leaves nothing behind.
        drop(prepare(dir.path(), &wanted(9002, true, true)).unwrap().unwrap());
        assert_eq!(load(dir.path()).unwrap().port, 9001);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        std::fs::write(&path, "port = ").unwrap();
        assert!(write(dir.path(), &wanted(9797, false, true)).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "port = ", "a broken file is left alone");
    }

    #[test]
    fn low_ports_are_refused() {
        assert!(check(&wanted(80, false, true)).is_err() && check(&wanted(1024, false, true)).is_ok());
    }

    #[test]
    fn reads_tailscale() {
        let running = br#"{"BackendState":"Running","Self":{"TailscaleIPs":["100.64.0.7","fd7a::1"]}}"#;
        assert_eq!(read_tailscale(running).unwrap().address.as_deref(), Some("100.64.0.7"));
        assert_eq!(read_tailscale(br#"{"BackendState":"NeedsLogin"}"#).unwrap().state, "login");
        assert_eq!(read_tailscale(br#"{"BackendState":"Stopped"}"#).unwrap().state, "off");
        assert!(read_tailscale(b"").is_none());
    }
}
