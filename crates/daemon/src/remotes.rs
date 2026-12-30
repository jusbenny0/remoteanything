//! Remote files and their approval.
//!
//! A remote runs only if a person approved exactly this content on the
//! computer. Approval is tied to the hash of the file, so any later change,
//! whoever makes it, switches the remote off again. The hash also covers the
//! user's own programs and scripts that the remote names. Of a remote that
//! comes with the program it covers what the remote does and not how it looks,
//! so an update ends the approval only when it changes that.
//!
//! A remote that a device saved needs no approval as long as it does only what
//! this device may do by itself at that moment, and nothing that starts a
//! program, opens an address or changes the power. See `obstacles`.
//!
//! The remotes in `ready.rs` come with the program. One approval covers them
//! all, but only as they are there: a file with the same ID takes its place and
//! needs its own approval. Devices can turn them on and off, except those that
//! a person approved or disabled at the computer.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use remoteanything_protocol::message::{ErrorCode, Permission};
use remoteanything_protocol::remote::{CatalogueEntry, Remote, RemoteSummary, valid_id};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::devices::Devices;
use crate::error::Failure;
use crate::files;
use crate::ready::{self, Ready};
use crate::sys::programs::{command_name, home, is_executable, is_path, is_replaceable, program, stamp_of};

const MAX_BYTES: u64 = 256 * 1024;
/// Remotes that one device, or all assistants together, can have saved.
const MAX_SAVED: usize = 100;
/// All that a remote may use without anybody looking at it on the computer.
const HARMLESS: [Permission; 4] =
    [Permission::Input, Permission::Media, Permission::Audio, Permission::Windows];

#[derive(Default, Clone, Serialize, Deserialize)]
struct Approvals {
    /// Remote ID to the approved hash.
    approved: BTreeMap<String, String>,
    /// Remotes that nobody at the computer has changed or disabled, with the
    /// hash of the text as an assistant or a device wrote it. Those of
    /// assistants end with the approval.
    drafts: BTreeMap<String, String>,
    /// Devices that wrote these. Those of assistants are not here.
    #[serde(default)]
    authors: BTreeMap<String, String>,
}

pub struct Remotes {
    dir: PathBuf,
    path: PathBuf,
    approvals: Mutex<Approvals>,
    devices: Arc<Devices>,
    pub(crate) ready: Ready,
}

/// A remote as read from disk or from the program, together with the state of its approval.
pub struct Loaded {
    pub remote: Remote,
    pub toml: String,
    pub hash: String,
    /// What earlier programs called the same behaviour of a ready-made remote.
    /// Accepted where it was kept, which stays as it is: an earlier program that
    /// is installed again still understands it.
    earlier: Vec<String>,
    pub approved: bool,
    /// Approved only because the device that saved it may do all this itself.
    /// Assistants and links need more than that.
    pub unreviewed: bool,
    /// The device that saved it, unless somebody else changed or disabled it.
    pub author: Option<String>,
    /// It would be approved if its application was installed.
    pub paused: bool,
    /// Files outside the definition that the hash covers.
    pub watched: Vec<String>,
    /// Exactly as it comes with the program.
    pub ready: bool,
}

impl Loaded {
    /// Whether a person who approved `hash` approved this.
    pub fn is(&self, hash: &str) -> bool {
        self.hash == hash || self.earlier.iter().any(|e| e == hash)
    }
}

/// What a remote needs. To bring a window to the front for its keys is not
/// declared in the file; whoever approves it there reads that.
fn needs(remote: &Remote) -> BTreeSet<Permission> {
    let windows = remote.focus.then_some(Permission::Windows);
    remote.permissions.iter().copied().chain(windows).collect()
}

