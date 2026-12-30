//! One window at a time. A second start asks the first to show itself and ends,
//! so that a phone that is just asking is not cut off.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::PathBuf;

use anyhow::{Context, Result};
use remoteanything_local::Dirs;

/// Held as long as the process lives; the system gives it back after a crash.
pub struct Only {
    _lock: File,
    wish: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Show,
    Pair,
    /// For the installer: end.
    Quit,
}

impl Wish {
    const ALL: [(Wish, &str); 3] = [(Wish::Show, "show"), (Wish::Pair, "pair"), (Wish::Quit, "quit")];
}

impl Only {
    /// `None` when another one holds `name`; that one then gets the wish.
    pub fn claim(dirs: &Dirs, name: &str, wish: Wish) -> Result<Option<Only>> {
        let path = dirs.runtime.join(format!("{name}.lock"));
        let file = OpenOptions::new().create(true).truncate(false).write(true).open(&path);
        let lock = file.with_context(|| format!("cannot open {}", path.display()))?;
        let path = dirs.runtime.join(format!("{name}.wish"));
        match lock.try_lock() {
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
                Ok(Some(Only { _lock: lock, wish: path }))
            }
            Err(TryLockError::WouldBlock) => {
                let name = Wish::ALL.iter().find(|(w, _)| *w == wish).expect("all are there").1;
                std::fs::write(&path, name)?;
                Ok(None)
            }
            Err(TryLockError::Error(e)) => Err(e).context("cannot lock"),
        }
    }

    /// What another start has asked for since.
    pub fn wish(&self) -> Option<Wish> {
        let text = std::fs::read_to_string(&self.wish).ok()?;
        // Empty while it is being written.
        let (wish, _) = Wish::ALL.iter().find(|(_, name)| *name == text)?;
        std::fs::remove_file(&self.wish).ok()?;
        Some(*wish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_asks_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = Dirs::new(Some(dir.path())).unwrap();
        dirs.create().unwrap();
        let first = Only::claim(&dirs, "window", Wish::Show).unwrap().unwrap();
        assert_eq!(first.wish(), None);
        assert!(Only::claim(&dirs, "window", Wish::Pair).unwrap().is_none());
        assert_eq!((first.wish(), first.wish()), (Some(Wish::Pair), None));
        assert!(Only::claim(&dirs, "tray", Wish::Show).unwrap().is_some(), "another name is free");
        drop(first);
        assert!(Only::claim(&dirs, "window", Wish::Show).unwrap().is_some());
    }
}
