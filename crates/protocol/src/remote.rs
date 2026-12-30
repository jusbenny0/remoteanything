//! Definition of a remote: a text file with a layout, actions and the
//! permissions those actions need. See `docs/REMOTES.md`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::keys;
use crate::message::{MediaCommand, Permission, PowerAction, VolumeChange};

pub const FORMAT_VERSION: u32 = 1;
const MAX_CONTROLS: usize = 200;
const MAX_STEPS: usize = 50;
const MAX_WAIT_MS: u64 = 10_000;
const MIN_EVERY_S: u16 = 2;
const MAX_ITEMS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Remote {
    /// Version of this format, currently 1.
    pub format: u32,
    /// Lowercase letters, digits and dashes; also the file name.
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Icon name; a client without that icon shows the first letters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Applications it is made for, as desktop file IDs without the ending or
    /// window classes. It is offered first while one of them is in use.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub apps: BTreeSet<String>,
    /// Everything the actions below need. Undeclared use is an error.
    #[serde(default)]
    pub permissions: BTreeSet<Permission>,
    /// Hosts the `http` actions may contact.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub http_hosts: BTreeSet<String>,
    /// Rows from top to bottom, controls from left to right.
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// Reveal this row only when the user expands the remote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    pub controls: Vec<Control>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Control {
    Button {
        id: String,
        label: String,
        /// Icon name; a client without that icon shows the label.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
        /// Relative width within the row.
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
        /// Steps performed in order; the first failure stops the rest.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        actions: Vec<Action>,
        /// Holding the button presses it again and again.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        repeat: bool,
        /// Instead of actions: a key that is down as long as the button is.
        /// The client sends `key.event`. Needs `input`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hold: Option<String>,
    },
    /// A switch.
    Toggle {
        id: String,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
        /// Shows whether it is on; without it nobody knows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<Source>,
        /// The text of `state` that means on, else `true`, `on`, `yes` or `1`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_when: Option<String>,
        on: Vec<Action>,
        off: Vec<Action>,
    },
    /// The actions get the chosen number as `{value}`.
    Slider {
        id: String,
        label: String,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
        min: f64,
        max: f64,
        #[serde(default = "one_step")]
        step: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<Source>,
        actions: Vec<Action>,
    },
    /// The actions get the `value` of the chosen item as `{value}`.
    List {
        id: String,
        label: String,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
        /// Either these, or `source`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        items: Vec<Item>,
        /// One item per line, `value` or `value<Tab>label`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<Source>,
        /// Which item is chosen now.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<Source>,
        actions: Vec<Action>,
    },
    /// The actions get the written text as `{value}`.
    Field {
        id: String,
        label: String,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
        actions: Vec<Action>,
    },
    /// Text from the computer.
    Value {
        id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
        state: Source,
    },
    /// Picture, title and position of a player. Needs `media`.
    NowPlaying {
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
        /// Beginning of the player's ID, such as `vlc`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
    },
    /// Opens the keyboard. Needs `input`.
    Keyboard {
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
    },
    Label {
        text: String,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
    },
    /// Touch surface; the client sends pointer messages. Needs `input`.
    Touchpad {
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
    },
    /// Volume slider; the client sends volume messages. Needs `audio`.
    Volume {
        #[serde(default = "one", skip_serializing_if = "is_one")]
        width: u8,
    },
}

fn one() -> u8 {
    1
}

fn one_step() -> f64 {
    1.0
}

fn is_one(v: &u8) -> bool {
    *v == 1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// Press a key combination, for example `ctrl+l`.
    Keys {
        keys: String,
    },
    /// Type text into the focused window.
    Text {
        text: String,
    },
    Media {
        command: MediaCommand,
        /// Beginning of the player's ID, such as `vlc`; else the one in use.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
    },
    /// Relative MPRIS seek, in milliseconds.
    MediaSeek {
        offset_ms: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
    },
    /// Bring a window of an application to the front, or start it.
    Focus {
        app: String,
    },
    Volume {
        set: VolumeChange,
    },
    Power {
        action: PowerAction,
    },
    /// Start an installed application by its desktop file ID.
    Launch {
        app: String,
    },
    /// Run a program directly, without a shell.
    Command {
        argv: Vec<String>,
        #[serde(default = "default_timeout")]
        timeout_s: u16,
    },
    /// Run an inline script.
    Script {
        interpreter: Interpreter,
        source: String,
        #[serde(default = "default_timeout")]
        timeout_s: u16,
    },
    Http {
        method: HttpMethod,
        url: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        headers: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
    },
    Wait {
        ms: u64,
    },
}