/// Why a remote saved by a device with these permissions waits for approval.
fn obstacles(remote: &Remote, own: &[Permission]) -> BTreeSet<Permission> {
    needs(remote).into_iter().filter(|p| !HARMLESS.contains(p) || !own.contains(p)).collect()
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether the agent could start this program. It never tries.
pub fn on_path(name: &str) -> bool {
    program(name, &std::env::var_os("PATH").unwrap_or_default()).is_some()
}

/// Advisory only.
pub fn missing_programs(remote: &Remote) -> BTreeSet<String> {
    let names = remote.commands().filter_map(|argv| argv.first());
    names.filter(|name| !is_path(name) && !on_path(name)).cloned().collect()
}

/// Files run by commands that this user, and so any program of the
/// user, could replace. System programs are left out: they change with every
/// update and only the administrator can do that.
fn watched(remote: &Remote, search: &OsStr) -> Vec<PathBuf> {
    let home = home();
    let mut found = Vec::new();
    for argv in remote.commands() {
        for (i, word) in argv.iter().enumerate() {
            let path = if i == 0 && !is_path(word) {
                program(word, search)
            } else {
                Some(home.join(word)).filter(|p| p.is_file())
            };
            if let Some(path) = path.filter(|p| i == 0 || is_script(&argv[..i], p)) {
                found.push(path);
            }
        }
    }
    found.retain(|p| is_replaceable(p));
    found.sort();
    found.dedup();
    found
}

/// Whether an argument is code rather than data such as a film or a note.
/// The interpreter may come later, as in `env bash` or `timeout 5 bash`.
fn is_script(before: &[String], path: &Path) -> bool {
    const INTERPRETERS: [&str; 9] = ["sh", "bash", "zsh", "fish", "python", "node", "perl", "ruby", "make"];
    let interpreted = before.iter().any(|word| {
        let name = command_name(word);
        // Without a version, as in `python3.14`.
        INTERPRETERS.contains(&name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'))
    });
    interpreted || is_executable(path)
}

/// Stands for the content of a file. Large ones are judged by size and times,
/// because this is computed at every use.
fn stamp(path: &Path) -> String {
    let is_large = std::fs::metadata(path).is_ok_and(|m| m.len() > 4 * 1024 * 1024);
    let quick = is_large.then(|| stamp_of(path)).flatten();
    quick.unwrap_or_else(|| std::fs::read(path).map(|b| hash(&b)).unwrap_or_default())
}

impl Remotes {
    pub fn load(dir: PathBuf, state: &Path, devices: Arc<Devices>) -> Result<Remotes> {
        let path = state.join("approvals.json");
        let approvals = match files::read_optional(&path)? {
            Some(b) => {
                serde_json::from_slice(&b).with_context(|| format!("{} is damaged", path.display()))?
            }
            None => Approvals::default(),
        };
        Ok(Remotes { dir, path, approvals: Mutex::new(approvals), devices, ready: Ready::load(state)? })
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
        let (toml, remote) = match (std::fs::read_to_string(&path), ready::find(id)) {
            (Ok(toml), _) => {
                let remote = Remote::from_toml(&toml);
                (toml, remote.map_err(|e| Failure::failed(format!("remote {id:?}: {e}")))?)
            }
            (Err(e), Some(ready)) if e.kind() == std::io::ErrorKind::NotFound => {
                (ready.toml.to_string(), ready.remote.clone())
            }
            _ => return Err(Failure::not_found(format!("no remote {id:?}"))),
        };
        if remote.id != id {
            return Err(Failure::failed(format!("{id}.toml contains a remote called {:?}", remote.id)));
        }
        let own = hash(toml.as_bytes());
        let watched = watched(&remote, &std::env::var_os("PATH").unwrap_or_default());
        let stamps: String = watched.iter().map(|path| format!("\n{:?} {}", path, stamp(path))).collect();
        let with_stamps = |content: &str| hash(format!("{content}{stamps}").as_bytes());
        let watched: Vec<String> = watched.iter().map(|p| p.display().to_string()).collect();
        let supplied = ready::find(id).filter(|r| r.toml == toml);
        let ready = supplied.is_some();
        // A file in its place is approved as it is written, labels and all.
        let hash = with_stamps(supplied.map_or(&own, |r| &r.behaviour));
        let earlier: Vec<String> =
            supplied.iter().flat_map(|r| &r.earlier).map(|text| with_stamps(text)).collect();
        let is = |known: &String| *known == hash || earlier.contains(known);
        let (by_hash, author) = {
            let approvals = self.approvals.lock().unwrap();
            // The content that was read here, not what the file may be by now.
            let untouched = approvals.drafts.get(id) == Some(&own);
            let author = approvals.authors.get(id).filter(|_| untouched).cloned();
            (approvals.approved.get(id).is_some_and(is), author)
        };
        let off = ready && self.ready.is_off(id);
        // What a program of the user does, only the user can approve.
        let allowed = ready && !off && watched.is_empty() && self.ready.allowed() == Some(true);
        let approved = !off && by_hash || allowed && self.ready.is_on(id);
        // Asked anew each time, so it ends with the permissions of the device.
        let device = author.as_ref().filter(|_| !approved && !off).and_then(|a| self.devices.get(a));
        let unreviewed = device.is_some_and(|d| {
            d.permissions.contains(&Permission::Edit) && obstacles(&remote, &d.permissions).is_empty()
        });
        let paused = allowed && !approved;
        let approved = approved || unreviewed;
        Ok(Loaded { remote, toml, hash, earlier, approved, unreviewed, author, paused, watched, ready })
    }

    /// Why a remote of this device waits for approval, empty if it does not.
    pub fn waits_for(&self, loaded: &Loaded) -> BTreeSet<Permission> {
        let device = loaded.author.as_ref().filter(|_| !loaded.approved).and_then(|a| self.devices.get(a));
        device.map_or_else(BTreeSet::new, |d| obstacles(&loaded.remote, &d.permissions))
    }

    /// Names of the paired devices that saved remotes, by the ID of the remote.
    pub fn authors(&self) -> BTreeMap<String, String> {
        let ids: Vec<String> = self.approvals.lock().unwrap().authors.keys().cloned().collect();
        ids.into_iter()
            .filter_map(|id| {
                let name = self.devices.get(&self.get(&id).ok()?.author?)?.name;
                Some((id, name))
            })
            .collect()
    }

    /// As this device sees them; empty for the computer itself.
    pub fn list(&self, device: &str) -> Vec<RemoteSummary> {
        let files = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut ids: BTreeSet<String> =
            files.filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".toml")?.to_string())).collect();
        ids.extend(ready::ids().map(str::to_string));
        // Approved once, but the program has another version now.
        let old =
            |id: &str| self.approvals.lock().unwrap().approved.contains_key(id) && !self.ready.is_off(id);
        ids.into_iter()
            .filter_map(|id| match self.get(&id) {
                Ok(l) if l.ready && !l.approved && !old(&id) => None,
                Ok(l) => {
                    let mut summary = l.remote.summary(l.approved);
                    summary.unreviewed = l.unreviewed;
                    summary.own = l.author.is_some_and(|author| author == device);
                    // The browser in front would bring up all pages at once.
                    if l.ready && ready::is_page(&id) {
                        summary.apps.retain(|app| !ready::is_browser(app));
                    }
                    summary.extra = l.ready && ready::is_extra(&id) && !self.ready.is_chosen(&id);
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
            .collect()
    }

    /// Whether the person lets devices use the remotes that come with the
    /// program. `None` until they were asked.
    pub fn ready_allowed(&self) -> Option<bool> {
        self.ready.allowed()
    }

    pub fn allow_ready(&self, allowed: bool) -> Result<(), Failure> {
        self.ready.allow(allowed)
    }

    pub fn need_ready(&self) -> Result<(), Failure> {
        match self.ready.allowed() {
            Some(true) => Ok(()),
            _ => Err(Failure::unavailable("ready-made remotes are off, see `ractl catalogue`")),
        }
    }

    /// The remotes that come with the program and can be used as they are.
    /// Those of which the person has another version are left out.
    pub fn catalogue(&self) -> Vec<CatalogueEntry> {
        let usable = ready::ids().filter(|id| !ready::is_template(id));
        let loaded = usable.filter_map(|id| self.get(id).ok()).filter(|l| l.ready);
        loaded
            .map(|l| {
                let on = l.approved || l.watched.is_empty() && self.ready.is_on(&l.remote.id);
                let missing_programs = self.ready.missing(&l.remote);
                let summary = l.remote.summary(on);
                CatalogueEntry {
                    id: summary.id,
                    name: summary.name,
                    description: summary.description,
                    translations: summary.translations,
                    on,
                    missing_programs,
                    decided: self.is_decided(&l.remote.id),
                }
            })
            .collect()
    }

    /// Whether a person at the computer approved or disabled it, so that no
    /// device can change that.
    fn is_decided(&self, id: &str) -> bool {
        self.ready.is_locked(id) || self.approvals.lock().unwrap().approved.contains_key(id)
    }

    /// Files used instead of a remote that comes with the program, so newer
    /// versions of it do not show. Templates are meant to be used that way.
    pub fn replaced(&self) -> Vec<String> {
        let usable = ready::ids().filter(|id| !ready::is_template(id));
        let paths = usable.map(|id| (id, self.dir.join(format!("{id}.toml"))));
        paths
            .filter(|(id, path)| path.exists() && !self.get(id).is_ok_and(|l| l.ready))
            .map(|(_, path)| path.display().to_string())
            .collect()
    }

    /// Turns a remote that comes with the program on or off for a device.
    pub fn turn(&self, id: &str, on: bool) -> Result<(), Failure> {
        self.need_ready()?;
        if ready::find(id).is_none() {
            return Err(Failure::not_found(format!("no ready-made remote {id:?}")));
        }
        if ready::is_template(id) {
            let text = format!("remote {id:?} has to be filled in on the computer, see `ractl show {id}`");
            return Err(Failure::unavailable(text));
        }
        let loaded = self.get(id)?;
        if !loaded.ready {
            let text = format!("the computer has its own version of the remote {id:?}");
            return Err(Failure::new(ErrorCode::Forbidden, text));
        }
        // Kept until the end, so that nobody decides at the computer in between.
        let approvals = self.approvals.lock().unwrap();
        let approved = approvals.approved.get(id);
        if on && self.ready.is_locked(id) {
            let text = format!(
                "remote {id:?} was turned off on the computer; allow it there with `ractl approve {id}`"
            );
            return Err(Failure::new(ErrorCode::NotApproved, text));
        }
        if !on && approved.is_some() {
            let text = format!(
                "remote {id:?} was approved on the computer; turn it off there with `ractl disable {id}`"
            );
            return Err(Failure::new(ErrorCode::Forbidden, text));
        }
        if on && !loaded.watched.is_empty() && !approved.is_some_and(|hash| loaded.is(hash)) {
            let text = format!(
                "remote {id:?} runs {}, which any program of the user can change; allow it on the \
                 computer with `ractl approve {id}`",
                loaded.watched.join(", ")
            );
            return Err(Failure::new(ErrorCode::NotApproved, text));
        }
        self.ready.turn(id, on)
    }

    /// Installs a file on behalf of the person at the computer.
    pub fn import(&self, toml: &str) -> Result<Loaded, Failure> {
        let remote = Remote::from_toml(toml).map_err(Failure::bad_request)?;
        if self.get(&remote.id).is_ok_and(|l| l.ready && l.toml == toml) {
            // A copy would stay behind when the program gets a newer version.
            return self.get(&remote.id);
        }
        let mut approvals = self.approvals.lock().unwrap();
        self.store(&mut approvals, &remote.id, toml, None, "")?;
        drop(approvals);
        self.get(&remote.id)
    }

    /// Stores a remote made by a device, or by an assistant if `author` is empty.
    /// It must not touch anything that somebody else wrote, or that a person
    /// changed or switched off. A device can replace what it saved also after the
    /// approval, which belongs to the old content and ends.
    pub fn create(&self, remote: &Remote, author: &str) -> Result<Loaded, Failure> {
        remote.validate().map_err(Failure::bad_request)?;
        let toml = remote.to_toml().map_err(Failure::bad_request)?;
        let mut approvals = self.approvals.lock().unwrap();
        match self.untouched(&approvals, &remote.id, author)? {
            Some(true) => {
                // The approval of the same content stays.
                if approvals.drafts.get(&remote.id) == Some(&hash(toml.as_bytes())) {
                    drop(approvals);
                    return self.get(&remote.id);
                }
            }
            Some(false) => {
                let text =
                    format!("remote {:?} exists and belongs to somebody else, choose another id", remote.id);
                return Err(Failure::new(ErrorCode::Forbidden, text));
            }
            None if ready::find(&remote.id).is_some() => {
                let text = format!("remote {:?} comes with the program, choose another id", remote.id);
                return Err(Failure::new(ErrorCode::Forbidden, text));
            }
            None if self.saved(&approvals, author) >= MAX_SAVED => {
                return Err(Failure::bad_request("there are too many remotes, remove some"));
            }
            None => {}
        }
        self.store(&mut approvals, &remote.id, &toml, Some(hash(toml.as_bytes())), author)?;
        drop(approvals);
        self.get(&remote.id)
    }

    /// Remotes of this author. A person may have deleted some of the files.
    fn saved(&self, approvals: &Approvals, author: &str) -> usize {
        let its = approvals.authors.iter().filter(|(_, a)| *a == author);
        its.filter(|(id, _)| self.dir.join(format!("{id}.toml")).exists()).count()
    }

    /// Whether the file is still as this author saved it. `None` without a file.
    fn untouched(&self, approvals: &Approvals, id: &str, author: &str) -> Result<Option<bool>, Failure> {
        let file = files::read_optional(&self.dir.join(format!("{id}.toml"))).map_err(Failure::failed)?;
        let Some(bytes) = file else { return Ok(None) };
        let its = approvals.authors.get(id).map_or("", String::as_str) == author;
        Ok(Some(its && approvals.drafts.get(id) == Some(&hash(&bytes))))
    }

    /// A remote that this device saved, complete.
    pub fn draft(&self, id: &str, author: &str) -> Result<Remote, Failure> {
        let loaded = self.get(id)?;
        let approvals = self.approvals.lock().unwrap();
        if self.untouched(&approvals, id, author)? != Some(true) {
            return Err(Failure::not_found(format!("this device has no remote {id:?} of its own")));
        }
        Ok(loaded.remote)
    }

    /// Deletes a remote that this device saved.
    pub fn remove(&self, id: &str, author: &str) -> Result<(), Failure> {
        // Also checks the ID, before it becomes a path.
        self.draft(id, author)?;
        let mut approvals = self.approvals.lock().unwrap();
        if self.untouched(&approvals, id, author)? != Some(true) {
            return Err(Failure::not_found(format!("this device has no remote {id:?} of its own")));
        }
        std::fs::remove_file(self.dir.join(format!("{id}.toml")))?;
        self.change(&mut approvals, |a| {
            a.drafts.remove(id);
            a.authors.remove(id);
            a.approved.remove(id);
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
        let mut approvals = self.approvals.lock().unwrap();
        self.change(&mut approvals, |a| {
            if loaded.author.is_none() {
                a.drafts.remove(id);
                a.authors.remove(id);
            }
            a.approved.insert(id.to_string(), loaded.hash);
        })?;
        match self.ready.is_off(id) {
            true if loaded.ready => self.ready.turn(id, true),
            true => self.ready.unlock(id),
            false => Ok(()),
        }
    }

    pub fn disable(&self, id: &str) -> Result<(), Failure> {
        // Also behind a file of the same name, which may be deleted later, and
        // however damaged that file is.
        let ready = ready::find(id).is_some();
        if !ready {
            self.get(id)?;
        }
        let mut approvals = self.approvals.lock().unwrap();
        if ready {
            self.ready.lock(id)?;
        }
        self.change(&mut approvals, |a| {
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
    use remoteanything_protocol::local::Device;

    use super::*;

    const TOML: &str = r#"
        format = 1
        id = "demo"
        name = "Demo"
        [[rows]]
        controls = [{ type = "label", text = "hi" }]
    "#;

    fn store(dir: &Path) -> Remotes {
        Remotes::load(dir.to_path_buf(), dir, Devices::load(dir).unwrap().into()).unwrap()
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
        assert!(r.list("")[0].missing_programs.is_empty());
        r.approve("demo", &loaded.hash).unwrap();
        assert_eq!(r.list("")[0].missing_programs, ["remoteanything-no-such-tool".to_string()].into());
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
        assert_eq!(r.list("").len(), 2);
    }

    /// The hash of a file with this text.
    fn of_text(text: &str) -> String {
        hash(hash(text.as_bytes()).as_bytes())
    }

    #[test]
    fn approvals_of_ready_made_remotes_from_earlier_programs_stay() {
        // The text hashes of `kodi` in 0.1.0 and in the first builds of 0.2.0.
        let earlier = &ready::find("kodi").unwrap().earlier;
        assert_eq!(earlier.len(), 2);
        for text in earlier {
            let dir = tempfile::tempdir().unwrap();
            let kept = format!(r#"{{"approved": {{"kodi": "{}"}}, "drafts": {{}}}}"#, hash(text.as_bytes()));
            std::fs::write(dir.path().join("approvals.json"), &kept).unwrap();
            let r = store(dir.path());
            assert!(r.get("kodi").unwrap().approved);
            assert_eq!(std::fs::read_to_string(dir.path().join("approvals.json")).unwrap(), kept);
            r.disable("kodi").unwrap();
            assert!(!store(dir.path()).get("kodi").unwrap().approved);
        }
        // Approved as something else.
        let dir = tempfile::tempdir().unwrap();
        let other = of_text(ready::find("mpv").unwrap().toml);
        let kept = format!(r#"{{"approved": {{"kodi": "{other}"}}, "drafts": {{}}}}"#);
        std::fs::write(dir.path().join("approvals.json"), kept).unwrap();
        assert!(!store(dir.path()).get("kodi").unwrap().approved);
    }

    #[test]
    fn a_file_in_the_place_of_a_ready_made_remote_is_approved_as_written() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let kodi = r.get("kodi").unwrap();
        r.approve("kodi", &kodi.hash).unwrap();
        // It does the same and only looks different.
        let text = kodi.toml.replacen("name = \"", "name = \"My ", 1);
        assert_ne!(text, kodi.toml);
        let mine = r.import(&text).unwrap();
        assert!(!mine.approved && !mine.is(&kodi.hash));
        r.approve("kodi", &mine.hash).unwrap();
        std::fs::write(dir.path().join("kodi.toml"), text.replacen("My ", "Our ", 1)).unwrap();
        assert!(!r.get("kodi").unwrap().approved);
        // Approvals of files are kept as they always were.
        assert_eq!(mine.hash, of_text(&text));
    }

    fn device(r: &Remotes, id: &str, permissions: &[Permission]) {
        let (id, permissions) = (id.to_string(), permissions.to_vec());
        r.devices
            .add(Device { name: id.clone(), key: String::new(), id, permissions, paired_at: 0 })
            .unwrap();
    }

    fn remote(head: &str, control: &str) -> Remote {
        let toml =
            format!("format = 1\nid = \"demo\"\nname = \"Demo\"\n{head}\n[[rows]]\ncontrols = [{control}]");
        Remote::from_toml(&toml).unwrap()
    }

    fn button(action: &str) -> String {
        format!("{{ type = \"button\", id = \"b\", label = \"B\", actions = [{action}] }}")
    }

    const KEY: &str = r#"{ do = "keys", keys = "a" }"#;

    #[test]
    fn what_a_device_may_do_itself_needs_no_approval() {
        use Permission::*;
        let works = |remote: &Remote, own: &[Permission]| {
            let dir = tempfile::tempdir().unwrap();
            let r = store(dir.path());
            device(&r, "a", own);
            let loaded = r.create(remote, "a").unwrap();
            assert_eq!(loaded.approved, loaded.unreviewed);
            assert_eq!(loaded.approved, r.waits_for(&loaded).is_empty());
            loaded.approved
        };
        let with = |permission: &str, action: &str| {
            remote(&format!("permissions = [\"{permission}\"]"), &button(action))
        };
        let all = Permission::ALL;
        for (permission, action) in [
            ("input", KEY),
            ("input", r#"{ do = "text", text = "ls\n" }"#),
            ("media", r#"{ do = "media", command = "play_pause" }"#),
            ("audio", r#"{ do = "volume", set = { delta = 0.1 } }"#),
            ("windows", r#"{ do = "focus", app = "kodi" }"#),
        ] {
            let made = with(permission, action);
            let own = made.permissions.first().copied().unwrap();
            assert!(works(&made, &[own, Edit]), "{action}");
            let others: Vec<_> = all.into_iter().filter(|p| *p != own).collect();
            assert!(!works(&made, &others), "{action} without {permission}");
        }
        for (permission, action) in [
            ("command", r#"{ do = "command", argv = ["true"] }"#),
            ("command", r#"{ do = "script", interpreter = "sh", source = "true" }"#),
            ("launch", r#"{ do = "launch", app = "kodi" }"#),
            ("power", r#"{ do = "power", action = "lock" }"#),
        ] {
            assert!(!works(&with(permission, action), &all), "{action}");
        }
        let http = remote(
            "permissions = [\"http\"]\nhttp_hosts = [\"a.example\"]",
            &button(r#"{ do = "http", method = "GET", url = "http://a.example/" }"#),
        );
        assert!(!works(&http, &all));
        // Runs without anybody pressing it.
        let source = r#"{ type = "value", id = "v", state = { from = "command", argv = ["id"] } }"#;
        assert!(!works(&remote("permissions = [\"command\"]", source), &all));
        // Hidden behind `more`, behind another control, or only declared.
        let mut hidden = remote("permissions = [\"input\"]", &button(KEY));
        hidden.permissions.insert(Command);
        assert!(!works(&hidden, &all));
        hidden.rows.push(with("command", r#"{ do = "command", argv = ["true"] }"#).rows.remove(0));
        hidden.rows[1].more = true;
        let toggle = r#"{ type = "toggle", id = "t", label = "T", on = [{ do = "wait", ms = 1 }], off = [{ do = "command", argv = ["true"] }] }"#;
        hidden.rows[1].controls = remote("permissions = [\"command\"]", toggle).rows.remove(0).controls;
        assert!(!works(&hidden, &all));
        hidden.permissions.remove(&Command);
        assert!(hidden.validate().is_err(), "it has to be declared");
        // Keys for a certain window move windows too.
        let mut aimed = remote("permissions = [\"input\"]\napps = [\"kodi\"]", &button(KEY));
        assert!(works(&aimed, &[Input, Edit]));
        aimed.focus = true;
        assert!(!works(&aimed, &[Input, Edit]) && works(&aimed, &[Input, Windows, Edit]));
    }

    #[test]
    fn the_trust_ends_with_the_permission_and_with_any_change() {
        use Permission::*;
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        device(&r, "a", &[Input, Edit]);
        let mut made = remote("permissions = [\"input\"]", &button(KEY));
        r.create(&made, "a").unwrap();
        let works = || r.get("demo").unwrap().approved;
        for lost in [Input, Edit] {
            r.devices.permit("a", &[lost], false).unwrap();
            assert!(!works(), "{lost:?}");
            r.devices.permit("a", &[lost], true).unwrap();
            assert!(works());
        }
        r.devices.remove("a").unwrap();
        assert!(!works());
        device(&r, "a", &[Input, Edit, Command]);
        assert!(works());
        // The hash belongs to what was saved, so a file changed later waits.
        let path = dir.path().join("demo.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("\"a\"", "\"b\"")).unwrap();
        assert!(!works() && r.create(&made, "a").is_err());
        std::fs::write(&path, &text).unwrap();
        assert!(works());
        // A command waits, also under another name, and what was there ends.
        made.permissions.insert(Command);
        let waits = r.create(&made, "a").unwrap();
        assert!(!waits.approved && r.waits_for(&waits) == BTreeSet::from([Command]));
        assert_eq!(r.authors(), BTreeMap::from([("demo".to_string(), "a".to_string())]));
        // The same content that an assistant writes waits too.
        made.permissions.remove(&Command);
        made.id = "other".into();
        assert!(!r.create(&made, "").unwrap().approved);
    }

    #[test]
    fn an_approval_does_not_come_back_with_the_old_content() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        device(&r, "a", &[Permission::Input, Permission::Edit]);
        let command = button(r#"{ do = "command", argv = ["true"] }"#);
        let first = remote("permissions = [\"command\"]", &command);
        let loaded = r.create(&first, "a").unwrap();
        r.approve("demo", &loaded.hash).unwrap();
        r.create(&remote("permissions = [\"input\"]", &button(KEY)), "a").unwrap();
        assert!(!r.create(&first, "a").unwrap().approved);
    }

    #[test]
    fn a_device_keeps_its_remote_after_the_approval_but_not_the_approval() {
        use Permission::*;
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        device(&r, "a", &[Input, Edit]);
        let mut made =
            remote("permissions = [\"command\"]", &button(r#"{ do = "command", argv = ["true"] }"#));
        let approve = || r.approve("demo", &r.get("demo").unwrap().hash).unwrap();
        r.create(&made, "a").unwrap();
        approve();
        let loaded = r.create(&made, "a").unwrap();
        assert!(loaded.approved && !loaded.unreviewed, "the same content");
        assert!(r.create(&made, "b").is_err() && r.remove("demo", "b").is_err());
        assert!(r.list("a")[0].own && !r.list("b")[0].own && !r.list("")[0].own);
        made.name = "Renamed".into();
        assert!(!r.create(&made, "a").unwrap().approved);
        approve();
        r.remove("demo", "a").unwrap();
        assert!(!r.create(&made, "a").unwrap().approved, "the approval was removed too");
        // What is switched off at the computer stays off.
        let keys = remote("permissions = [\"input\"]", &button(KEY));
        assert!(r.create(&keys, "a").unwrap().unreviewed);
        r.disable("demo").unwrap();
        assert!(!r.get("demo").unwrap().approved && !store(dir.path()).get("demo").unwrap().approved);
        assert!(r.create(&keys, "a").is_err() && r.remove("demo", "a").is_err());
        // An approval makes it one that everything may use.
        approve();
        assert!(!r.get("demo").unwrap().unreviewed);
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
        r.disable("demo").unwrap();
        assert!(r.draft("demo", "a").is_err() && r.remove("demo", "a").is_err());
        assert!(r.create(&remote, "a").is_err(), "switched off by a person");
        let text = loaded.toml.replace("hi", "ho");
        r.import(&text).unwrap();
        assert!(r.create(&remote, "a").is_err(), "written by a person");
        for i in 0..MAX_SAVED {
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
    fn the_person_decides_about_ready_made_remotes_too() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        let get = |r: &Remotes| r.get("projector").unwrap();
        let listed = |r: &Remotes| r.list("").into_iter().find(|s| s.id == "projector").map(|s| s.approved);
        // One by one also without allowing all, as any other file.
        assert!(!get(&r).approved && listed(&r).is_none());
        r.approve("projector", &get(&r).hash).unwrap();
        assert_eq!(listed(&store(dir.path())), Some(true));
        r.disable("projector").unwrap();
        assert!(!get(&r).approved && listed(&r).is_none());

        r.allow_ready(true).unwrap();
        assert!(!get(&r).approved, "it was turned off");
        let decided = |r: &Remotes| r.catalogue().into_iter().find(|e| e.id == "projector").unwrap().decided;
        let r = store(dir.path());
        assert!(decided(&r) && r.turn("projector", true).unwrap_err().code == ErrorCode::NotApproved);
        r.turn("projector", false).unwrap();
        assert!(r.turn("projector", true).is_err() && !get(&r).approved);
        r.approve("projector", &get(&r).hash).unwrap();
        assert!(decided(&r) && r.turn("projector", false).unwrap_err().code == ErrorCode::Forbidden);
        r.turn("projector", true).unwrap();
        assert!(get(&store(dir.path())).approved);
        // What only devices touched is theirs.
        r.turn("digits", true).unwrap();
        r.turn("digits", false).unwrap();
        r.turn("digits", true).unwrap();
        assert!(r.catalogue().iter().any(|e| e.id == "digits" && e.on && !e.decided));

        // An unchanged copy would only miss later versions.
        let toml = get(&r).toml;
        assert!(r.import(&toml).unwrap().ready && !dir.path().join("projector.toml").exists());
        let mine = r.import(&toml.replace("Projector", "Mine")).unwrap();
        assert!(!mine.ready && !mine.approved);
        assert_eq!(r.replaced(), [dir.path().join("projector.toml").display().to_string()]);
        assert_eq!(listed(&r), Some(false));
        r.approve("projector", &mine.hash).unwrap();
        r.allow_ready(false).unwrap();
        assert!(get(&r).approved && get(&r).remote.name == "Mine");
    }

    #[test]
    fn disabled_stays_disabled_without_the_file_in_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        r.allow_ready(true).unwrap();
        r.ready.pretend(&["kodi"]);
        let own = r.get("kodi").unwrap().toml.replace("Kodi", "Mine");
        let path = dir.path().join("kodi.toml");
        for text in [own.as_str(), "damaged"] {
            assert!(r.get("kodi").unwrap().approved);
            std::fs::write(&path, text).unwrap();
            r.disable("kodi").unwrap();
            std::fs::remove_file(&path).unwrap();
            assert!(!r.get("kodi").unwrap().approved);
            assert_eq!(r.turn("kodi", true).unwrap_err().code, ErrorCode::NotApproved);
            let mine = r.import(&own).unwrap();
            r.approve("kodi", &mine.hash).unwrap();
            assert!(r.get("kodi").unwrap().approved);
            std::fs::remove_file(&path).unwrap();
        }
    }

    #[test]
    fn another_version_of_a_ready_made_remote_waits_again() {
        let dir = tempfile::tempdir().unwrap();
        let r = store(dir.path());
        r.approve("projector", &r.get("projector").unwrap().hash).unwrap();
        // As if an older program had approved an older text.
        r.approvals.lock().unwrap().approved.insert("projector".into(), "old".into());
        assert_eq!(r.list("").iter().map(|s| s.approved).collect::<Vec<_>>(), [false]);
        r.allow_ready(true).unwrap();
        r.turn("projector", true).unwrap();
        assert!(r.get("projector").unwrap().approved, "one yes covers later versions");
    }

    #[cfg(windows)]
    #[test]
    fn the_program_that_would_run_is_the_one_watched() {
        let dir = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|d| dir.path().join(d));
        for d in [&first, &second] {
            std::fs::create_dir(d).unwrap();
        }
        // Not a program, so it does not run.
        std::fs::write(first.join("tool.txt"), "1").unwrap();
        let own = second.join("tool.exe");
        std::fs::write(&own, "1").unwrap();
        let toml = TOML.replace("[[rows]]", "permissions = [\"command\"]\n[[rows]]").replace(
            r#"{ type = "label", text = "hi" }"#,
            r#"{ type = "button", id = "a", label = "A", actions = [{ do = "command", argv = ["tool"] }] }"#,
        );
        let remote = Remote::from_toml(&toml).unwrap();
        let search = std::env::join_paths([&first, &second]).unwrap();
        assert_eq!(watched(&remote, &search), std::slice::from_ref(&own));
        let before = stamp(&own);
        std::fs::write(&own, "2").unwrap();
        assert_ne!(stamp(&own), before);
        std::fs::write(first.join("tool.exe"), "3").unwrap();
        assert_eq!(watched(&remote, &search), [first.join("tool.exe")]);
    }

    #[cfg(unix)]
    #[test]
    fn the_program_that_would_run_is_the_one_watched() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|d| dir.path().join(d));
        for d in [&first, &second] {
            std::fs::create_dir(d).unwrap();
        }
        symlink("/etc/passwd", first.join("uptime")).unwrap();
        let own = second.join("uptime");
        std::fs::write(&own, "#!/bin/sh").unwrap();
        std::fs::set_permissions(&own, PermissionsExt::from_mode(0o755)).unwrap();
        let remote = &ready::find("performance").unwrap().remote;
        let found = watched(remote, &std::env::join_paths([&first, &second]).unwrap());
        assert_eq!(found, [own]);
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
        // An administrator could replace even programs of the system.
        let bash = |path: &String| cfg!(windows) && path.ends_with("bash.exe");
        let watched: Vec<_> = loaded.watched.iter().filter(|path| !bash(path)).collect();
        assert_eq!(watched, [script.to_str().unwrap()], "bash itself belongs to the system");
        r.approve("run", &loaded.hash).unwrap();
        assert!(r.get("run").unwrap().approved);
        std::fs::write(&script, "echo 2").unwrap();
        assert!(!r.get("run").unwrap().approved);

        let script = script.to_str().unwrap();
        for before in
            [&["env", "bash"][..], &["timeout", "5", "/bin/sh"], &["python3.14", "-I"], &["make", "-f"]]
        {
            let loaded = r.import(&command(&[before, &[script]].concat())).unwrap();
            assert!(loaded.watched.iter().any(|path| path == script), "{before:?}");
            assert!(cfg!(windows) || loaded.watched.len() == 1, "{before:?}");
        }

        let loaded = r.import(&command(&["cat", note.to_str().unwrap()])).unwrap();
        assert!(!loaded.watched.iter().any(|path| note == Path::new(path)), "data may change");
        assert!(cfg!(windows) || loaded.watched.is_empty());
    }
}
