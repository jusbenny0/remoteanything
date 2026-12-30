//! Remote files and their approval.
//!
//! A remote runs only if a person approved exactly this content on the
//! computer. Approval is tied to the hash of the file, so any later change,
//! whoever makes it, switches the remote off again. The hash also covers the
//! user's own programs and scripts that the remote names.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use remoteanything_protocol::message::ErrorCode;
use remoteanything_protocol::remote::{Remote, RemoteSummary, valid_id};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::Failure;
use crate::files;

const MAX_BYTES: u64 = 256 * 1024;
/// Drafts of one device that wait for approval.
const MAX_DRAFTS: usize = 50;

#[derive(Default, Clone, Serialize, Deserialize)]
struct Approvals {
    /// Remote ID to the approved hash.
    approved: BTreeMap<String, String>,
    /// Drafts that nobody at the computer has touched, with the hash of the
    /// text as an assistant or a device wrote it.
    drafts: BTreeMap<String, String>,
    /// Devices that wrote these drafts. Those of assistants are not here.
    #[serde(default)]
    authors: BTreeMap<String, String>,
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
    /// Files outside the definition that the hash covers.
    pub watched: Vec<String>,
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Advisory only. Never run a program to check whether it is available.
fn missing_programs(remote: &Remote) -> BTreeSet<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut names: BTreeSet<_> = remote
        .commands()
        .filter_map(|argv| argv.first())
        .filter(|name| !name.contains('/'))
        .cloned()
        .collect();
    names.retain(|name| {
        !std::env::split_paths(&path).any(|dir| {
            let file = dir.join(name);
            file.is_file() && rustix::fs::access(&file, rustix::fs::Access::EXEC_OK).is_ok()
        })
    });
    names
}

/// Files run by commands that this user, and so any program of the
/// user, could replace. System programs are left out: they change with every
/// update and only the administrator can do that.
fn watched(remote: &Remote) -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let search = std::env::var_os("PATH").unwrap_or_default();
    let mut found = Vec::new();
    for argv in remote.commands() {
        for (i, word) in argv.iter().enumerate() {
            // Commands run in the home directory.
            let path = if i == 0 && !word.contains('/') {
                std::env::split_paths(&search).map(|d| d.join(word)).find(|p| p.is_file())
            } else {
                Some(home.join(word)).filter(|p| p.is_file())
            };
            if let Some(path) = path.filter(|p| i == 0 || is_script(&argv[..i], p)) {
                found.push(path);
            }
        }
    }
    found.retain(|p| std::fs::metadata(p).is_ok_and(|m| m.uid() != 0 || m.mode() & 0o022 != 0));
    found.sort();
    found.dedup();
    found
}

