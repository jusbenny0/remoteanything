//! The remotes that come with the program, and which of them are on.
//!
//! They are read from the program itself, never from a folder, so nothing else
//! can pass for one of them. What is kept here only says which are on. A newer
//! program therefore brings its newer remotes by itself.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use remoteanything_protocol::remote::Remote;
use serde::{Deserialize, Serialize};

use crate::error::Failure;
use crate::remotes::{missing_programs, on_path};
use crate::{apps, files};

/// How long to believe which applications are installed.
const FRESH: Duration = Duration::from_secs(30);

/// Without an address, a name or a code from the person they do nothing.
const TEMPLATES: [&str; 4] = ["home-assistant", "home-switch", "hue", "ir-volume"];

/// Programs that a remote is for but neither starts nor names.
const PROGRAMS: [(&str, &str); 3] = [("cmus", "cmus"), ("feh", "feh"), ("mpd", "mpd")];

/// Not on by themselves although their application is installed: they need
/// settings there, or another remote for the same application comes first.
const ON_REQUEST: [&str; 7] =
    ["blender-views", "discord", "navigation", "obs", "okular-read", "reading", "tabs"];

pub struct Supplied {
    pub remote: Remote,
    pub toml: &'static str,
}

static ALL: LazyLock<BTreeMap<String, Supplied>> = LazyLock::new(|| {
    let texts: &[&'static str] = include!(concat!(env!("OUT_DIR"), "/ready.rs"));
    let read = |toml: &&'static str| {
        let remote = Remote::from_toml(toml).expect("tests check every file");
        (remote.id.clone(), Supplied { remote, toml })
    };
    texts.iter().map(read).collect()
});

pub fn find(id: &str) -> Option<&'static Supplied> {
    ALL.get(id)
}

pub fn ids() -> impl Iterator<Item = &'static str> {
    ALL.keys().map(String::as_str)
}

pub fn is_template(id: &str) -> bool {
    TEMPLATES.contains(&id)
}

/// What this computer has.
#[derive(Default)]
struct Found {
    /// Desktop file IDs.
    apps: BTreeSet<String>,
    /// As in `XDG_CURRENT_DESKTOP`.
    desktop: String,
}

impl Found {
    fn look() -> Found {
        let listed = apps::installed().into_iter().filter(|(_, app)| app.listed);
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        Found { apps: listed.map(|(id, _)| id).collect(), desktop }
    }

    /// Whether an application that the remote is for is installed. Snap calls
    /// Firefox `firefox_firefox`.
    fn has_app(&self, remote: &Remote) -> bool {
        remote.apps.iter().any(|app| self.apps.contains(app) || self.apps.contains(&format!("{app}_{app}")))
    }

    fn missing(&self, remote: &Remote) -> BTreeSet<String> {
        let mut names = missing_programs(remote);
        let programs = PROGRAMS.iter().filter(|(id, _)| *id == remote.id).map(|(_, name)| *name);
        names.extend(programs.filter(|name| !on_path(name)).map(str::to_string));
        if !remote.apps.is_empty() && !self.has_app(remote) {
            names.extend(remote.apps.iter().min_by_key(|app| app.len()).cloned());
        }
        names
    }

    /// Whether the remote is on without anybody asking for it. Those that only
    /// repeat what a client has anyway, such as volume or power, are not.
    fn suggests(&self, remote: &Remote) -> bool {
        let has = |id| find(id).is_some_and(|r| self.has_app(&r.remote));
        let desktop = |name| self.desktop.split(':').any(|d| d == name);
        let fits = match remote.id.as_str() {
            "cmus" => true,
            "slides" => !has("impress"),
            "youtube" => has("browser"),
            "plasma-desktops" | "plasma-windows" => desktop("KDE"),
            "windows" | "workspaces" => desktop("GNOME"),
            "sway" => desktop("sway"),
            id => !remote.apps.is_empty() && !ON_REQUEST.contains(&id) && !is_template(id),
        };
        fits && self.missing(remote).is_empty()
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// Whether the person lets devices use these remotes. Missing until asked.
    allowed: Option<bool>,
    /// Turned on or off by somebody. The others follow what is installed.
    on: BTreeSet<String>,
    off: BTreeSet<String>,
    /// Those of `off` that a person turned off at the computer.
    locked: BTreeSet<String>,
}

pub struct Ready {
    path: PathBuf,
    state: Mutex<State>,
    found: Mutex<Option<(Instant, Arc<Found>)>>,
}

impl Ready {
    pub fn load(state: &Path) -> Result<Ready> {
        let path = state.join("catalogue.json");
        let state = match files::read_optional(&path)? {
            Some(b) => {
                serde_json::from_slice(&b).with_context(|| format!("{} is damaged", path.display()))?
            }
            None => State::default(),
        };
        Ok(Ready { path, state: Mutex::new(state), found: Mutex::default() })
    }

