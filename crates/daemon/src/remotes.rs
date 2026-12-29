//! Remote files and their approval.
//!
//! A remote runs only if a person approved exactly this content on the
//! computer. Approval is tied to the hash of the file, so any later change,
//! whoever makes it, switches the remote off again.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use remoteanything_protocol::remote::{Remote, RemoteSummary, valid_id};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::Failure;
use crate::files;

const MAX_BYTES: u64 = 256 * 1024;

#[derive(Default, Clone, Serialize, Deserialize)]
struct Approvals {
    /// Remote ID to the approved hash.
    approved: BTreeMap<String, String>,
    /// Remotes last written by an assistant.
    by_assistant: BTreeSet<String>,
}

pub struct Remotes {
    dir: PathBuf,
    path: PathBuf,
    approvals: Mutex<Approvals>,
}

/// A remote as read from disk, together with the state of its approval.
pub struct Loaded {
    pub remote: Remote,
    pub toml: String,
    pub hash: String,
    pub approved: bool,
}

fn hash(text: &str) -> String {
    Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect()
}

impl Remotes {
    pub fn load(dir: PathBuf, state: &Path) -> Result<Remotes> {
        let path = state.join("approvals.json");
        let approvals = match files::read_optional(&path)? {
            Some(b) => {
                serde_json::from_slice(&b).with_context(|| format!("{} is damaged", path.display()))?
            }
            None => Approvals::default(),
        };
        Ok(Remotes { dir, path, approvals: Mutex::new(approvals) })
    }

    pub fn get(&self, id: &str) -> Result<Loaded, Failure> {
        if !valid_id(id) {
            return Err(Failure::not_found(format!("no remote {id:?}")));
        }
        let path = self.dir.join(format!("{id}.toml"));
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
            return Err(Failure::failed(format!("{} is too large", path.display())));
        }
        // Checked and used from memory, so the file cannot change in between.
        let toml =
            std::fs::read_to_string(&path).map_err(|_| Failure::not_found(format!("no remote {id:?}")))?;
        let remote = Remote::from_toml(&toml).map_err(|e| Failure::failed(format!("remote {id:?}: {e}")))?;
        if remote.id != id {
            return Err(Failure::failed(format!("{id}.toml contains a remote called {:?}", remote.id)));
        }
        let hash = hash(&toml);
        let approved = self.approvals.lock().unwrap().approved.get(id) == Some(&hash);
        Ok(Loaded { remote, toml, hash, approved })
    }

    pub fn list(&self) -> Vec<RemoteSummary> {
        let mut found: Vec<RemoteSummary> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".toml")?.to_string()))
            .filter_map(|id| match self.get(&id) {
                Ok(l) => Some(l.remote.summary(l.approved)),
                Err(e) => {
                    tracing::warn!("{e}");
                    None
                }
            })
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// Installs a file on behalf of the person at the computer.
    pub fn import(&self, toml: &str) -> Result<Loaded, Failure> {
        let remote = Remote::from_toml(toml).map_err(Failure::bad_request)?;
        self.store(&remote.id, toml, false)
    }

    /// Stores a remote made by an assistant. It must not touch anything a
    /// person wrote or approved.
    pub fn create(&self, remote: &Remote) -> Result<Loaded, Failure> {
        remote.validate().map_err(Failure::bad_request)?;
        let toml = remote.to_toml().map_err(Failure::bad_request)?;
        if self.dir.join(format!("{}.toml", remote.id)).exists() {
            let a = self.approvals.lock().unwrap();
            if a.approved.contains_key(&remote.id) || !a.by_assistant.contains(&remote.id) {
                return Err(Failure::new(
                    remoteanything_protocol::message::ErrorCode::Forbidden,
                    format!("remote {:?} exists and belongs to the user, choose another id", remote.id),
                ));
            }
        }
        self.store(&remote.id, &toml, true)
    }

    fn store(&self, id: &str, toml: &str, by_assistant: bool) -> Result<Loaded, Failure> {
        if toml.len() as u64 > MAX_BYTES {
            return Err(Failure::bad_request("the remote is too large"));
        }
        self.change(|a| {
            a.approved.remove(id);
            a.by_assistant.remove(id);
            if by_assistant {
                a.by_assistant.insert(id.to_string());
            }
        })?;
        files::write_private(&self.dir.join(format!("{id}.toml")), toml.as_bytes())
            .map_err(Failure::failed)?;
        self.get(id)
    }

    /// Approves the content the person has seen, identified by its hash.
    pub fn approve(&self, id: &str, seen: &str) -> Result<(), Failure> {
        let loaded = self.get(id)?;
        if loaded.hash != seen {
            return Err(Failure::failed("the remote has changed meanwhile, look at it again"));
        }
        self.change(|a| {
            a.approved.insert(id.to_string(), loaded.hash);
        })
    }

    pub fn disable(&self, id: &str) -> Result<(), Failure> {
        self.get(id)?;
        self.change(|a| {
            a.approved.remove(id);
        })
    }

    fn change(&self, edit: impl FnOnce(&mut Approvals)) -> Result<(), Failure> {
        let mut approvals = self.approvals.lock().unwrap();
        let mut new = approvals.clone();
        edit(&mut new);
        let bytes = serde_json::to_vec_pretty(&new).map_err(Failure::failed)?;
        files::write_private(&self.path, &bytes).map_err(Failure::failed)?;
        *approvals = new;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = r#"
        format = 1
        id = "demo"
        name = "Demo"
        [[rows]]
        controls = [{ type = "label", text = "hi" }]
    "#;

    fn store(dir: &Path) -> Remotes {
        Remotes::load(dir.to_path_buf(), dir).unwrap()
    }

    #[test]
    fn any_change_withdraws_the_approval() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let loaded = r.import(TOML).unwrap();
        assert!(!loaded.approved);
        assert!(r.approve("demo", "something else").is_err());
        r.approve("demo", &loaded.hash).unwrap();
        assert!(store(dir.path()).get("demo").unwrap().approved, "survives a restart");
        std::fs::write(dir.path().join("demo.toml"), TOML.replace("hi", "ho")).unwrap();
        assert!(!r.get("demo").unwrap().approved);
        std::fs::write(dir.path().join("demo.toml"), TOML).unwrap();
        r.disable("demo").unwrap();
        assert!(!r.get("demo").unwrap().approved);
    }

    #[test]
    fn assistants_only_replace_their_own_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let mut remote = Remote::from_toml(TOML).unwrap();
        r.import(TOML).unwrap();
        assert!(r.create(&remote).is_err(), "written by a person");
        remote.id = "draft".into();
        r.create(&remote).unwrap();
        remote.name = "Better".into();
        let second = r.create(&remote).unwrap();
        assert!(!second.approved);
        r.approve("draft", &second.hash).unwrap();
        assert!(r.create(&remote).is_err(), "approved by a person");
        assert_eq!(r.list().len(), 2);
    }

    #[test]
    fn ids_cannot_leave_the_directory() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        assert!(r.get("../demo").is_err() && r.get("").is_err());
    }
}
