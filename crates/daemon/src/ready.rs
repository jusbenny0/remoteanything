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
use remoteanything_protocol::remote::{Action, Control, Remote};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::Failure;
use crate::remotes::{hash, missing_programs, on_path};
use crate::windows::is_snap_of;
use crate::{apps, files, sys};

/// How long to believe which applications are installed.
const FRESH: Duration = Duration::from_secs(30);

/// Without an address, a name or a code from the person they do nothing.
const TEMPLATES: [&str; 4] = ["home-assistant", "home-switch", "hue", "ir-volume"];

/// Programs that a remote is for but neither starts nor names.
/// Any one of them is enough.
const PROGRAMS: [(&str, &[&str]); 3] =
    [("cmus", &["cmus"]), ("feh", &["feh"]), ("mpd", &["mpd-mpris", "mpDris2"])];

/// Web pages. Keys reach them only in a browser.
const PAGES: [&str; 7] =
    ["google-slides", "netflix-disney", "prime-video", "stremio", "teams", "vimeo", "youtube"];

/// What a ready-made remote did before it was made to do less: the same keys
/// for fewer applications, or a control less. A person who approved that has
/// approved this too, so approvals and links stay.
const NARROWED: [(&str, &str); 11] = [
    ("anki", "b1:7affa895df1a22703185a94d51f81a085d87ab36042f75bc1fdc994788f7bd00"),
    ("browser", "b1:1c239f19c97eabebfceee3ad7344c9e1a8a00ad8b85e83576dcf5d0d663d1b90"),
    ("google-slides", "b1:22fd0b5e32073d7228be228484bf15159f0e5a488a320358ae1d8aebcbab9260"),
    ("impress", "b1:9db532ff8868ea1fc019d9758ea799f41b0e67c94439c4a0d37b2a709f0846f1"),
    ("netflix-disney", "b1:17ce7f34458daf4080f10be118680d2d3fe755011f621f3aab296b9ea1b5de3c"),
    ("okular", "b1:1841a32858e5921a9fe416780be5f3acf61ef1e68789a1b188f8c8face5e7b21"),
    ("prime-video", "b1:a7a813b38f6bef617c94f0138cdd5f26929dddbff321b14067ff178f0b701f8d"),
    ("stremio", "b1:3ef5e41b523fdcb946bd6fb04db3dac78b022c96a789eaa796711494aae19f15"),
    ("teams", "b1:ef73d96a1649edd9cff09736922cc3c910dfe4d8c08d5282463ea5ae648c55a2"),
    ("vimeo", "b1:888ec1b4767159231574290becf88b8b7c21fc4d942bcc3d0423a5f5d1330436"),
    ("youtube", "b1:867e25e433bd8b08597ee1da15a21bddbaa2d313366c1748dba08817dee012d1"),
];

/// Generic remotes that repeat what a client has anyway or are seldom wanted.
/// While nobody chose them, clients keep them aside.
const EXTRA: [&str; 7] =
    ["browser", "plasma-desktops", "plasma-windows", "slides", "sway", "windows", "workspaces"];

/// Programs that start Minecraft; the game itself has no desktop file.
const MINECRAFT: [&str; 6] = [
    "minecraft-launcher",
    "com.mojang.Minecraft",
    "org.prismlauncher.PrismLauncher",
    "com.modrinth.ModrinthApp",
    "atlauncher",
    "com.atlauncher.ATLauncher",
];

/// Not on by themselves although their application is installed: they need
/// settings there, or another remote for the same application comes first.
const ON_REQUEST: [&str; 8] =
    ["blender-views", "discord", "feh", "navigation", "obs", "okular-read", "reading", "tabs"];

pub struct Supplied {
    pub remote: Remote,
    pub toml: &'static str,
    /// See `behaviour`.
    pub behaviour: String,
    /// Hashes of the texts with the same behaviour that came with programs
    /// which tied approvals and links to the text.
    pub earlier: Vec<&'static str>,
}