    fn found(&self) -> Arc<Found> {
        let mut found = self.found.lock().unwrap();
        match &*found {
            Some((read, now)) if read.elapsed() < FRESH => now.clone(),
            _ => {
                let now = Arc::new(Found::look());
                *found = Some((Instant::now(), now.clone()));
                now
            }
        }
    }

    pub fn allowed(&self) -> Option<bool> {
        self.state.lock().unwrap().allowed
    }

    pub fn allow(&self, allowed: bool) -> Result<(), Failure> {
        self.change(|s| s.allowed = Some(allowed))
    }

    pub fn is_off(&self, id: &str) -> bool {
        self.state.lock().unwrap().off.contains(id)
    }

    /// Whether only a person at the computer can turn it on.
    pub fn is_locked(&self, id: &str) -> bool {
        self.state.lock().unwrap().locked.contains(id)
    }

    /// Whether it is on, provided that the person allows these remotes.
    pub fn is_on(&self, id: &str) -> bool {
        let state = self.state.lock().unwrap().clone();
        let suggested = || find(id).is_some_and(|r| self.found().suggests(&r.remote));
        !state.off.contains(id) && (state.on.contains(id) || suggested())
    }

    pub fn turn(&self, id: &str, on: bool) -> Result<(), Failure> {
        self.change(|s| {
            let (to, from) = if on { (&mut s.on, &mut s.off) } else { (&mut s.off, &mut s.on) };
            from.remove(id);
            to.insert(id.to_string());
            if on {
                s.locked.remove(id);
            }
        })
    }

    /// Turns it off for a person at the computer.
    pub fn lock(&self, id: &str) -> Result<(), Failure> {
        self.change(|s| {
            s.on.remove(id);
            s.off.insert(id.to_string());
            s.locked.insert(id.to_string());
        })
    }

    #[cfg(test)]
    pub fn pretend(&self, apps: &[&str]) {
        let apps = apps.iter().map(|a| a.to_string()).collect();
        let found = Arc::new(Found { apps, desktop: String::new() });
        *self.found.lock().unwrap() = Some((Instant::now(), found));
    }

    pub fn missing(&self, remote: &Remote) -> BTreeSet<String> {
        self.found().missing(remote)
    }

    fn change(&self, edit: impl FnOnce(&mut State)) -> Result<(), Failure> {
        let mut state = self.state.lock().unwrap();
        let mut new = state.clone();
        edit(&mut new);
        let bytes = serde_json::to_vec_pretty(&new).map_err(Failure::failed)?;
        files::write_private(&self.path, &bytes).map_err(Failure::failed)?;
        *state = new;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(apps: &[&str], desktop: &str) -> Vec<&'static str> {
        let apps = apps.iter().map(|a| a.to_string()).collect();
        let found = Found { apps, desktop: desktop.into() };
        // Depends on the programs of the computer that runs the test.
        let on = ALL.values().filter(|r| r.remote.id != "cmus" && found.suggests(&r.remote));
        on.map(|r| r.remote.id.as_str()).collect()
    }

    #[test]
    fn installed_applications_bring_their_remotes() {
        assert_eq!(on(&[], ""), ["slides"]);
        assert_eq!(on(&["vlc", "some.other"], ""), ["slides", "vlc"]);
        // One for each application, and none where it is not enough to have it.
        let many = ["firefox_firefox", "libreoffice-impress", "org.kde.okular", "discord", "kodi"];
        assert_eq!(on(&many, ""), ["browser", "impress", "kodi", "okular", "youtube"]);
        assert_eq!(on(&["org.libreoffice.LibreOffice"], ""), ["impress", "writer"]);
    }

    #[test]
    fn each_desktop_brings_its_own() {
        assert_eq!(on(&[], "KDE"), ["plasma-desktops", "plasma-windows", "slides"]);
        assert_eq!(on(&[], "ubuntu:GNOME"), ["slides", "windows", "workspaces"]);
        assert!(!on(&[], "GNOME-Flashback").contains(&"windows"));
    }

    #[test]
    fn special_remotes_exist_and_are_never_suggested() {
        let apps: Vec<&str> = ALL.values().flat_map(|r| r.remote.apps.iter().map(String::as_str)).collect();
        let on = on(&apps, "KDE:GNOME:sway");
        for id in ON_REQUEST.iter().chain(&TEMPLATES).chain(&["mpd", "feh"]) {
            assert!(find(id).is_some() && !on.contains(id), "{id}");
        }
        assert!(PROGRAMS.iter().all(|(id, _)| find(id).is_some()));
        for r in ALL.values() {
            assert_eq!(r.toml.contains("# Template."), is_template(&r.remote.id), "{}", r.remote.id);
        }
    }

    #[test]
    fn tells_what_is_missing() {
        let missing = |id: &str, app: &str| {
            Found { apps: [app.to_string()].into(), ..Found::default() }.missing(&find(id).unwrap().remote)
        };
        assert!(missing("vlc", "org.videolan.VLC").is_empty() && missing("slides", "").is_empty());
        assert_eq!(missing("vlc", "mpv"), ["vlc".to_string()].into());
    }
}
