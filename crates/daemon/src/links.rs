//! Links that use one control of a remote without pairing, for shortcuts, NFC
//! tags and other people.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use http_body_util::{BodyExt, Limited};
use hyper::{Method, StatusCode};
use remoteanything_protocol::computer::Link;
use remoteanything_protocol::handshake::{Hash, decode, encode, same};
use remoteanything_protocol::message::{ErrorCode, Permission, Request};
use remoteanything_protocol::remote::Value;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::time::timeout;

use crate::app::{App, Caller, label, not_approved};
use crate::error::Failure;
use crate::remotes::Remotes;
use crate::transfer::Activity;
use crate::{files, web};

const PER_DEVICE: usize = 100;
const MAX_BODY: usize = 4 * 1024;
const BODY_TIME: Duration = Duration::from_secs(5);
/// How often a press that takes long says that the connection is in use.
const PRESSING: Duration = Duration::from_secs(10);
/// Links that ran out stay in the list for a while.
const KEEP_EXPIRED: u64 = 30 * 24 * 3600;

#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    device: String,
    /// SHA-256 of the secret, which itself is not kept.
    secret: String,
    /// The version of the remote that was approved.
    hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value: Option<Value>,
    link: Link,
}

pub struct Links {
    path: PathBuf,
    list: Mutex<Vec<Stored>>,
}

impl Links {
    pub fn load(state: &Path) -> Result<Links> {
        let path = state.join("links.json");
        let list = match files::read_optional(&path)? {
            Some(b) => {
                serde_json::from_slice(&b).with_context(|| format!("{} is damaged", path.display()))?
            }
            None => Vec::new(),
        };
        Ok(Links { path, list: Mutex::new(list) })
    }

    fn list(&self, device: &str) -> Vec<Link> {
        let list = self.list.lock().unwrap();
        list.iter().filter(|s| s.device == device).map(|s| s.link.clone()).collect()
    }

    fn add(&self, new: Stored) -> Result<(), Failure> {
        let mut list = self.list.lock().unwrap();
        let mut all = list.clone();
        all.retain(|s| s.link.valid_until + KEEP_EXPIRED > new.link.created);
        if all.iter().filter(|s| s.device == new.device).count() >= PER_DEVICE {
            return Err(Failure::bad_request("there are too many links, remove some"));
        }
        all.push(new);
        self.write(&all)?;
        *list = all;
        Ok(())
    }

    fn remove(&self, device: &str, id: &str) -> Result<(), Failure> {
        let mut list = self.list.lock().unwrap();
        let mut all = list.clone();
        all.retain(|s| s.device != device || s.link.id != id);
        if all.len() == list.len() {
            return Err(Failure::not_found("there is no such link"));
        }
        self.write(&all)?;
        *list = all;
        Ok(())
    }

    fn find(&self, secret: &Hash) -> Option<Stored> {
        let hash: Hash = Sha256::digest(secret).into();
        let is = |s: &&Stored| decode(&s.secret).is_ok_and(|known| same(&known, &hash));
        self.list.lock().unwrap().iter().find(is).cloned()
    }

    fn used(&self, id: &str, now: u64) {
        let mut list = self.list.lock().unwrap();
        list.iter_mut().filter(|s| s.link.id == id).for_each(|s| s.link.last_used = Some(now));
        self.write_or_warn(&list);
    }

    /// Breaks links that are not right any more, and forgets those of devices
    /// that `state` does not know.
    fn check(&self, state: impl Fn(&Stored) -> State) {
        let mut list = self.list.lock().unwrap();
        let mut changed = false;
        list.retain_mut(|s| {
            let now = state(s);
            let breaks = now == State::Broken && !s.link.broken;
            s.link.broken |= breaks;
            changed |= breaks || now == State::Gone;
            now != State::Gone
        });
        // Broken in memory in any case: this must not fail open.
        if changed {
            self.write_or_warn(&list);
        }
    }

    fn write(&self, list: &[Stored]) -> Result<(), Failure> {
        let bytes = serde_json::to_vec_pretty(list).map_err(Failure::failed)?;
        files::write_private(&self.path, &bytes).map_err(Failure::failed)
    }

    fn write_or_warn(&self, list: &[Stored]) {
        if let Err(e) = self.write(list) {
            tracing::warn!("cannot store the links: {e}");
        }
    }
}

#[derive(PartialEq, Eq)]
enum State {
    Fine,
    Broken,
    Gone,
}