/// What a remote does, as a hash that starts with `b1:`, so that it is never
/// one of a text. How it looks is left out: names, labels, icons, translations
/// and the layout. Everything else counts, also what is added to the format
/// later. If this ever gives another result for the same remote, approvals and
/// links of ready-made remotes end with the update.
fn behaviour(remote: &Remote) -> String {
    let mut remote = remote.clone();
    let mut controls: Vec<Control> = remote.rows.drain(..).flat_map(|row| row.controls).collect();
    controls.retain(|c| !matches!(c, Control::Label { text: _, width: _ }));
    // All fields are named, so that a new one has to be put on one of the sides.
    for control in &mut controls {
        match control {
            Control::Button { label, icon, width, id: _, actions: _, repeat: _, hold: _ } => {
                (*label, *icon, *width) = (String::new(), None, 1);
            }
            Control::Toggle { label, icon, width, id: _, state: _, on_when: _, on: _, off: _ } => {
                (*label, *icon, *width) = (String::new(), None, 1);
            }
            Control::Slider { label, width, id: _, min: _, max: _, step: _, state: _, actions: _ } => {
                (*label, *width) = (String::new(), 1);
            }
            Control::List { label, width, items, id: _, source: _, state: _, actions: _ } => {
                (*label, *width) = (String::new(), 1);
                items.iter_mut().for_each(|item| item.label.clear());
            }
            Control::Field { label, width, id: _, actions: _ }
            | Control::Value { label, width, id: _, state: _ } => {
                (*label, *width) = (String::new(), 1);
            }
            Control::NowPlaying { width, player: _ }
            | Control::Keyboard { width }
            | Control::Label { width, text: _ }
            | Control::Touchpad { width }
            | Control::Volume { width } => *width = 1,
        }
    }
    let sorted = |list: Vec<Value>| {
        let mut list: Vec<String> = list.iter().map(Value::to_string).collect();
        list.sort();
        list
    };
    let value = |of: serde_json::Result<Value>| of.expect("a remote is plain data");
    let controls = sorted(controls.iter().map(|c| value(serde_json::to_value(c))).collect());
    let permissions = sorted(remote.permissions.iter().map(|p| value(serde_json::to_value(p))).collect());
    remote.permissions.clear();
    remote.name.clear();
    remote.description.clear();
    remote.icon = None;
    remote.translations.clear();
    if !remote.focus {
        // Then they only say when it is offered first.
        remote.apps.clear();
    }
    let rest = value(serde_json::to_value(&remote));
    format!("b1:{}", hash(format!("{rest}\n{permissions:?}\n{controls:?}").as_bytes()))
}

/// Lines with the behaviour of a remote and the hash of its text, as it came
/// with 0.1.0 and with the builds of 0.2.0 before approvals went by behaviour.
/// Complete: later programs need no lines here.
const EARLIER: &str = include_str!("earlier.txt");

static ALL: LazyLock<BTreeMap<String, Supplied>> = LazyLock::new(|| {
    let texts: &[&'static str] = include!(concat!(env!("OUT_DIR"), "/ready.rs"));
    let read = |toml: &&'static str| {
        let remote = Remote::from_toml(toml).expect("tests check every file");
        let behaviour = behaviour(&remote);
        let narrowed = NARROWED.iter().find(|(id, _)| *id == remote.id).map(|(_, before)| *before);
        let lines = EARLIER.lines().filter_map(|line| line.split_once(' '));
        let texts = lines.filter(|(b, _)| *b == behaviour || Some(*b) == narrowed).map(|(_, text)| text);
        let earlier = texts.chain(narrowed).collect();
        (remote.id.clone(), Supplied { remote, toml, behaviour, earlier })
    };
    texts.iter().map(read).filter(|(id, _)| !sys::ELSEWHERE.contains(&id.as_str())).collect()
});

pub fn find(id: &str) -> Option<&'static Supplied> {
    ALL.get(id)
}

