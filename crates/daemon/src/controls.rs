//! Controls of remotes that take a value or show one.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream::{BoxStream, pending};
use remoteanything_protocol::message::{Permission, Player};
use remoteanything_protocol::remote::{Control, Item, PlayerField, RemoteState, Source, Value};
use tokio::sync::broadcast;
use tokio::time::Instant;

use crate::app::{App, Caller, missing, not_approved};
use crate::error::Failure;
use crate::media::{Target, select};
use crate::remotes::Loaded;
use crate::{audio, brightness, http, process};

/// Longest time for reading one source.
const TIME: Duration = Duration::from_secs(5);
/// Shortest time between two reports, and between two readings after actions.
const PACE: Duration = Duration::from_millis(300);
/// How often to look at what does not report changes by itself.
const SLOW: Duration = Duration::from_secs(10);
const MAX_ANSWER: usize = 1024 * 1024;
const MAX_ITEMS: usize = 200;
/// Longer texts are cut, longer items left out.
const MAX_TEXT: usize = 1000;
/// Everything together has to fit into one message.
const MAX_STATE: usize = 1000 * 1024;
const MAX_KNOWN: usize = 200;

/// Items of a list, by the hash of the remote and the ID of the control.
type Known = HashMap<(String, String), Vec<Item>>;

pub struct Controls {
    /// Last read items of lists with a source.
    known: Mutex<Known>,
    /// Remotes whose actions have just run.
    ran: broadcast::Sender<String>,
}

impl Default for Controls {
    fn default() -> Controls {
        Controls { known: Mutex::default(), ran: broadcast::channel(16).0 }
    }
}

impl Controls {
    /// What the remote shows may be different now.
    pub fn ran(&self, remote: &str) {
        let _ = self.ran.send(remote.to_string());
    }

    fn remember(&self, hash: &str, control: &str, items: &[Item]) {
        let mut known = self.known.lock().unwrap();
        let key = (hash.to_string(), control.to_string());
        if known.len() >= MAX_KNOWN && !known.contains_key(&key) {
            known.clear();
        }
        known.insert(key, items.to_vec());
    }
}

/// What a source is read for.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    State,
    Items,
}

/// One source with all controls that show it.
struct Reading {
    source: Source,
    uses: Vec<(Control, Use)>,
    read: Option<Instant>,
    due: Instant,
}

fn readings(controls: impl Iterator<Item = Control>) -> Vec<Reading> {
    let mut all: Vec<Reading> = Vec::new();
    for control in controls {
        let (state, items) = match &control {
            Control::Toggle { state, .. } | Control::Slider { state, .. } => (state.clone(), None),
            Control::List { source, state, .. } => (state.clone(), source.clone()),
            Control::Value { state, .. } => (Some(state.clone()), None),
            _ => continue,
        };
        for (source, what) in [(items, Use::Items), (state, Use::State)] {
            let Some(source) = source else { continue };
            match all.iter_mut().find(|r| r.source == source) {
                Some(same) => same.uses.push((control.clone(), what)),
                None => all.push(Reading {
                    source,
                    uses: vec![(control.clone(), what)],
                    read: None,
                    due: Instant::now(),
                }),
            }
        }
    }
    all
}

/// The time between two readings, or `None` if changes are reported.
fn every(source: &Source) -> Option<Duration> {
    match source {
        Source::Command { every_s, .. } | Source::Script { every_s, .. } | Source::Http { every_s, .. } => {
            Some(Duration::from_secs((*every_s).into()))
        }
        _ => None,
    }
}

/// The text of a source as this control shows it.
fn shown(control: &Control, text: &str) -> Result<Value, &'static str> {
    let text = text.trim();
    Ok(match control {
        Control::Toggle { on_when: Some(on), .. } => Value::Bool(text == on),
        Control::Toggle { .. } => {
            Value::Bool(["true", "on", "yes", "1"].iter().any(|on| text.eq_ignore_ascii_case(on)))
        }
        Control::Slider { .. } => {
            let number = text.parse::<f64>().ok().filter(|n| n.is_finite());
            Value::Number(number.ok_or("this is not a number")?)
        }
        _ => Value::Text(text.chars().filter(|c| !c.is_control() || *c == '\n').take(MAX_TEXT).collect()),
    })
}

