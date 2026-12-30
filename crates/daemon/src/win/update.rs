//! Updates are not possible on Windows yet: a release has no programs for it.
//! So the agent neither asks for one nor offers it to devices.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use remoteanything_protocol::computer::Update;

use crate::error::Failure;
use crate::files::Dirs;

pub struct Updates;

impl Updates {
    pub fn new(_dirs: &Dirs, _on: bool) -> Result<Updates> {
        Ok(Updates)
    }

    pub fn with_root(self, _root: Option<PathBuf>) -> Updates {
        self
    }

    pub fn is_on(&self) -> bool {
        false
    }

    pub async fn watch(&self) {
        std::future::pending().await
    }

    pub async fn get(&self) -> Result<Update, Failure> {
        Err(Failure::unavailable("the agent does not update itself on Windows"))
    }

    pub async fn install(self: &Arc<Self>) -> Result<Update, Failure> {
        self.get().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn nothing_is_offered() {
        let dir = tempfile::tempdir().unwrap();
        let updates = Arc::new(Updates::new(&Dirs::new(Some(dir.path())).unwrap(), true).unwrap());
        assert!(!updates.is_on());
        assert!(updates.get().await.is_err() && updates.install().await.is_err());
    }
}