pub fn ids() -> impl Iterator<Item = &'static str> {
    ALL.keys().map(String::as_str)
}

/// A remote for a web page. No browser tells which page it shows.
pub fn is_page(id: &str) -> bool {
    PAGES.contains(&id)
}

pub fn is_browser(app: &str) -> bool {
    app.ends_with("falkon") || find("browser").is_some_and(|r| r.remote.apps.contains(app))
}

pub fn is_extra(id: &str) -> bool {
    EXTRA.contains(&id)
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
    /// As in `XDG_SESSION_TYPE`.
    session: String,
}

impl Found {
    fn look() -> Found {
        let listed = apps::installed().into_iter().filter(|(_, app)| app.listed);
        let variable = |name| std::env::var(name).unwrap_or_default();
        Found {
            apps: listed.map(|(id, _)| id).collect(),
            desktop: variable("XDG_CURRENT_DESKTOP"),
            session: variable("XDG_SESSION_TYPE"),
        }
    }

    /// Whether an application that the remote is for is installed.
    fn has_app(&self, remote: &Remote) -> bool {
        self.apps.iter().any(|id| remote.apps.iter().any(|app| id == app || is_snap_of(id, app)))
    }

    fn is_desktop(&self, name: &str) -> bool {
        self.desktop.split(':').any(|d| d.eq_ignore_ascii_case(name))
    }

    /// What the remote needs besides its application and commands, if that is
    /// not here. A desktop that does not say its name may be any.
    fn lacks(&self, id: &str) -> Option<&'static str> {
        let elsewhere =
            |names: &[&str]| !self.desktop.is_empty() && !names.iter().any(|n| self.is_desktop(n));
        match id {
            "plasma-desktops" | "plasma-windows" => elsewhere(&["KDE"]).then_some("KDE Plasma"),
            "magnifier" | "windows" | "workspaces" => elsewhere(&["GNOME"]).then_some("GNOME"),
            "projector" => elsewhere(&["GNOME", "KDE"]).then_some("GNOME"),
            "sway" => elsewhere(&["sway"]).then_some("sway"),
            "monitor" => (!["", "x11"].contains(&self.session.as_str())).then_some("X11"),
            "minecraft" => {
                (!MINECRAFT.iter().any(|app| self.apps.contains(*app))).then_some("minecraft-launcher")
            }
            "jriver" => (!starts_on_path("mediacenter")).then_some("mediacenter"),
            "brightness" => (!has_device("/sys/class/backlight", "")).then_some("backlight"),
            "disc" => (!has_device("/sys/class/block", "sr")).then_some("optical drive"),
            // A browser, or the program of the page itself.
            id if is_page(id) => find(id).is_some_and(|r| !self.has_app(&r.remote)).then_some("browser"),
            _ => None,
        }
    }

    fn missing(&self, remote: &Remote) -> BTreeSet<String> {
        let mut names = missing_programs(remote);
        names.extend(self.lacks(&remote.id).map(str::to_string));
        names.extend(launched(remote).filter(|app| !self.apps.contains(*app)).map(str::to_string));
        let programs = PROGRAMS.iter().find(|(id, _)| *id == remote.id).map(|(_, names)| *names);
        let absent = programs.filter(|names| !names.iter().any(|name| on_path(name)));
        names.extend(absent.map(|names| names.join(" / ")));
        if programs.is_none() && !is_page(&remote.id) && !remote.apps.is_empty() && !self.has_app(remote) {
            names.extend(remote.apps.iter().min_by_key(|app| app.len()).cloned());
        }
        names
    }

    /// Whether the remote is on without anybody asking for it. Those that only
    /// repeat what a client has anyway, such as volume or power, are not.
    fn suggests(&self, remote: &Remote) -> bool {
        let has = |id| find(id).is_some_and(|r| self.has_app(&r.remote));
        let fits = match remote.id.as_str() {
            "cmus" | "youtube" => true,
            // Too many to offer all of them to everybody with a browser.
            id if is_page(id) => false,
            "slides" => !has("impress"),
            // Left out everywhere else.
            "windows-desktops" | "windows-snap" => true,
            "plasma-desktops" | "plasma-windows" => self.is_desktop("KDE"),
            "windows" | "workspaces" => self.is_desktop("GNOME"),
            "sway" => self.is_desktop("sway"),
            id => !remote.apps.is_empty() && !ON_REQUEST.contains(&id) && !is_template(id),
        };
        fits && self.missing(remote).is_empty()
    }
}