/// Whether the link may stay. While the application of a ready-made remote is
/// missing, as during its update, running the link fails but nobody withdrew it.
fn is_right(s: &Stored, permissions: &[Permission], remotes: &Remotes) -> bool {
    let may = |p: &Permission| permissions.contains(p);
    may(&Permission::Links)
        && remotes.get(&s.link.remote).is_ok_and(|now| {
            (now.approved && !now.unreviewed || now.paused)
                && now.is(&s.hash)
                && now.remote.permissions.iter().all(may)
        })
}

#[derive(Deserialize)]
struct Press {
    secret: String,
    #[serde(default)]
    press: bool,
}

impl App {
    pub fn links_of(&self, caller: &Caller) -> Vec<Link> {
        self.check_links();
        self.links.list(&caller.device)
    }

    pub async fn create_link(
        &self,
        caller: &Caller,
        name: &str,
        (remote, control, value): (String, String, Option<Value>),
        valid_s: u32,
    ) -> Result<Link, Failure> {
        let name = label(name)?;
        if caller.device.is_empty() {
            return Err(Failure::unavailable("only a paired device can make links"));
        }
        // Before looking at the control, so that a change in between shows.
        let loaded = self.remotes.get(&remote)?;
        if loaded.unreviewed {
            // A link works for whoever has it, without any permission.
            return Err(not_approved(&remote));
        }
        let hash = loaded.hash;
        let found = self.control(caller, &remote, &control, value.as_ref()).await?.control;
        found.actions_with(value.as_ref()).map_err(Failure::bad_request)?;
        let (secret, created) = (files::random::<32>(), files::unix_time());
        let link = Link {
            id: encode(&files::random::<6>()),
            name,
            remote,
            control,
            created,
            valid_until: created + u64::from(valid_s),
            broken: false,
            last_used: None,
            url: None,
        };
        let id = link.id.clone();
        let (device, kept) = (caller.device.clone(), encode(&Sha256::digest(secret)));
        self.links.add(Stored { device, secret: kept, hash, value, link })?;
        // Something may have changed while it was made.
        let made = self.links_of(caller).into_iter().find(|l| l.id == id && !l.broken);
        let made = made.ok_or_else(|| Failure::failed("the remote has just changed, try again"))?;
        Ok(Link { url: Some(format!("/#run?s={}", encode(&secret))), ..made })
    }

    pub fn remove_link(&self, caller: &Caller, id: &str) -> Result<(), Failure> {
        self.links.remove(&caller.device, id)
    }

    /// Has to follow every change of remotes, approvals, devices and permissions:
    /// a link that was wrong once stays broken.
    pub fn check_links(&self) {
        self.links.check(|s| {
            let Some(device) = self.devices.get(&s.device) else { return State::Gone };
            if s.link.broken {
                return State::Broken;
            }
            if is_right(s, &device.permissions, &self.remotes) { State::Fine } else { State::Broken }
        });
    }

    /// Answers `POST /run`.
    pub async fn use_link(
        self: &Arc<Self>,
        request: web::Request,
        peer: std::net::IpAddr,
        activity: &Activity,
    ) -> web::Response {
        if request.method() != Method::POST {
            return web::plain(StatusCode::METHOD_NOT_ALLOWED, "this only answers POST");
        }
        if self.limiter.blocked(peer) {
            let text = "too many failed attempts, wait a minute";
            return web::failure(StatusCode::TOO_MANY_REQUESTS, ErrorCode::RateLimited, text);
        }
        let body = timeout(BODY_TIME, Limited::new(request.into_body(), MAX_BODY).collect()).await;
        let press = body.ok().and_then(Result::ok).map(|b| b.to_bytes());
        let Some(press) = press.and_then(|b| serde_json::from_slice::<Press>(&b).ok()) else {
            return web::failure(StatusCode::BAD_REQUEST, ErrorCode::BadRequest, "this is not a link");
        };
        let nothing = || {
            let text = "this link does not work, or not any more";
            web::failure(StatusCode::NOT_FOUND, ErrorCode::NotFound, text)
        };
        let Some(secret) = decode(&press.secret).ok().filter(|s| self.links.find(s).is_some()) else {
            self.limiter.failure(peer);
            return nothing();
        };
        // Whoever has a real link does not guess, so an old one blocks nobody.
        self.check_links();
        let found = self.links.find(&secret);
        let found = found.filter(|s| !s.link.broken && files::unix_time() < s.link.valid_until);
        let Some(stored) = found else { return nothing() };
        if press.press
            && let Err(e) = self.press(&stored, activity).await
        {
            // Details may contain output, they are in the log on the computer.
            return match e.code {
                ErrorCode::RateLimited => {
                    let text = "too much is happening at once, try again";
                    web::failure(StatusCode::TOO_MANY_REQUESTS, e.code, text)
                }
                code => web::failure(StatusCode::BAD_GATEWAY, code, "it did not work"),
            };
        }
        web::json(&serde_json::json!({"name": stored.link.name, "valid_until": stored.link.valid_until}))
    }

