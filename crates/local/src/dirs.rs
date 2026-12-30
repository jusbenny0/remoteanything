//! Where the agent keeps its files and where it can be reached.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::sys;

#[derive(Debug, Clone)]
pub struct Dirs {
    /// `config.toml` and `remotes/`.
    pub config: PathBuf,
    /// Identity, paired devices, approvals and the log.
    pub state: PathBuf,
    /// Local sockets, and what is worth nothing after the end.
    pub runtime: PathBuf,
    /// Differs from what others use, so its pipes need other names too.
    #[cfg(windows)]
    root: Option<PathBuf>,
}

impl Dirs {
    /// The usual places of the system, or everything below `root` when given.
    #[cfg(unix)]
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

    /// `%LOCALAPPDATA%\RemoteAnything`, or everything below `root` when given.
    #[cfg(windows)]
    pub fn new(root: Option<&Path>) -> Result<Dirs> {
        let root = root.map(std::path::absolute).transpose()?;
        let base = match &root {
            Some(r) => r.clone(),
            None => PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?)
                .join("RemoteAnything"),
        };
        Ok(Dirs { config: base.join("config"), state: base.join("state"), runtime: base.join("run"), root })
    }

    /// Creates the directories, for this user only.
    pub fn create(&self) -> Result<()> {
        for dir in [&self.config, &self.remotes(), &self.state, &self.runtime] {
            sys::create_private(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        for dir in [&self.state, &self.runtime] {
            sys::make_private(dir)?;
        }
        Ok(())
    }

    pub fn remotes(&self) -> PathBuf {
        self.config.join("remotes")
    }

    /// For the person at the computer.
    pub fn host_socket(&self) -> PathBuf {
        self.socket("host")
    }

    /// For assistants.
    pub fn agent_socket(&self) -> PathBuf {
        self.socket("agent")
    }

    #[cfg(unix)]
    fn socket(&self, role: &str) -> PathBuf {
        self.runtime.join(format!("{role}.sock"))
    }

    #[cfg(windows)]
    fn socket(&self, role: &str) -> PathBuf {
        sys::pipe(self.root.as_deref(), role)
    }
}