fn items(text: &str) -> Vec<Item> {
    let lines = text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty());
    let item = |line: &str| {
        let (value, label) = line.split_once('\t').unwrap_or((line, line));
        Item { value: value.into(), label: label.trim().into() }
    };
    let fits = |i: &Item| {
        !i.value.is_empty()
            && !i.value.contains(char::is_control)
            && i.value.chars().count().max(i.label.chars().count()) <= MAX_TEXT
    };
    lines.map(item).filter(fits).take(MAX_ITEMS).collect()
}

fn field(player: &Player, field: PlayerField) -> Option<String> {
    let text = |v: serde_json::Value| v.as_str().map(str::to_string);
    match field {
        PlayerField::Status => Some(player.status.clone()),
        PlayerField::Title => player.title.clone(),
        PlayerField::Artist => Some(player.artists.join(", ")).filter(|a| !a.is_empty()),
        PlayerField::Album => player.album.clone(),
        PlayerField::Shuffle => player.shuffle.map(|on| on.to_string()),
        PlayerField::Repeat => player.repeat.and_then(|r| text(serde_json::to_value(r).ok()?)),
        PlayerField::Volume => player.volume.map(|v| v.to_string()),
    }
}

/// The part of an answer that the pointer names.
fn part(text: &str, pointer: Option<&str>) -> Result<String, Failure> {
    let Some(pointer) = pointer else { return Ok(text.to_string()) };
    let json: serde_json::Value = serde_json::from_str(text).map_err(Failure::failed)?;
    match json.pointer(pointer) {
        Some(serde_json::Value::String(s)) => Ok(s.clone()),
        Some(serde_json::Value::Null) | None => Err(Failure::not_found("the answer has no such value")),
        Some(other) => Ok(other.to_string()),
    }
}

/// Why something is not shown, without what only the computer should know,
/// such as a command and what it printed.
fn reason(source: &Source) -> &'static str {
    match source {
        Source::Command { .. } | Source::Script { .. } => "the command failed",
        Source::Http { .. } => "the server did not answer as expected",
        Source::Player { .. } => "no player tells this",
        Source::Volume | Source::Muted => "the volume is not known",
        Source::Brightness => "the brightness is not known",
    }
}

fn may(caller: &Caller, loaded: &Loaded) -> Result<(), Failure> {
    // Assistants have no device, and nobody asked them for permissions.
    if !loaded.approved || loaded.unreviewed && caller.device.is_empty() {
        return Err(not_approved(&loaded.remote.id));
    }
    let windows = loaded.unreviewed && loaded.remote.focus;
    if windows && !caller.permissions.contains(&Permission::Windows) {
        return Err(missing(Permission::Windows));
    }
    match loaded.remote.permissions.difference(&caller.permissions).next() {
        Some(p) => Err(missing(*p)),
        None => Ok(()),
    }
}

/// A control that may be used.
pub struct Usable {
    pub control: Control,
    /// The applications that its keys are meant for, if they are.
    pub apps: Option<BTreeSet<String>>,
    /// For a remote that nobody approved, its hash.
    pub unreviewed: Option<String>,
}

impl App {
    /// Finds a control and checks everything: approval, permissions, the value.
    pub async fn control(
        &self,
        caller: &Caller,
        remote: &str,
        control: &str,
        value: Option<&Value>,
    ) -> Result<Usable, Failure> {
        let loaded = self.remotes.get(remote)?;
        may(caller, &loaded)?;
        let found = loaded.remote.controls().find(|c| c.id() == Some(control));
        let missing = || Failure::not_found(format!("remote {remote:?} has no control {control:?}"));
        let found = found.ok_or_else(missing)?;
        let items = match found {
            Control::List { source: Some(source), .. } => {
                let key = (loaded.hash.clone(), control.to_string());
                let known = self.controls.known.lock().unwrap().get(&key).cloned();
                match known {
                    Some(items) => items,
                    None => {
                        let read = self.read(source).await;
                        let read = items(&read.map_err(|_| Failure::failed(reason(source)))?);
                        self.controls.remember(&loaded.hash, control, &read);
                        read
                    }
                }
            }
            _ => Vec::new(),
        };
        found.accepts(value, &items).map_err(Failure::bad_request)?;
        let apps = loaded.remote.focus.then(|| loaded.remote.apps.clone());
        Ok(Usable { control: found.clone(), apps, unreviewed: loaded.unreviewed.then_some(loaded.hash) })
    }

    /// Brings the window of a remote with `focus` in front.
    pub async fn aim_remote(&self, caller: &Caller, remote: &str) -> Result<(), Failure> {
        let loaded = self.remotes.get(remote)?;
        may(caller, &loaded)?;
        if loaded.remote.focus {
            self.aim(&loaded.remote.apps).await?;
        }
        Ok(())
    }

