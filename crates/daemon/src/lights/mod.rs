//! The lights at home. Their keys stay in a file on this computer that only its
//! user can read: they are in no answer, no log and no message about a problem.

mod frames;
mod home_assistant;
mod tuya;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use futures_util::future::join_all;
use remoteanything_protocol::handshake::encode;
use remoteanything_protocol::light::{
    FoundLight, HomeAssistant, Light, LightChange, Lights as Own, OwnLight, Secret,
};
use serde::{Deserialize, Serialize};
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::app::label;
use crate::error::Failure;
use crate::files;
use frames::Version;
use home_assistant::{Account, Entity};
use tuya::{Heard, Lamp, Place, Target};

const MAX_LIGHTS: usize = 100;
/// Lights announce themselves about every five seconds.
const LISTEN: Duration = Duration::from_secs(8);
/// A Home Assistant that did not answer is left alone for this long.
const REST: Duration = Duration::from_secs(8);

/// Why a light does not do what it should.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    Away,
    /// Something is there, but the key does not open what it says.
    Key,
    Refused,
    Token,
    TooLong,
    /// The computer is in a foreign network.
    Abroad,
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Trouble::Away => "it does not answer: it has no power or is not in this network",
            Trouble::Key => {
                "it answers, but not to this key: the key changes whenever the light is paired with an app again"
            }
            Trouble::Refused => "it refused the request",
            Trouble::Token => "Home Assistant does not accept the token",
            Trouble::TooLong => "its answer is too long",
            Trouble::Abroad => "the computer is not in a home network now",
        })
    }
}

/// As typed by a person.
pub struct NewLight {
    pub name: String,
    pub device: String,
    pub key: Secret,
    pub address: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    tuya: Vec<Bulb>,
    #[serde(default)]
    home_assistant: Option<Account>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Bulb {
    id: String,
    name: String,
    device: String,
    key: Secret,
    address: String,
    version: String,
}

impl Bulb {
    fn place(&self) -> Option<Place> {
        Some(Place { address: tuya::address(&self.address)?, version: Version::parse(&self.version)? })
    }
}

/// What Home Assistant said last.
#[derive(Default)]
struct Told {
    entities: Vec<Entity>,
    failed: Option<(Instant, Trouble)>,
}

pub struct Lights {
    path: PathBuf,
    /// Why the file cannot be used. It stays as it is until a person has repaired it.
    damaged: Option<String>,
    stored: Mutex<Stored>,
    lamps: Mutex<HashMap<String, Arc<Lamp>>>,
    told: tokio::sync::Mutex<Told>,
    heard: Heard,
    /// Ends the listening when there is no light any more.
    listening: Mutex<Option<DropGuard>>,
    /// Where lights announce themselves.
    port: u16,
}

impl Lights {
    /// Without a file that can be read there are no lights, but everything else works.
    pub fn load(state: &Path) -> Lights {
        let path = state.join("lights.json");
        let (stored, damaged) = match read(&path) {
            Ok(stored) => (stored, None),
            Err(e) => {
                let why = format!(
                    "the lights are off, {e:#}. Repair the file or move it away, then restart the agent"
                );
                tracing::warn!("{why}");
                (Stored::default(), Some(why))
            }
        };
        Lights {
            path,
            damaged,
            stored: Mutex::new(stored),
            lamps: Mutex::default(),
            told: tokio::sync::Mutex::default(),
            heard: Heard::default(),
            listening: Mutex::default(),
            port: tuya::ANNOUNCE_PORT,
        }
    }

    /// Fails with the reason if the file of the lights cannot be used.
    pub fn check(&self) -> Result<(), Failure> {
        self.damaged.clone().map_or(Ok(()), |why| Err(Failure::unavailable(why)))
    }

    pub fn any(&self) -> bool {
        let stored = self.stored.lock().unwrap();
        !stored.tuya.is_empty() || stored.home_assistant.is_some()
    }

    /// Every light, sorted by name. One that does not answer is only not available.
    pub async fn list(&self, home: bool) -> Vec<Light> {
        let own = self.own(home).await;
        let mut all: Vec<Light> = own.lights.into_iter().map(|l| l.light).collect();
        all.extend(own.home_assistant.into_iter().flat_map(|h| h.lights));
        all.sort_by_cached_key(|l| l.name.to_lowercase());
        all
    }

    /// The same for the person at the computer, with the reasons.
    pub async fn own(&self, home: bool) -> Own {
        let stored = self.stored.lock().unwrap().clone();
        self.keep_listening(!stored.tuya.is_empty());
        let looks = join_all(stored.tuya.iter().map(|bulb| self.look(bulb, home)));
        let (lights, home_assistant) = tokio::join!(looks, async {
            match &stored.home_assistant {
                Some(account) => Some(self.ask(account, home).await),
                None => None,
            }
        });
        Own { lights, home_assistant }
    }

