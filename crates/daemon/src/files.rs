//! Where the daemon keeps its files, and how it writes them.

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct Dirs {
    /// `config.toml` and `remotes/`.
    pub config: PathBuf,
    /// Identity, paired devices, approvals and the log.
    pub state: PathBuf,
    /// Local sockets.
    pub runtime: PathBuf,
}

impl Dirs {
    /// XDG directories, or everything below `root` when given.
    pub fn new(root: Option<&Path>) -> Result<Dirs> {
        if let Some(r) = root {
            return Ok(Dirs { config: r.join("config"), state: r.join("state"), runtime: r.join("run") });
        }
        let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
        let xdg = |var: &str, fallback: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
                .join("remoteanything")
        };
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
        Ok(Dirs {
            config: xdg("XDG_CONFIG_HOME", ".config"),
            state: xdg("XDG_STATE_HOME", ".local/state"),
            runtime: PathBuf::from(runtime).join("remoteanything"),
        })
    }

    /// Creates the directories, readable by the owner only.
    pub fn create(&self) -> Result<()> {
        for dir in [&self.config, &self.remotes(), &self.state, &self.runtime] {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        for dir in [&self.state, &self.runtime] {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }

    pub fn remotes(&self) -> PathBuf {
        self.config.join("remotes")
    }

    pub fn host_socket(&self) -> PathBuf {
        self.runtime.join("host.sock")
    }

    pub fn agent_socket(&self) -> PathBuf {
        self.runtime.join("agent.sock")
    }
}

/// Replaces a file in one step, readable by the owner only.
pub fn write_private(path: &Path, content: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .with_context(|| format!("cannot write {}", tmp.display()))?;
    file.write_all(content)?;
    file.sync_all()?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))
}

/// Reads a file, `None` when it does not exist.
pub fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

pub fn unix_time() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system provides random numbers");
    bytes
}