    async fn read(&self, source: &Source) -> Result<String, Failure> {
        let work = async {
            Ok(match source {
                Source::Command { argv, .. } => {
                    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
                    process::run(&argv, TIME).await?
                }
                Source::Script { interpreter, source, .. } => {
                    process::run(&[interpreter.program(), "-c", source], TIME).await?
                }
                Source::Http { url, headers, pointer, .. } => {
                    let request = http::request("GET", url, headers, String::new())?;
                    part(&http::send(request, TIME, MAX_ANSWER).await?, pointer.as_deref())?
                }
                Source::Player { field: wanted, player } => {
                    let players = self.media.players().await?;
                    let id = select(players.clone(), player.as_deref().map(Target::App))?;
                    let player = players.iter().find(|p| p.id == id);
                    let value = player.and_then(|p| field(p, *wanted));
                    value.ok_or_else(|| Failure::not_found("the player does not tell this"))?
                }
                Source::Volume => audio::get().await?.level.to_string(),
                Source::Muted => audio::get().await?.muted.to_string(),
                Source::Brightness => brightness::get().await?.to_string(),
            })
        };
        let late = |_| Failure::failed("reading took too long");
        tokio::time::timeout(TIME, work).await.map_err(late)?
    }

    /// Checks whether this caller may watch the remote, and notes that in the log.
    pub fn may_show(&self, caller: &Caller, remote: &str) -> Result<Loaded, Failure> {
        let result = self.remotes.get(remote).and_then(|l| may(caller, &l).map(|()| l));
        let outcome = result.as_ref().map(|_| String::new()).map_err(Clone::clone);
        let target = format!("{remote} (shown)").chars().take(140).collect();
        self.record(caller, target, std::time::Instant::now(), &outcome);
        result
    }

    /// Reads and reports what a remote shows, until it is changed or no longer
    /// approved.
    pub async fn show(&self, loaded: Loaded, mut report: impl FnMut(RemoteState)) {
        let id = &loaded.remote.id;
        let mut all = readings(loaded.remote.controls().cloned());
        let mut ran = self.controls.ran.subscribe();
        let uses = |f: fn(&Source) -> bool| all.iter().any(|r| f(&r.source));
        let mut players: BoxStream<'_, ()> = match self.media.changes().await {
            Ok(changes) if uses(|s| matches!(s, Source::Player { .. })) => changes.map(|_| ()).boxed(),
            _ => pending().boxed(),
        };
        let is_volume = |s: &Source| matches!(s, Source::Volume | Source::Muted);
        let mut sounds = uses(is_volume).then(|| self.sounds.watch());
        let mut screen: BoxStream<'_, ()> = match brightness::changes().await {
            Some(changes) if uses(|s| *s == Source::Brightness) => changes.boxed(),
            _ => pending().boxed(),
        };
        let mut state = RemoteState { remote: id.clone(), ..Default::default() };
        // Also reported if there is nothing to read.
        report(state.clone());
        loop {
            for r in all.iter_mut().filter(|r| r.due <= Instant::now()) {
                // Nothing runs that has not been approved in this very form.
                if !self.remotes.get(id).is_ok_and(|now| now.approved && now.hash == loaded.hash) {
                    let ids = loaded.remote.controls().filter(|c| c.sources().next().is_some());
                    let errors = ids.filter_map(|c| Some((c.id()?.to_string(), "not approved".to_string())));
                    let errors = errors.collect();
                    return report(RemoteState { remote: id.clone(), errors, ..Default::default() });
                }
                let answer = self.read(&r.source).await;
                r.read = Some(Instant::now());
                r.due = Instant::now() + every(&r.source).unwrap_or(SLOW);
                let old = state.clone();
                update(&mut state, r, answer);
                for (control, _) in r.uses.iter().filter(|u| u.1 == Use::Items) {
                    let control = control.id().unwrap_or_default();
                    if let Some(items) = state.items.get(control) {
                        self.controls.remember(&loaded.hash, control, items);
                    }
                }
                if state != old {
                    report(state.clone());
                }
            }
            tokio::time::sleep(PACE).await;
            let Some(next) = all.iter().map(|r| r.due).min() else { return };
            let sound = async {
                match &mut sounds {
                    Some(sounds) => sounds.changed().await.is_ok(),
                    None => std::future::pending().await,
                }
            };
            let changed: Box<dyn Fn(&Source) -> bool + Send> = tokio::select! {
                () = tokio::time::sleep_until(next) => continue,
                remote = ran.recv() => match remote {
                    Ok(remote) if remote != *id => continue,
                    _ => Box::new(|_| true),
                },
                Some(()) = players.next() => Box::new(|s| matches!(s, Source::Player { .. })),
                Some(()) = screen.next() => Box::new(|s| *s == Source::Brightness),
                true = sound => Box::new(is_volume),
            };
            for r in all.iter_mut().filter(|r| changed(&r.source)) {
                r.due = r.read.map_or(r.due, |last| last + PACE);
            }
        }
    }
}