    /// Counts as a connection of the device, so it ends together with those.
    async fn press(self: &Arc<Self>, stored: &Stored, activity: &Activity) -> Result<(), Failure> {
        let link = &stored.link;
        let device = self.devices.get(&stored.device);
        let device = device.ok_or_else(|| Failure::not_found("the device was removed"))?;
        let mut connection = self.connect_device(&device)?;
        connection.caller.name += &format!(", link {:?}", link.name);
        self.links.used(&link.id, files::unix_time());
        let (remote, control, value) = (link.remote.clone(), link.control.clone(), stored.value.clone());
        let mut work =
            self.handle(&connection.caller, Some(0), Request::RemotesRun { remote, control, value });
        loop {
            activity.go_on();
            if let Ok(result) = timeout(PRESSING, &mut work).await {
                return result.map(|_| ());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(device: &str, id: &str, secret: &Hash) -> Stored {
        let link = Link {
            id: id.into(),
            name: "Light".into(),
            remote: "r".into(),
            control: "c".into(),
            created: 1000,
            valid_until: 2000,
            broken: false,
            last_used: None,
            url: None,
        };
        let secret = encode(&Sha256::digest(secret));
        Stored { device: device.into(), secret, hash: "h".into(), value: None, link }
    }

    #[test]
    fn a_broken_link_stays_broken() {
        let dir = tempfile::tempdir().unwrap();
        let links = Links::load(dir.path()).unwrap();
        links.add(stored("a", "1", &[1; 32])).unwrap();
        links.add(stored("b", "2", &[2; 32])).unwrap();
        assert!(links.find(&[3; 32]).is_none());
        links.check(|s| if s.device == "a" { State::Broken } else { State::Gone });
        links.check(|_| State::Fine);
        let links = Links::load(dir.path()).unwrap();
        assert!(links.find(&[1; 32]).unwrap().link.broken && links.find(&[2; 32]).is_none());
        assert!(links.remove("b", "1").is_err(), "another device");
        links.remove("a", "1").unwrap();
    }

    #[test]
    fn a_link_outlives_an_update_of_the_application() {
        let dir = tempfile::tempdir().unwrap();
        let devices = crate::devices::Devices::load(dir.path()).unwrap();
        let remotes = Remotes::load(dir.path().to_path_buf(), dir.path(), devices.into()).unwrap();
        remotes.allow_ready(true).unwrap();
        remotes.ready.pretend(&["kodi"]);
        let kodi = remotes.get("kodi").unwrap();
        assert!(kodi.approved);
        let mut link = stored("a", "1", &[1; 32]);
        (link.link.remote, link.hash) = ("kodi".into(), kodi.hash);
        let right = || is_right(&link, &Permission::ALL, &remotes);
        remotes.ready.pretend(&[]);
        assert!(right() && !remotes.get("kodi").unwrap().approved, "it stays, but does not run");
        // Decisions end it all the same.
        remotes.turn("kodi", false).unwrap();
        assert!(!right());
        remotes.turn("kodi", true).unwrap();
        assert!(right());
        remotes.allow_ready(false).unwrap();
        assert!(!right());
    }

    #[test]
    fn a_link_from_an_earlier_program_stays() {
        let dir = tempfile::tempdir().unwrap();
        let devices = crate::devices::Devices::load(dir.path()).unwrap();
        let remotes = Remotes::load(dir.path().to_path_buf(), dir.path(), devices.into()).unwrap();
        remotes.allow_ready(true).unwrap();
        remotes.ready.pretend(&["kodi"]);
        let mut link = stored("a", "1", &[1; 32]);
        link.link.remote = "kodi".into();
        assert!(!is_right(&link, &Permission::ALL, &remotes), "another version");
        for text in &crate::ready::find("kodi").unwrap().earlier {
            link.hash = crate::remotes::hash(text.as_bytes());
            assert!(is_right(&link, &Permission::ALL, &remotes));
        }
    }

    #[test]
    fn a_device_has_a_limited_number() {
        let dir = tempfile::tempdir().unwrap();
        let links = Links::load(dir.path()).unwrap();
        for i in 0..PER_DEVICE {
            links.add(stored("a", &i.to_string(), &[1; 32])).unwrap();
        }
        assert!(links.add(stored("a", "x", &[1; 32])).is_err());
        links.add(stored("b", "x", &[1; 32])).unwrap();
        // Long expired ones make room.
        let mut later = stored("a", "y", &[1; 32]);
        later.link.created = 2000 + KEEP_EXPIRED;
        links.add(later).unwrap();
        assert_eq!(links.list("a").len(), 1);
    }
}