    async fn look(&self, bulb: &Bulb, home: bool) -> OwnLight {
        let (points, result) = match self.target(bulb, home) {
            Ok(target) => self.lamp(&bulb.id).look(&target).await,
            Err(e) => (Default::default(), Err(e)),
        };
        let mut shown = bulb.clone();
        if let Ok(Some(place)) = result {
            shown = self.remember(bulb, place);
        }
        let problem = result.err().map(|e| e.to_string());
        OwnLight {
            light: tuya::light(&bulb.id, &bulb.name, problem.is_none(), &points),
            device: shown.device,
            address: shown.address,
            version: shown.version,
            problem,
        }
    }

    async fn ask(&self, account: &Account, home: bool) -> HomeAssistant {
        let mut told = self.told.lock().await;
        let resting = told.failed.filter(|(when, _)| when.elapsed() < REST);
        let result = match resting {
            Some((_, trouble)) => Err(trouble),
            None if account.only_at_home() && !home => Err(Trouble::Abroad),
            None => home_assistant::lights(account).await,
        };
        let problem = match result {
            Ok(entities) => {
                *told = Told { entities, failed: None };
                None
            }
            Err(trouble) => {
                if resting.is_none() {
                    told.failed = Some((Instant::now(), trouble));
                }
                Some(trouble.to_string())
            }
        };
        let mut lights: Vec<Light> = told.entities.iter().map(|e| e.light.clone()).collect();
        if problem.is_some() {
            lights.iter_mut().for_each(|l| l.available = false);
            if lights.is_empty() {
                // Otherwise nobody would learn that something is missing.
                let (id, name) = (home_assistant::PREFIX.into(), "Home Assistant".into());
                lights.push(Light { id, name, ..Light::default() });
            }
        }
        HomeAssistant { address: account.address.clone(), lights, problem }
    }

    /// Changes a light. Without an answer it comes back as not available.
    pub async fn set(&self, id: &str, change: &LightChange, home: bool) -> Result<Light, Failure> {
        if id.starts_with(home_assistant::PREFIX) {
            return self.set_entity(id, change, home).await;
        }
        let bulb =
            self.stored.lock().unwrap().tuya.iter().find(|b| b.id == id).cloned().ok_or_else(unknown)?;
        self.keep_listening(true);
        let (points, result) = match self.target(&bulb, home) {
            Ok(target) => self.lamp(id).change(&target, change).await,
            Err(e) => (Default::default(), Err(e)),
        };
        if let Ok(place) = result {
            self.remember(&bulb, place);
        }
        done(tuya::light(id, &bulb.name, result.is_ok(), &points), result.map(|_| ()))
    }

    async fn set_entity(&self, id: &str, change: &LightChange, home: bool) -> Result<Light, Failure> {
        let account = self.stored.lock().unwrap().home_assistant.clone().ok_or_else(unknown)?;
        let mut told = self.told.lock().await;
        let find = |told: &Told| told.entities.iter().position(|e| e.light.id == id);
        if account.only_at_home() && !home {
            let light = find(&told).map(|at| told.entities[at].light.clone());
            return light.map(|l| Light { available: false, ..l }).ok_or_else(unknown);
        }
        // After a start, or if it has just come back.
        if !find(&told).is_some_and(|at| told.entities[at].light.available) {
            match home_assistant::lights(&account).await {
                Ok(entities) => *told = Told { entities, failed: None },
                Err(trouble) => {
                    told.failed = Some((Instant::now(), trouble));
                    let known = find(&told).map(|at| told.entities[at].light.clone());
                    let light = known.unwrap_or(Light {
                        id: id.into(),
                        name: "Home Assistant".into(),
                        ..Light::default()
                    });
                    return Ok(Light { available: false, ..light });
                }
            }
        }
        let at = find(&told).ok_or_else(unknown)?;
        let entity = told.entities[at].clone();
        if !entity.light.available {
            return Ok(entity.light);
        }
        let result = home_assistant::change(&account, &entity, change).await;
        if let Ok(light) = &result {
            told.entities[at].light = light.clone();
        }
        let trouble = result.as_ref().map(|_| ()).map_err(|e| *e);
        done(result.unwrap_or(Light { available: false, ..entity.light }), trouble)
    }