fn update(state: &mut RemoteState, reading: &Reading, answer: Result<String, Failure>) {
    let answer = answer.map_err(|e| {
        tracing::debug!("{}: {e}", state.remote);
        reason(&reading.source)
    });
    let mut broken = BTreeSet::new();
    for (control, what) in &reading.uses {
        let id = control.id().unwrap_or_default().to_string();
        let error = match (&answer, what) {
            (Ok(text), Use::Items) => {
                state.items.insert(id.clone(), items(text));
                None
            }
            (Ok(text), Use::State) => match shown(control, text) {
                Ok(value) => {
                    state.values.insert(id.clone(), value);
                    None
                }
                Err(e) => Some(e),
            },
            (Err(e), _) => Some(*e),
        };
        if let Some(e) = error {
            // An old value would look like a true one. Old items still help.
            if *what == Use::State {
                state.values.remove(&id);
            }
            state.errors.insert(id.clone(), e.into());
            broken.insert(id);
        } else if !broken.contains(&id) {
            state.errors.remove(&id);
        }
    }
    if serde_json::to_string(&state).map_or(0, |json| json.len()) > MAX_STATE {
        for (control, _) in &reading.uses {
            let id = control.id().unwrap_or_default();
            state.values.remove(id);
            state.items.remove(id);
            state.errors.insert(id.into(), "this is too much to show".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use remoteanything_protocol::remote::Remote;

    use super::*;

    fn control(text: &str) -> Control {
        let toml = format!(
            "format = 1\nid = \"a\"\nname = \"A\"\npermissions = [\"command\", \"audio\"]\n[[rows]]\ncontrols = [{text}]"
        );
        Remote::from_toml(&toml).unwrap().rows.remove(0).controls.remove(0)
    }

    #[test]
    fn values_as_controls_show_them() {
        let wait = r#"[{ do = "wait", ms = 1 }]"#;
        let toggle = |more: &str| {
            control(&format!(
                r#"{{ type = "toggle", id = "t", label = "T", on = {wait}, off = {wait}{more} }}"#
            ))
        };
        for (text, on) in [("on\n", true), (" True ", true), ("1", true), ("off", false), ("", false)] {
            assert_eq!(shown(&toggle(""), text), Ok(Value::Bool(on)), "{text:?}");
        }
        assert_eq!(shown(&toggle(r#", on_when = "locked""#), "locked\n"), Ok(Value::Bool(true)));
        assert_eq!(shown(&toggle(r#", on_when = "locked""#), "on"), Ok(Value::Bool(false)));
        let slider = control(&format!(
            r#"{{ type = "slider", id = "s", label = "S", min = 0, max = 9, actions = {wait} }}"#
        ));
        assert_eq!(shown(&slider, "4.5\n"), Ok(Value::Number(4.5)));
        assert!(shown(&slider, "NaN").is_err() && shown(&slider, "x").is_err());
        let value = control(r#"{ type = "value", id = "v", state = { from = "volume" } }"#);
        assert_eq!(shown(&value, " a\u{1b}b\nc "), Ok(Value::Text("ab\nc".into())));
    }

    #[test]
    fn items_of_a_list() {
        let read = items("a\n\nb\tBee\r\n\tno value\nc d\n");
        let read: Vec<_> = read.iter().map(|i| (i.value.as_str(), i.label.as_str())).collect();
        assert_eq!(read, [("a", "a"), ("b", "Bee"), ("c d", "c d")]);
        assert_eq!(items(&"x\n".repeat(500)).len(), MAX_ITEMS);
    }

    #[test]
    fn parts_of_an_answer() {
        let json = r#"{"state": {"on": true, "name": "x", "none": null}}"#;
        assert_eq!(part(json, Some("/state/on")).unwrap(), "true");
        assert_eq!(part(json, Some("/state/name")).unwrap(), "x");
        assert!(part(json, Some("/state/none")).is_err() && part("<html>", Some("/a")).is_err());
        assert_eq!(part("plain", None).unwrap(), "plain");
    }
}