/// Whether an argument is code rather than data such as a film or a note.
/// The interpreter may come later, as in `env bash` or `timeout 5 bash`.
fn is_script(before: &[String], path: &Path) -> bool {
    const INTERPRETERS: [&str; 9] = ["sh", "bash", "zsh", "fish", "python", "node", "perl", "ruby", "make"];
    let interpreted = before.iter().any(|word| {
        let name = word.rsplit('/').next().unwrap_or_default();
        // Without a version, as in `python3.14`.
        INTERPRETERS.contains(&name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'))
    });
    interpreted || std::fs::metadata(path).is_ok_and(|m| m.mode() & 0o111 != 0)
}

/// Stands for the content of a file. Large ones are judged by size and times,
/// because this is computed at every use.
fn stamp(path: &Path) -> String {
    match std::fs::metadata(path) {
        Ok(m) if m.len() > 4 * 1024 * 1024 => {
            format!("{} {} {}.{}", m.len(), m.ino(), m.ctime(), m.ctime_nsec())
        }
        Ok(_) => std::fs::read(path).map(|b| hash(&b)).unwrap_or_default(),
        Err(_) => String::new(),
    }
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
        let mut content = hash(toml.as_bytes());
        let watched = watched(&remote);
        for path in &watched {
            content += &format!("\n{:?} {}", path, stamp(path));
        }
        let hash = hash(content.as_bytes());
        let watched = watched.iter().map(|p| p.display().to_string()).collect();
        let approved = self.approvals.lock().unwrap().approved.get(id) == Some(&hash);
        Ok(Loaded { remote, toml, hash, approved, watched })
    }

    pub fn list(&self) -> Vec<RemoteSummary> {
        let mut found: Vec<RemoteSummary> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".toml")?.to_string()))
            .filter_map(|id| match self.get(&id) {
                Ok(l) => {
                    let mut summary = l.remote.summary(l.approved);
                    if l.approved {
                        summary.missing_programs = missing_programs(&l.remote);
                    }
                    Some(summary)
                }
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
        let mut approvals = self.approvals.lock().unwrap();
        self.store(&mut approvals, &remote.id, toml, None, "")?;
        drop(approvals);
        self.get(&remote.id)
    }

    /// Stores a remote made by a device, or by an assistant if `author` is empty.
    /// It must not touch anything that somebody else wrote, or that a person
    /// changed, approved or switched off.
    pub fn create(&self, remote: &Remote, author: &str) -> Result<Loaded, Failure> {
        remote.validate().map_err(Failure::bad_request)?;
        let toml = remote.to_toml().map_err(Failure::bad_request)?;
        let mut approvals = self.approvals.lock().unwrap();
        match self.untouched(&approvals, &remote.id, author)? {
            Some(true) => {}
            Some(false) => {
                let text =
                    format!("remote {:?} exists and belongs to somebody else, choose another id", remote.id);
                return Err(Failure::new(ErrorCode::Forbidden, text));
            }
            None if self.waiting(&approvals, author) >= MAX_DRAFTS => {
                return Err(Failure::bad_request("too many remotes wait for approval"));
            }
            None => {}
        }
        self.store(&mut approvals, &remote.id, &toml, Some(hash(toml.as_bytes())), author)?;
        drop(approvals);
        self.get(&remote.id)
    }

    /// Drafts of this author. A person may have deleted some of the files.
    fn waiting(&self, approvals: &Approvals, author: &str) -> usize {
        let its = approvals.authors.iter().filter(|(_, a)| *a == author);
        its.filter(|(id, _)| self.dir.join(format!("{id}.toml")).exists()).count()
    }

    /// Whether the file is still the draft of this author. `None` without a file.
    fn untouched(&self, approvals: &Approvals, id: &str, author: &str) -> Result<Option<bool>, Failure> {
        let file = files::read_optional(&self.dir.join(format!("{id}.toml"))).map_err(Failure::failed)?;
        let Some(bytes) = file else { return Ok(None) };
        let its = approvals.authors.get(id).map_or("", String::as_str) == author;
        Ok(Some(its && approvals.drafts.get(id) == Some(&hash(&bytes))))
    }

    /// A draft of this device, complete.
    pub fn draft(&self, id: &str, author: &str) -> Result<Remote, Failure> {
        let loaded = self.get(id)?;
        let approvals = self.approvals.lock().unwrap();
        if self.untouched(&approvals, id, author)? != Some(true) {
            return Err(Failure::not_found(format!("this device has no draft {id:?}")));
        }
        Ok(loaded.remote)
    }

    /// Deletes a draft of this device.
    pub fn remove(&self, id: &str, author: &str) -> Result<(), Failure> {
        // Also checks the ID, before it becomes a path.
        self.draft(id, author)?;
        let mut approvals = self.approvals.lock().unwrap();
        if self.untouched(&approvals, id, author)? != Some(true) {
            return Err(Failure::not_found(format!("this device has no draft {id:?}")));
        }
        std::fs::remove_file(self.dir.join(format!("{id}.toml")))?;
        self.change(&mut approvals, |a| {
            a.drafts.remove(id);
            a.authors.remove(id);
        })
    }

    fn store(
        &self,
        approvals: &mut Approvals,
        id: &str,
        toml: &str,
        draft: Option<String>,
        author: &str,
    ) -> Result<(), Failure> {
        if toml.len() as u64 > MAX_BYTES {
            return Err(Failure::bad_request("the remote is too large"));
        }
        let before = approvals.clone();
        // First, so that no new file is ever there with an old approval.
        self.change(approvals, |a| {
            a.approved.remove(id);
            a.drafts.remove(id);
            a.authors.remove(id);
            a.drafts.extend(draft.map(|hash| (id.to_string(), hash)));
            if !author.is_empty() {
                a.authors.insert(id.to_string(), author.to_string());
            }
        })?;
        files::write_private(&self.dir.join(format!("{id}.toml")), toml.as_bytes()).map_err(|e| {
            // The old file is still there, and so is what was known about it.
            if let Err(e) = self.change(approvals, |a| *a = before) {
                tracing::warn!("cannot restore the approvals: {e}");
            }
            Failure::failed(e)
        })
    }

    /// Approves the content the person has seen, identified by its hash.
    pub fn approve(&self, id: &str, seen: &str) -> Result<(), Failure> {
        let loaded = self.get(id)?;
        if loaded.hash != seen {
            return Err(Failure::failed("the remote has changed meanwhile, look at it again"));
        }
        self.change(&mut self.approvals.lock().unwrap(), |a| {
            a.drafts.remove(id);
            a.authors.remove(id);
            a.approved.insert(id.to_string(), loaded.hash);
        })
    }

    pub fn disable(&self, id: &str) -> Result<(), Failure> {
        self.get(id)?;
        self.change(&mut self.approvals.lock().unwrap(), |a| {
            a.drafts.remove(id);
            a.authors.remove(id);
            a.approved.remove(id);
        })
    }

    fn change(&self, approvals: &mut Approvals, edit: impl FnOnce(&mut Approvals)) -> Result<(), Failure> {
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
    fn only_approved_remotes_report_missing_programs() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let file = TOML.replace("[[rows]]", "permissions = [\"command\"]\n[[rows]]").replace(
            r#"{ type = "label", text = "hi" }"#,
            r#"{ type = "button", id = "test", label = "Test", actions = [
                { do = "command", argv = ["remoteanything-no-such-tool"] },
                { do = "command", argv = ["remoteanything-no-such-tool", "arg"] },
                { do = "command", argv = ["/example/tool"] }
            ] }"#,
        );
        let loaded = r.import(&file).unwrap();
        assert!(r.list()[0].missing_programs.is_empty());
        r.approve("demo", &loaded.hash).unwrap();
        assert_eq!(r.list()[0].missing_programs, ["remoteanything-no-such-tool".to_string()].into());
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
        assert!(r.create(&remote, "").is_err(), "written by a person");
        remote.id = "draft".into();
        r.create(&remote, "").unwrap();
        remote.name = "Better".into();
        let second = r.create(&remote, "").unwrap();
        assert!(!second.approved);
        r.approve("draft", &second.hash).unwrap();
        assert!(r.create(&remote, "").is_err(), "approved by a person");
        assert_eq!(r.list().len(), 2);
    }

    #[test]
    fn devices_keep_to_their_own_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let mut remote = Remote::from_toml(TOML).unwrap();
        r.create(&remote, "a").unwrap();
        assert!(r.create(&remote, "b").is_err() && r.create(&remote, "").is_err());
        assert!(r.draft("demo", "b").is_err() && r.remove("demo", "b").is_err());
        let r = store(dir.path());
        assert_eq!(r.draft("demo", "a").unwrap(), remote);
        r.remove("demo", "a").unwrap();
        assert!(r.get("demo").is_err() && r.remove("../demo", "a").is_err());

        let loaded = r.create(&remote, "a").unwrap();
        r.approve("demo", &loaded.hash).unwrap();
        assert!(r.draft("demo", "a").is_err() && r.remove("demo", "a").is_err());
        assert!(r.create(&remote, "a").is_err());
        for i in 0..MAX_DRAFTS {
            remote.id = format!("d{i}");
            r.create(&remote, "a").unwrap();
        }
        remote.id = "more".into();
        assert!(r.create(&remote, "a").is_err());
        r.create(&remote, "b").unwrap();

        // Deleted by hand, so it waits no longer.
        std::fs::remove_file(dir.path().join("d0.toml")).unwrap();
        remote.id = "instead".into();
        r.create(&remote, "a").unwrap();
    }

    #[test]
    fn a_failed_write_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let mut remote = Remote::from_toml(TOML).unwrap();
        r.create(&remote, "a").unwrap();
        // In the way of the temporary file.
        std::fs::create_dir(dir.path().join("demo.tmp")).unwrap();
        remote.name = "Better".into();
        assert!(r.create(&remote, "a").is_err());
        assert_eq!(store(dir.path()).draft("demo", "a").unwrap().name, "Demo");
        std::fs::remove_dir(dir.path().join("demo.tmp")).unwrap();
        r.create(&remote, "a").unwrap();
    }

    #[test]
    fn ids_cannot_leave_the_directory() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        assert!(r.get("../demo").is_err() && r.get("").is_err());
    }

    #[test]
    fn a_draft_the_person_touched_is_theirs() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let mut remote = Remote::from_toml(TOML).unwrap();
        for id in ["edited", "disabled"] {
            remote.id = id.into();
            r.create(&remote, "").unwrap();
        }
        let path = dir.path().join("edited.toml");
        let text = std::fs::read_to_string(&path).unwrap().replace("hi", "mine");
        std::fs::write(&path, &text).unwrap();
        remote.id = "edited".into();
        assert!(r.create(&remote, "").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        r.disable("disabled").unwrap();
        remote.id = "disabled".into();
        assert!(r.create(&remote, "").is_err());
    }

    #[test]
    fn changing_a_script_withdraws_the_approval() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let (script, note) = (dir.path().join("a.sh"), dir.path().join("note.txt"));
        std::fs::write(&script, "echo 1").unwrap();
        std::fs::write(&note, "1").unwrap();
        let command = |argv: &[&str]| {
            format!(
                "format = 1\nid = \"run\"\nname = \"Run\"\npermissions = [\"command\"]\n[[rows]]\ncontrols = \
                 [{{ type = \"button\", id = \"a\", label = \"A\", actions = [{{ do = \"command\", argv = {argv:?} }}] }}]"
            )
        };
        let loaded = r.import(&command(&["bash", script.to_str().unwrap()])).unwrap();
        assert_eq!(loaded.watched, [script.display().to_string()], "bash itself belongs to the system");
        r.approve("run", &loaded.hash).unwrap();
        assert!(r.get("run").unwrap().approved);
        std::fs::write(&script, "echo 2").unwrap();
        assert!(!r.get("run").unwrap().approved);

        let script = script.to_str().unwrap();
        for before in
            [&["env", "bash"][..], &["timeout", "5", "/bin/sh"], &["python3.14", "-I"], &["make", "-f"]]
        {
            let loaded = r.import(&command(&[before, &[script]].concat())).unwrap();
            assert_eq!(loaded.watched, [script], "{before:?}");
        }

        let loaded = r.import(&command(&["cat", note.to_str().unwrap()])).unwrap();
        assert!(loaded.watched.is_empty(), "data may change");
    }
}