/// One line of a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub value: String,
    pub label: String,
}

/// Where a shown value comes from. Read only while a client shows the remote,
/// `every_s` seconds apart. Commands print the value; space around it is cut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "from", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    Command {
        argv: Vec<String>,
        #[serde(default = "default_every")]
        every_s: u16,
    },
    Script {
        interpreter: Interpreter,
        source: String,
        #[serde(default = "default_every")]
        every_s: u16,
    },
    Http {
        url: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        headers: BTreeMap<String, String>,
        /// JSON pointer into the answer, such as `/state/on`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pointer: Option<String>,
        #[serde(default = "default_every")]
        every_s: u16,
    },
    /// Reported at once when it changes.
    Player {
        field: PlayerField,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
    },
    /// 0 to 1.
    Volume,
    Muted,
    /// 0 to 1.
    Brightness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PlayerField {
    /// `playing`, `paused` or `stopped`.
    Status,
    Title,
    Artist,
    Album,
    Shuffle,
    /// `off`, `track` or `all`.
    Repeat,
    Volume,
}

/// What a person chose or wrote, and what is shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Text(String),
}

/// What the controls of a watched remote show. Reported completely each time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RemoteState {
    pub remote: String,
    /// By control ID. Controls without a known value are left out.
    pub values: BTreeMap<String, Value>,
    /// Items of lists with a `source`, by control ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub items: BTreeMap<String, Vec<Item>>,
    /// Why a value is not known, by control ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub errors: BTreeMap<String, String>,
}

fn default_every() -> u16 {
    5
}

fn default_timeout() -> u16 {
    30
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Interpreter {
    Sh,
    Bash,
    Python3,
}

impl Interpreter {
    pub fn program(self) -> &'static str {
        match self {
            Interpreter::Sh => "sh",
            Interpreter::Bash => "bash",
            Interpreter::Python3 => "python3",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl HttpMethod {
    pub fn name(self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
        }
    }
}

/// One line of the list of remotes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RemoteSummary {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub apps: BTreeSet<String>,
    pub permissions: BTreeSet<Permission>,
    /// False until a person approves this exact content on the computer.
    pub approved: bool,
    /// Bare command names not found on the agent's PATH for an approved remote.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub missing_programs: BTreeSet<String>,
}

impl Action {
    pub fn permission(&self) -> Option<Permission> {
        Some(match self {
            Action::Keys { .. } | Action::Text { .. } => Permission::Input,
            Action::Media { .. } | Action::MediaSeek { .. } => Permission::Media,
            Action::Volume { .. } => Permission::Audio,
            Action::Power { .. } => Permission::Power,
            Action::Launch { .. } => Permission::Launch,
            Action::Focus { .. } => Permission::Windows,
            Action::Command { .. } | Action::Script { .. } => Permission::Command,
            Action::Http { .. } => Permission::Http,
            Action::Wait { .. } => return None,
        })
    }

    fn validate(&self, hosts: &BTreeSet<String>) -> Result<(), String> {
        match self {
            Action::Keys { keys } => keys::parse_combo(keys).map(|_| ()),
            Action::Text { text } if text.chars().count() > crate::MAX_TEXT_CHARS => {
                Err("text is too long".into())
            }
            Action::MediaSeek { offset_ms, .. }
                if *offset_ms == 0 || offset_ms.checked_mul(1000).is_none() =>
            {
                Err("offset_ms must be nonzero and fit in MPRIS microseconds".into())
            }
            Action::Media { player: Some(id), .. } | Action::MediaSeek { player: Some(id), .. }
                if id.trim().is_empty() =>
            {
                Err("empty player ID".into())
            }
            Action::Volume { set } => set.validate(),
            Action::Launch { app } | Action::Focus { app } => app_id(app),
            Action::Command { argv, .. } if argv.first().is_none_or(|a| a.is_empty()) => {
                Err("command has no program".into())
            }
            Action::Command { timeout_s, .. } | Action::Script { timeout_s, .. }
                if !(1..=600).contains(timeout_s) =>
            {
                Err("timeout_s must be between 1 and 600".into())
            }
            Action::Http { url, .. } => declared(url, hosts),
            Action::Wait { ms } if *ms > MAX_WAIT_MS => Err(format!("wait is limited to {MAX_WAIT_MS} ms")),
            _ => Ok(()),
        }
    }
}

impl Source {
    pub fn permission(&self) -> Permission {
        match self {
            Source::Command { .. } | Source::Script { .. } => Permission::Command,
            Source::Http { .. } => Permission::Http,
            Source::Player { .. } => Permission::Media,
            Source::Volume | Source::Muted => Permission::Audio,
            Source::Brightness => Permission::Power,
        }
    }

    fn validate(&self, hosts: &BTreeSet<String>) -> Result<(), String> {
        match self {
            Source::Command { argv, .. } if argv.first().is_none_or(|a| a.is_empty()) => {
                return Err("command has no program".into());
            }
            Source::Http { url, .. } => declared(url, hosts)?,
            _ => {}
        }
        match self {
            Source::Command { every_s, .. }
            | Source::Script { every_s, .. }
            | Source::Http { every_s, .. }
                if !(MIN_EVERY_S..=3600).contains(every_s) =>
            {
                Err(format!("every_s must be between {MIN_EVERY_S} and 3600"))
            }
            _ => Ok(()),
        }
    }
}

fn app_id(app: &str) -> Result<(), String> {
    let ok = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if app.is_empty() || app.starts_with('-') || !app.chars().all(ok) {
        return Err(format!("{app:?} is not a desktop file ID"));
    }
    Ok(())
}

fn declared(url: &str, hosts: &BTreeSet<String>) -> Result<(), String> {
    let host = url_host(url)?;
    if hosts.contains(&host) { Ok(()) } else { Err(format!("host {host:?} is not listed in http_hosts")) }
}

/// Host of an http(s) URL. Refuses anything that parsers could read differently.
fn url_host(url: &str) -> Result<String, String> {
    let bad = || format!("{url:?} is not a plain http or https address");
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")).ok_or_else(bad)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') || authority.contains('@') {
        return Err(bad());
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(v6) => {
            let (h, tail) = v6.split_once(']').ok_or_else(bad)?;
            (h, tail.strip_prefix(':').or(tail.is_empty().then_some("80")).ok_or_else(bad)?)
        }
        None => authority.split_once(':').unwrap_or((authority, "80")),
    };
    let ok = |c: char| c.is_ascii_alphanumeric() || ".-:_".contains(c);
    if host.is_empty() || !host.chars().all(ok) || port.parse::<u16>().is_err() {
        return Err(bad());
    }
    Ok(host.to_ascii_lowercase())
}

pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

impl Remote {
    pub fn from_toml(text: &str) -> Result<Remote, String> {
        let remote: Remote = toml::from_str(text).map_err(|e| e.to_string())?;
        remote.validate()?;
        Ok(remote)
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn controls(&self) -> impl Iterator<Item = &Control> {
        self.rows.iter().flat_map(|r| &r.controls)
    }

    /// Actions of a button. Other controls need a value as well.
    pub fn actions_of(&self, control: &str) -> Option<&[Action]> {
        self.controls().find_map(|c| match c {
            Control::Button { id, actions, .. } if id == control => Some(actions.as_slice()),
            _ => None,
        })
    }

    /// Everything it may run as a program, for the approval.
    pub fn commands(&self) -> impl Iterator<Item = &[String]> {
        let actions = self.controls().flat_map(Control::actions).filter_map(|a| match a {
            Action::Command { argv, .. } => Some(argv.as_slice()),
            _ => None,
        });
        let sources = self.controls().flat_map(Control::sources).filter_map(|s| match s {
            Source::Command { argv, .. } => Some(argv.as_slice()),
            _ => None,
        });
        actions.chain(sources)
    }

    pub fn summary(&self, approved: bool) -> RemoteSummary {
        RemoteSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            icon: self.icon.clone(),
            apps: self.apps.clone(),
            permissions: self.permissions.clone(),
            approved,
            missing_programs: BTreeSet::new(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT_VERSION {
            return Err(format!("format {} is not supported, expected {FORMAT_VERSION}", self.format));
        }
        if !valid_id(&self.id) {
            return Err(format!("id {:?} must consist of lowercase letters, digits and dashes", self.id));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 80 {
            return Err("name must have 1 to 80 characters".into());
        }
        if !(1..=MAX_CONTROLS).contains(&self.controls().count()) {
            return Err(format!("a remote needs 1 to {MAX_CONTROLS} controls"));
        }
        if !self.rows.iter().any(|row| !row.more && !row.controls.is_empty()) {
            return Err("a remote needs a visible row".into());
        }
        self.apps.iter().try_for_each(|app| app_id(app))?;
        let mut seen = BTreeSet::new();
        for control in self.controls() {
            let name = control.name();
            if let Some(id) = control.id()
                && (!valid_id(id) || !seen.insert(id))
            {
                return Err(format!("id {id:?} is invalid or used twice"));
            }
            control.validate(&self.http_hosts).map_err(|e| format!("{name}: {e}"))?;
            if let Some(p) = control.permissions().iter().find(|p| !self.permissions.contains(p)) {
                return Err(format!("{name} uses {:?} but the remote does not declare it", p.name()));
            }
        }
        Ok(())
    }
}

impl Control {
    pub fn id(&self) -> Option<&str> {
        match self {
            Control::Button { id, .. }
            | Control::Toggle { id, .. }
            | Control::Slider { id, .. }
            | Control::List { id, .. }
            | Control::Field { id, .. }
            | Control::Value { id, .. } => Some(id),
            _ => None,
        }
    }

    /// For error messages.
    fn name(&self) -> String {
        match self {
            Control::Label { .. } => "label".into(),
            Control::Touchpad { .. } => "touchpad".into(),
            Control::Volume { .. } => "volume".into(),
            Control::NowPlaying { .. } => "now_playing".into(),
            Control::Keyboard { .. } => "keyboard".into(),
            other => format!("control {:?}", other.id().unwrap_or_default()),
        }
    }

    fn width(&self) -> u8 {
        match self {
            Control::Button { width, .. }
            | Control::Toggle { width, .. }
            | Control::Slider { width, .. }
            | Control::List { width, .. }
            | Control::Field { width, .. }
            | Control::Value { width, .. }
            | Control::NowPlaying { width, .. }
            | Control::Keyboard { width }
            | Control::Label { width, .. }
            | Control::Touchpad { width }
            | Control::Volume { width } => *width,
        }
    }

    /// All actions it may perform.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        let (first, second): (&[Action], &[Action]) = match self {
            Control::Button { actions, .. }
            | Control::Slider { actions, .. }
            | Control::List { actions, .. }
            | Control::Field { actions, .. } => (actions, &[]),
            Control::Toggle { on, off, .. } => (on, off),
            _ => (&[], &[]),
        };
        first.iter().chain(second)
    }

    /// Everything that is read for it.
    pub fn sources(&self) -> impl Iterator<Item = &Source> {
        let (first, second) = match self {
            Control::Toggle { state, .. } | Control::Slider { state, .. } => (state.as_ref(), None),
            Control::List { source, state, .. } => (source.as_ref(), state.as_ref()),
            Control::Value { state, .. } => (Some(state), None),
            _ => (None, None),
        };
        first.into_iter().chain(second)
    }

    pub fn permissions(&self) -> BTreeSet<Permission> {
        let own = match self {
            Control::Touchpad { .. } | Control::Keyboard { .. } => Some(Permission::Input),
            Control::Button { hold: Some(_), .. } => Some(Permission::Input),
            Control::Volume { .. } => Some(Permission::Audio),
            Control::NowPlaying { .. } => Some(Permission::Media),
            _ => None,
        };
        let actions = self.actions().filter_map(Action::permission);
        own.into_iter().chain(actions).chain(self.sources().map(Source::permission)).collect()
    }

    fn validate(&self, hosts: &BTreeSet<String>) -> Result<(), String> {
        if !(1..=12).contains(&self.width()) {
            return Err("width must be between 1 and 12".into());
        }
        let steps = |actions: &[Action]| match actions.len() {
            1..=MAX_STEPS => Ok(()),
            _ => Err(format!("1 to {MAX_STEPS} actions are needed")),
        };
        match self {
            Control::Button { hold: Some(key), actions, repeat, .. } => {
                if !actions.is_empty() || *repeat {
                    return Err("hold cannot be combined with actions or repeat".into());
                }
                keys::code(key).ok_or_else(|| format!("unknown key {key:?}"))?;
            }
            Control::Button { actions, .. } | Control::Field { actions, .. } => steps(actions)?,
            Control::Toggle { on, off, .. } => steps(on).and(steps(off))?,
            Control::Slider { min, max, step, actions, .. } => {
                steps(actions)?;
                let numbers = [min, max, step].iter().all(|n| n.is_finite());
                if !numbers || min >= max || *step <= 0.0 || *step > max - min {
                    return Err("min, max and step do not fit together".into());
                }
            }
            Control::List { items, source, actions, .. } => {
                steps(actions)?;
                if items.is_empty() != source.is_some() || items.len() > MAX_ITEMS {
                    return Err(format!("a list has either 1 to {MAX_ITEMS} items or a source"));
                }
            }
            _ => {}
        }
        self.actions().try_for_each(|a| a.validate(hosts))?;
        self.sources().try_for_each(|s| s.validate(hosts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
        format = 1
        id = "demo"
        name = "Demo"
        permissions = ["input", "http"]
        http_hosts = ["lamp.local"]

        [[rows]]
        controls = [
          { type = "button", id = "go", label = "Go", actions = [
            { do = "keys", keys = "ctrl+l" },
            { do = "text", text = "Příliš žluťoučký" },
            { do = "wait", ms = 50 },
            { do = "http", method = "POST", url = "http://lamp.local:8080/on" },
          ] },
          { type = "touchpad", width = 3 },
        ]
    "#;

    #[test]
    fn parses_and_survives_a_round_trip() {
        let r = Remote::from_toml(SAMPLE).unwrap();
        assert_eq!(r.actions_of("go").unwrap().len(), 4);
        assert!(r.actions_of("nope").is_none());
        assert_eq!(Remote::from_toml(&r.to_toml().unwrap()).unwrap(), r);
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<Remote>(&json).unwrap(), r);
    }

    #[test]
    fn refuses_what_it_does_not_declare_or_know() {
        for (from, to, why) in [
            (r#"["input", "http"]"#, r#"["http"]"#, "does not declare"),
            (r#"["lamp.local"]"#, r#"["other.local"]"#, "http_hosts"),
            ("ctrl+l", "ctrl+nope", "unknown key"),
            ("format = 1", "format = 2", "not supported"),
            (r#"id = "demo""#, r#"id = "../demo""#, "must consist"),
            ("width = 3", "width = 0", "width"),
            ("ms = 50", "ms = 999999", "limited"),
            ("ms = 50", "ms = 50, extra = 1", "unknown field"),
        ] {
            let err = Remote::from_toml(&SAMPLE.replacen(from, to, 1)).unwrap_err();
            assert!(err.contains(why), "{why:?} expected, got: {err}");
        }
    }

    /// The remote above with other controls and permissions.
    fn with(permissions: &str, control: &str) -> Result<Remote, String> {
        Remote::from_toml(&format!(
            "format = 1\nid = \"x\"\nname = \"X\"\npermissions = [{permissions}]\n[[rows]]\ncontrols = [{control}]"
        ))
    }

    #[test]
    fn more_rows_are_optional_and_use_the_same_permissions() {
        let old = Remote::from_toml(SAMPLE).unwrap();
        assert!(!old.rows[0].more);
        assert!(!old.to_toml().unwrap().contains("more"));
        let text = r#"
            format = 1
            id = "video"
            name = "Video"
            apps = ["vlc"]
            permissions = ["media"]
            [[rows]]
            controls = [{ type = "button", id = "play", label = "Play", actions = [{ do = "media", command = "play", player = "vlc" }] }]
            [[rows]]
            more = true
            controls = [{ type = "button", id = "back", label = "Back", actions = [{ do = "media_seek", offset_ms = -5000, player = "vlc" }] }]
        "#;
        let r = Remote::from_toml(text).unwrap();
        assert!(r.rows[1].more);
        assert_eq!(
            r.actions_of("back").unwrap(),
            &[Action::MediaSeek { offset_ms: -5000, player: Some("vlc".into()) }]
        );
        assert_eq!(Remote::from_toml(&r.to_toml().unwrap()).unwrap(), r);
        assert_eq!(serde_json::from_str::<Remote>(&serde_json::to_string(&r).unwrap()).unwrap(), r);
        for bad in [
            text.replace("-5000", "0"),
            text.replace("-5000", "9223372036854775807"),
            text.replace("player = \"vlc\"", "player = \"\""),
            text.replace("id = \"back\"", "id = \"play\""),
            text.replacen("[[rows]]", "[[rows]]\nmore = true", 1),
            text.replace("do = \"media_seek\"", "do = \"media\""),
        ] {
            assert!(Remote::from_toml(&bad).is_err(), "{bad}");
        }
        let hidden = text.replace(
            "do = \"media_seek\", offset_ms = -5000, player = \"vlc\"",
            "do = \"keys\", keys = \"a\"",
        );
        assert!(Remote::from_toml(&hidden).unwrap_err().contains("does not declare"));
    }

    #[test]
    fn controls_with_state() {
        let command = r#"{ do = "command", argv = ["lamp", "{value}"] }"#;
        let ask = r#"{ from = "command", argv = ["lamp-state"] }"#;
        for control in [
            format!(
                r#"{{ type = "toggle", id = "a", label = "A", state = {ask}, on = [{command}], off = [{command}] }}"#
            ),
            format!(
                r#"{{ type = "slider", id = "a", label = "A", min = 0, max = 10, actions = [{command}] }}"#
            ),
            format!(r#"{{ type = "list", id = "a", label = "A", source = {ask}, actions = [{command}] }}"#),
            format!(
                r#"{{ type = "list", id = "a", label = "A", items = [{{ value = "1", label = "One" }}], actions = [{command}] }}"#
            ),
            format!(r#"{{ type = "field", id = "a", label = "A", actions = [{command}] }}"#),
            format!(r#"{{ type = "value", id = "a", state = {ask} }}"#),
        ] {
            let remote = with(r#""command""#, &control).unwrap();
            assert_eq!(Remote::from_toml(&remote.to_toml().unwrap()).unwrap(), remote);
            assert!(remote.commands().next().is_some(), "{control}");
            assert!(with("", &control).unwrap_err().contains("does not declare"), "{control}");
        }
        for (permission, control) in [
            ("input", r#"{ type = "button", id = "a", label = "A", hold = "w" }"#),
            ("input", r#"{ type = "keyboard" }"#),
            ("media", r#"{ type = "now_playing", player = "vlc" }"#),
            (
                "windows",
                r#"{ type = "button", id = "a", label = "A", actions = [{ do = "focus", app = "vlc" }] }"#,
            ),
            ("power", r#"{ type = "value", id = "a", state = { from = "brightness" } }"#),
        ] {
            with(&format!("{permission:?}"), control).unwrap();
            assert!(with("", control).is_err(), "{control}");
        }
    }

    #[test]
    fn controls_that_cannot_work_are_refused() {
        let key = r#"{ do = "keys", keys = "a" }"#;
        let ask = r#"{ from = "command", argv = ["a"], every_s = 1 }"#;
        for control in [
            r#"{ type = "button", id = "a", label = "A" }"#.to_string(),
            r#"{ type = "button", id = "a", label = "A", hold = "nope" }"#.into(),
            format!(r#"{{ type = "button", id = "a", label = "A", hold = "w", actions = [{key}] }}"#),
            format!(r#"{{ type = "slider", id = "a", label = "A", min = 1, max = 1, actions = [{key}] }}"#),
            format!(r#"{{ type = "slider", id = "a", label = "A", min = 0, max = nan, actions = [{key}] }}"#),
            format!(r#"{{ type = "list", id = "a", label = "A", actions = [{key}] }}"#),
            format!(r#"{{ type = "value", id = "a", state = {ask} }}"#),
            format!(
                r#"{{ type = "field", id = "a", label = "A", actions = [{key}] }}, {{ type = "field", id = "a", label = "A", actions = [{key}] }}"#
            ),
        ] {
            assert!(with(r#""input", "command""#, &control).is_err(), "{control}");
        }
    }

    #[test]
    fn url_hosts_cannot_be_disguised() {
        assert_eq!(url_host("https://Example.org/a?b").unwrap(), "example.org");
        assert_eq!(url_host("http://[::1]:80/").unwrap(), "::1");
        for bad in
            ["ftp://a", "http://", "http://a@b/", "http://a\\@b", "http://a b", "http://a:x/", "http://[::1"]
        {
            assert!(url_host(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn launch_ids_cannot_be_options() {
        let launch = |app: &str| Action::Launch { app: app.into() }.validate(&BTreeSet::new());
        assert!(launch("org.kde.kate").is_ok());
        assert!(launch("--help").is_err() && launch("a b").is_err() && launch("/bin/sh").is_err());
    }

    #[test]
    fn shipped_examples_are_valid() {
        for text in [
            include_str!("../../../examples/remotes/media.toml"),
            include_str!("../../../examples/remotes/presentation.toml"),
            include_str!("../../../examples/remotes/desk.toml"),
        ] {
            Remote::from_toml(text).unwrap();
        }
    }
}