    /// Listens for lights and says nothing itself.
    pub async fn find(&self) -> Result<Vec<FoundLight>, Failure> {
        let heard = Heard::default();
        self.hear(&heard, || false).await?;
        let stored = self.stored.lock().unwrap();
        let mut found: Vec<FoundLight> = heard
            .all()
            .into_iter()
            .map(|(device, place)| FoundLight {
                address: place.address.ip().to_string(),
                version: place.version.name().into(),
                known: stored.tuya.iter().any(|b| b.device == device),
                device,
            })
            .collect();
        found.sort_by(|a, b| a.device.cmp(&b.device));
        Ok(found)
    }

    async fn hear(&self, heard: &Heard, enough: impl Fn() -> bool) -> Result<(), Failure> {
        let until = async {
            let end = Instant::now() + LISTEN;
            while Instant::now() < end && !enough() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        tokio::select! {
            result = tuya::listen(self.port, heard.clone()) => {
                let why = result.err().map(|e| e.to_string()).unwrap_or_default();
                Err(Failure::unavailable(format!("cannot listen for lights on UDP port {}: {why}", self.port)))
            }
            () = until => Ok(()),
        }
    }

    /// Adds a light, or gives a known one a new key and name.
    pub async fn add(&self, new: NewLight, home: bool) -> Result<(), Failure> {
        self.check()?;
        let name = label(&new.name)?;
        let device = new.device.trim().to_string();
        if !tuya::is_device(&device) {
            return Err(Failure::bad_request("the device ID has only letters and digits, about 20 of them"));
        }
        let key = Secret(new.key.0.trim().to_string());
        read_key(&key).ok_or_else(|| Failure::bad_request("the local key has exactly 16 characters"))?;
        let version = match new.version.as_deref().map(str::trim) {
            None => None,
            Some(v) => Some(Version::parse(v).ok_or_else(|| {
                Failure::bad_request("only the versions 3.3, 3.4 and 3.5 of the protocol are known")
            })?),
        };
        let address = match new.address.as_deref().map(str::trim) {
            None => None,
            Some(a) => Some(tuya::address(a).ok_or_else(|| {
                Failure::bad_request("the address must be one in the local network, such as 192.168.1.20")
            })?),
        };
        let mut place = None;
        if address.is_none() || version.is_none() {
            let heard = self.heard.clone();
            let find = || heard.get(&device);
            let listened = self.hear(&heard, || find().is_some()).await;
            place = find();
            if address.is_none() && place.is_none() {
                listened?;
                return Err(Failure::not_found(
                    "this light was not heard in the network. Is it on? A firewall may be in the way, then give \
                     its address, which the router knows",
                ));
            }
        }
        let address = address.or(place.map(|p| p.address)).expect("one of them is known");
        let versions = match version.or(place.map(|p| p.version)) {
            Some(version) => vec![version],
            None => Version::ALL.to_vec(),
        };
        let old = self.stored.lock().unwrap().tuya.iter().find(|b| b.device == device).map(|b| b.id.clone());
        let mut bulb = Bulb {
            // The same as before, so that what phones have remembered still works.
            id: old.unwrap_or_else(|| encode(&files::random::<6>())),
            name,
            device,
            key,
            address: String::new(),
            version: String::new(),
        };
        // It takes one connection only, and that may still be open.
        self.lamps.lock().unwrap().remove(&bulb.id);
        let mut trouble = None;
        let mut answered = None;
        for version in versions {
            bulb.settle(Place { address, version });
            let mut target = self.target(&bulb, home).map_err(Failure::failed)?;
            target.places = vec![Place { address, version }];
            let lamp = Arc::new(Lamp::default());
            match lamp.look(&target).await.1 {
                Ok(_) => {
                    answered = Some(lamp);
                    break;
                }
                // Nobody is there, whatever language is tried.
                Err(Trouble::Away) if trouble.is_none() => {
                    trouble = Some(Trouble::Away);
                    break;
                }
                Err(e) => trouble = trouble.or(Some(e)),
            }
        }
        let Some(lamp) = answered else {
            let why = trouble.unwrap_or(Trouble::Away);
            return Err(Failure::failed(format!("the light was not added, {why}")));
        };
        self.lamps.lock().unwrap().insert(bulb.id.clone(), lamp);
        self.edit(|stored| {
            stored.tuya.retain(|b| b.device != bulb.device);
            if stored.tuya.len() >= MAX_LIGHTS {
                return Err(Failure::bad_request("there are too many lights"));
            }
            stored.tuya.push(bulb);
            Ok(())
        })
    }

    pub fn remove(&self, id: &str) -> Result<(), Failure> {
        self.edit(|stored| {
            let before = stored.tuya.len();
            stored.tuya.retain(|b| b.id != id);
            if stored.tuya.len() == before { Err(unknown()) } else { Ok(()) }
        })?;
        self.lamps.lock().unwrap().remove(id);
        Ok(())
    }

    pub async fn use_home_assistant(&self, address: &str, token: &Secret, home: bool) -> Result<(), Failure> {
        self.check()?;
        let account = Account::new(address, &token.0)?;
        if account.only_at_home() && !home {
            return Err(Failure::failed(Trouble::Abroad));
        }
        let mut told = self.told.lock().await;
        let entities = home_assistant::lights(&account).await;
        let entities = entities.map_err(|e| Failure::failed(format!("Home Assistant was not added, {e}")))?;
        self.edit(|stored| {
            stored.home_assistant = Some(account);
            Ok(())
        })?;
        *told = Told { entities, failed: None };
        Ok(())
    }

    pub fn forget_home_assistant(&self) -> Result<(), Failure> {
        self.edit(|stored| stored.home_assistant.take().map(|_| ()).ok_or_else(unknown))
    }

    /// Memory only changes once the file is written.
    fn edit(&self, edit: impl FnOnce(&mut Stored) -> Result<(), Failure>) -> Result<(), Failure> {
        self.check()?;
        let mut stored = self.stored.lock().unwrap();
        let mut new = stored.clone();
        edit(&mut new)?;
        let bytes = serde_json::to_vec_pretty(&new).map_err(Failure::failed)?;
        files::write_private(&self.path, &bytes).map_err(Failure::failed)?;
        *stored = new;
        Ok(())
    }

    fn lamp(&self, id: &str) -> Arc<Lamp> {
        self.lamps.lock().unwrap().entry(id.into()).or_default().clone()
    }

    fn target(&self, bulb: &Bulb, home: bool) -> Result<Target, Trouble> {
        // What was only heard could come from anybody, so it is tried when the light
        // is no longer where it answered, and kept once it has answered to the key.
        let heard = self.heard.get(&bulb.device);
        let mut places: Vec<Place> = bulb.place().into_iter().chain(heard).collect();
        places.dedup();
        places.retain(|p| home || p.address.ip().is_loopback());
        if places.is_empty() {
            return Err(if home { Trouble::Away } else { Trouble::Abroad });
        }
        Ok(Target { device: bulb.device.clone(), key: read_key(&bulb.key).ok_or(Trouble::Key)?, places })
    }

    /// Where it answered is where it is looked for after the next start.
    fn remember(&self, bulb: &Bulb, place: Place) -> Bulb {
        let mut now = bulb.clone();
        if bulb.place() != Some(place) {
            now.settle(place);
            let _ = self.edit(|stored| {
                stored.tuya.iter_mut().filter(|b| b.id == bulb.id).for_each(|b| b.settle(place));
                Ok(())
            });
        }
        now
    }

    /// Lights get new addresses, so the agent listens as long as it has any.
    fn keep_listening(&self, wanted: bool) {
        let mut listening = self.listening.lock().unwrap();
        if !wanted {
            *listening = None;
        } else if listening.is_none() {
            let end = CancellationToken::new();
            let (heard, port, ended) = (self.heard.clone(), self.port, end.clone());
            tokio::spawn(async move {
                tokio::select! {
                    result = tuya::listen(port, heard) => {
                        if let Err(e) = result {
                            tracing::warn!("cannot listen for lights on UDP port {port}: {e}");
                        }
                    }
                    () = ended.cancelled() => {}
                }
            });
            *listening = Some(end.drop_guard());
        }
    }
}

impl Bulb {
    fn settle(&mut self, place: Place) {
        let port = place.address.port();
        self.address =
            if port == tuya::PORT { place.address.ip().to_string() } else { place.address.to_string() };
        self.version = place.version.name().into();
    }
}

fn read(path: &Path) -> Result<Stored> {
    let Some(bytes) = files::read_optional(path)? else { return Ok(Stored::default()) };
    // The reason could quote a key.
    let read = serde_json::from_slice(&bytes).map_err(|e| anyhow::anyhow!("line {}", e.line()));
    read.with_context(|| format!("{} is damaged", path.display()))
}

fn read_key(key: &Secret) -> Option<frames::Key> {
    key.0.as_bytes().try_into().ok()
}

fn unknown() -> Failure {
    Failure::not_found("there is no such light")
}

/// A light that is away is no error, one that refuses is.
fn done(light: Light, result: Result<(), Trouble>) -> Result<Light, Failure> {
    match result {
        Err(Trouble::Refused) => Err(Failure::failed("the light refused the request")),
        _ => Ok(light),
    }
}