/// Applications that its buttons start.
fn launched(remote: &Remote) -> impl Iterator<Item = &str> {
    remote.controls().flat_map(Control::actions).filter_map(|action| match action {
        Action::Launch { app } => Some(app.as_str()),
        _ => None,
    })
}

fn has_device(class: &str, start: &str) -> bool {
    let mut names = std::fs::read_dir(class).into_iter().flatten().flatten().map(|e| e.file_name());
    names.any(|name| name.to_string_lossy().starts_with(start))
}

/// For programs that have their version in the name.
fn starts_on_path(start: &str) -> bool {
    let search = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&search).any(|dir| dir.to_str().is_some_and(|dir| has_device(dir, start)))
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

    /// Whether somebody turned it on, not only the program.
    pub fn is_chosen(&self, id: &str) -> bool {
        self.state.lock().unwrap().on.contains(id)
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

    /// For a file in its place that a person approved.
    pub fn unlock(&self, id: &str) -> Result<(), Failure> {
        self.change(|s| {
            s.off.remove(id);
            s.locked.remove(id);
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
        let found = Arc::new(Found { apps, ..Found::default() });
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

    const REMOTE: &str = r#"
        format = 1
        id = "demo"
        name = "Demo"
        description = "Shows"
        apps = ["some.app"]
        permissions = ["input", "http", "command"]
        http_hosts = ["example.com"]
        [[rows]]
        controls = [
          { type = "button", id = "a", label = "A", icon = "up", actions = [{ do = "keys", keys = "a" }] },
          { type = "button", id = "b", label = "B", actions = [{ do = "command", argv = ["true"] }] },
        ]
        [[rows]]
        controls = [
          { type = "label", text = "Text" },
          { type = "list", id = "l", label = "L", items = [{ value = "1", label = "One" }], actions = [
            { do = "http", method = "GET", url = "http://example.com/{value}" } ] },
          { type = "slider", id = "s", label = "S", min = 0, max = 9, actions = [
            { do = "command", argv = ["echo", "{value}"] } ] },
        ]
        [translations.cs]
        Demo = "Ukázka"
    "#;

    fn of(toml: &str) -> String {
        behaviour(&Remote::from_toml(toml).unwrap())
    }

    /// If this fails, approvals and links that people have would end.
    #[test]
    fn the_behaviour_of_a_remote_is_the_same_in_every_version() {
        assert_eq!(of(REMOTE), "b1:458d3096a7f694bedec105d2de39476da749208a7c36cb2e8a17f4f27c66c84a");
    }

    #[test]
    fn looks_are_not_behaviour() {
        for (from, to) in [
            ("name = \"Demo\"", "name = \"Better\""),
            ("Shows", "Shows more"),
            ("description = \"Shows\"", "icon = \"tv\""),
            ("some.app", "another.app"),
            ("Ukázka", "Předvedení"),
            ("label = \"A\", icon = \"up\"", "label = \"Up\", width = 3"),
            ("label = \"One\"", "label = \"First\""),
            ("{ type = \"label\", text = \"Text\" },", ""),
            (
                "        [[rows]]\n        controls = [\n          { type = \"label\"",
                "        [[rows]]\n        more = true\n        controls = [\n          { type = \"label\"",
            ),
            ("[\"input\", \"http\", \"command\"]", "[\"command\", \"input\", \"http\"]"),
        ] {
            assert!(REMOTE.contains(from), "{from}");
            assert_eq!(of(&REMOTE.replacen(from, to, 1)), of(REMOTE), "{to}");
        }
    }

    #[test]
    fn what_a_remote_does_is_behaviour() {
        for (from, to) in [
            ("id = \"demo\"", "id = \"other\""),
            ("keys = \"a\"", "keys = \"b\""),
            ("[\"true\"]", "[\"false\"]"),
            ("[\"true\"]", "[\"true\"], timeout_s = 9"),
            ("\"command\"]", "\"command\", \"power\"]"),
            ("[\"example.com\"]", "[\"example.com\", \"example.org\"]"),
            ("com/{value}", "com/?{value}"),
            ("value = \"1\"", "value = \"2\""),
            ("max = 9", "max = 10"),
            ("id = \"a\"", "id = \"c\""),
            ("label = \"A\"", "label = \"A\", repeat = true"),
            ("permissions", "focus = true\n        permissions"),
            ("{ type = \"label\", text = \"Text\" }", "{ type = \"touchpad\" }"),
        ] {
            assert!(REMOTE.contains(from), "{from}");
            assert_ne!(of(&REMOTE.replacen(from, to, 1)), of(REMOTE), "{to}");
        }
        // Where its keys go.
        let focus = REMOTE.replace("permissions", "focus = true\n        permissions");
        assert_ne!(of(&focus), of(&focus.replace("some.app", "another.app")));
    }

    #[test]
    fn earlier_texts_are_known() {
        let lines: Vec<_> = EARLIER.lines().map(|line| line.split_once(' ').unwrap()).collect();
        assert!(lines.iter().all(|(b, text)| b.len() == 67 && b.starts_with("b1:") && text.len() == 64));
        assert_eq!(lines.len(), 144, "72 remotes in 2 versions");
    }

    #[test]
    fn what_was_approved_before_it_was_narrowed_stays() {
        for (id, before) in NARROWED.into_iter().filter(|(id, _)| !sys::ELSEWHERE.contains(id)) {
            let r = find(id).unwrap();
            assert_ne!(r.behaviour, before, "{id}");
            assert!(r.earlier.contains(&before), "{id}");
            assert_eq!(r.earlier.len(), 3, "{id}: and both texts of earlier programs");
        }
    }

    #[test]
    fn pages_take_every_browser_and_are_offered_once() {
        let browsers = &find("browser").unwrap().remote.apps;
        for id in PAGES {
            let r = &find(id).unwrap().remote;
            assert!(r.focus && browsers.is_subset(&r.apps) && r.apps.iter().any(|a| is_browser(a)), "{id}");
        }
        let mut on = on(&["firefox"], "");
        on.retain(|id| !["windows-desktops", "windows-snap"].contains(id));
        assert_eq!(on, ["browser", "slides", "youtube"]);
        assert!(EXTRA.iter().all(|id| find(id).is_some() || sys::ELSEWHERE.contains(id)));
    }

    fn on(apps: &[&str], desktop: &str) -> Vec<&'static str> {
        let apps = apps.iter().map(|a| a.to_string()).collect();
        let found = Found { apps, desktop: desktop.into(), ..Found::default() };
        // Depends on the programs of the computer that runs the test.
        let on = ALL.values().filter(|r| r.remote.id != "cmus" && found.suggests(&r.remote));
        on.map(|r| r.remote.id.as_str()).collect()
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn installed_applications_bring_their_remotes() {
        assert_eq!(on(&[], ""), ["slides"]);
        assert_eq!(on(&["vlc", "some.other"], ""), ["slides", "vlc"]);
        // One for each application, and none where it is not enough to have it.
        let many = ["firefox_firefox", "libreoffice-impress", "org.kde.okular", "discord", "kodi"];
        assert_eq!(on(&many, ""), ["browser", "impress", "kodi", "okular", "youtube"]);
        assert_eq!(on(&["org.libreoffice.LibreOffice"], ""), ["impress", "writer"]);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn each_desktop_brings_its_own() {
        assert_eq!(on(&[], "KDE"), ["plasma-desktops", "plasma-windows", "slides"]);
        assert_eq!(on(&[], "ubuntu:GNOME"), ["slides", "windows", "workspaces"]);
        assert!(!on(&[], "GNOME-Flashback").contains(&"windows"));
    }

    #[test]
    #[cfg(target_os = "linux")]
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
    #[cfg(target_os = "linux")]
    fn nothing_that_cannot_work_here_looks_usable() {
        // Without anything special, on any desktop.
        const ANYWHERE: [&str; 8] =
            ["digits", "function-keys", "music", "power", "slides", "touchpad", "video", "volume"];
        // Those with commands and these depend on the computer that runs the test.
        const HERE: [&str; 5] = ["cmus", "feh", "jriver", "mpd", "brightness"];
        let none = Found { apps: BTreeSet::new(), desktop: "Other".into(), session: "wayland".into() };
        for (id, r) in ALL.iter().filter(|(id, _)| !is_template(id) && !HERE.contains(&id.as_str())) {
            let known = r.remote.commands().next().is_some() && id != "monitor" && id != "sway";
            let usable = none.missing(&r.remote).is_empty();
            assert_eq!(
                usable && !known,
                ANYWHERE.contains(&id.as_str()),
                "{id}: say what it needs in lacks()"
            );
        }
        let left = |desktop: &str, apps: &[&str]| -> Vec<&str> {
            let apps = apps.iter().map(|a| a.to_string()).collect();
            let found = Found { apps, desktop: desktop.into(), session: "wayland".into() };
            let usable = ALL.iter().filter(|(_, r)| r.remote.commands().next().is_none());
            let usable =
                usable.filter(|(id, r)| !HERE.contains(&id.as_str()) && found.missing(&r.remote).is_empty());
            usable
                .map(|(id, _)| id.as_str())
                .filter(|id| !ANYWHERE.contains(id) && !is_template(id))
                .collect()
        };
        assert_eq!(left("KDE", &[]), ["plasma-desktops", "plasma-windows", "projector"]);
        assert_eq!(
            left("ubuntu:GNOME", &["vlc"]),
            ["magnifier", "projector", "vlc", "windows", "workspaces"]
        );
        assert_eq!(
            left("KDE", &["org.kde.dolphin", "org.kde.konsole"])[..3],
            ["files", "kde-launcher", "konsole"]
        );
        for browser in
            ["firefox", "librewolf", "com.vivaldi.Vivaldi", "zen", "org.kde.falkon", "chromium_chromium"]
        {
            assert!(left("XFCE", &[browser]).contains(&"youtube"), "{browser}");
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn tells_what_is_missing() {
        let missing = |id: &str, app: &str| {
            Found { apps: [app.to_string()].into(), ..Found::default() }.missing(&find(id).unwrap().remote)
        };
        assert!(missing("vlc", "org.videolan.VLC").is_empty() && missing("slides", "").is_empty());
        assert_eq!(missing("vlc", "mpv"), ["vlc".to_string()].into());
        for id in ["calibre-ebook-viewer", "com.calibre_ebook.calibre"] {
            assert!(missing("calibre", id).is_empty(), "{id}");
        }
    }

    #[test]
    #[cfg(windows)]
    fn windows_gets_what_works_there() {
        assert_eq!(on(&[], ""), ["slides", "windows-desktops", "windows-snap"]);
        assert_eq!(on(&["vlc"], "")[1..], ["vlc-windows", "windows-desktops", "windows-snap"]);
        assert!(sys::ELSEWHERE.iter().all(|id| find(id).is_none()));
        let missing = |id: &str| Found::default().missing(&find(id).unwrap().remote);
        assert_eq!(missing("vlc-windows"), ["vlc".to_string()].into());
        assert!(missing("slides").is_empty() && missing("windows-snap").is_empty());
    }
}
