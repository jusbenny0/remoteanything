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
        actions: Vec<Action>,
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
    pub permissions: BTreeSet<Permission>,
    /// False until a person approves this exact content on the computer.
    pub approved: bool,
}

impl Action {
    pub fn permission(&self) -> Option<Permission> {
        Some(match self {
            Action::Keys { .. } | Action::Text { .. } => Permission::Input,
            Action::Media { .. } => Permission::Media,
            Action::Volume { .. } => Permission::Audio,
            Action::Power { .. } => Permission::Power,
            Action::Launch { .. } => Permission::Launch,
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
            Action::Volume { set } => set.validate(),
            Action::Launch { app } => {
                let ok = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
                if app.is_empty() || app.starts_with('-') || !app.chars().all(ok) {
                    return Err(format!("{app:?} is not a desktop file ID"));
                }
                Ok(())
            }
            Action::Command { argv, .. } if argv.first().is_none_or(|a| a.is_empty()) => {
                Err("command has no program".into())
            }
            Action::Command { timeout_s, .. } | Action::Script { timeout_s, .. }
                if !(1..=600).contains(timeout_s) =>
            {
                Err("timeout_s must be between 1 and 600".into())
            }
            Action::Http { url, .. } => {
                let host = url_host(url)?;
                if hosts.contains(&host) {
                    Ok(())
                } else {
                    Err(format!("host {host:?} is not listed in http_hosts"))
                }
            }
            Action::Wait { ms } if *ms > MAX_WAIT_MS => Err(format!("wait is limited to {MAX_WAIT_MS} ms")),
            _ => Ok(()),
        }
    }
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

    pub fn buttons(&self) -> impl Iterator<Item = (&str, &[Action])> {
        self.rows.iter().flat_map(|r| &r.controls).filter_map(|c| match c {
            Control::Button { id, actions, .. } => Some((id.as_str(), actions.as_slice())),
            _ => None,
        })
    }

    pub fn actions_of(&self, control: &str) -> Option<&[Action]> {
        self.buttons().find(|(id, _)| *id == control).map(|(_, a)| a)
    }

    pub fn summary(&self, approved: bool) -> RemoteSummary {
        RemoteSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            permissions: self.permissions.clone(),
            approved,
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
        let controls = || self.rows.iter().flat_map(|r| &r.controls);
        if controls().next().is_none() || controls().count() > MAX_CONTROLS {
            return Err(format!("a remote needs 1 to {MAX_CONTROLS} controls"));
        }
        let mut seen = BTreeSet::new();
        for control in controls() {
            let (width, needs, name) = match control {
                Control::Button { id, width, actions, .. } => {
                    if !valid_id(id) || !seen.insert(id) {
                        return Err(format!("button id {id:?} is invalid or used twice"));
                    }
                    if actions.is_empty() || actions.len() > MAX_STEPS {
                        return Err(format!("button {id:?} needs 1 to {MAX_STEPS} actions"));
                    }
                    for a in actions {
                        a.validate(&self.http_hosts).map_err(|e| format!("button {id:?}: {e}"))?;
                    }
                    (*width, actions.iter().filter_map(Action::permission).collect(), id.as_str())
                }
                Control::Label { width, .. } => (*width, vec![], "label"),
                Control::Touchpad { width } => (*width, vec![Permission::Input], "touchpad"),
                Control::Volume { width } => (*width, vec![Permission::Audio], "volume"),
            };
            if !(1..=12).contains(&width) {
                return Err(format!("{name}: width must be between 1 and 12"));
            }
            if let Some(p) = needs.iter().find(|p| !self.permissions.contains(p)) {
                return Err(format!("{name} uses {:?} but the remote does not declare it", p.name()));
            }
        }
        Ok(())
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
