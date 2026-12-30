//! What the computer tells about itself: applications, windows, files and so
//! on. These are the payloads of results and events.
//!
//! A `url` is a path below `/t/` on the same server. It works for the
//! connection that received it.

use serde::{Deserialize, Serialize};

use crate::message::{Permission, PowerAction, Volume};

/// An installed application.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct App {
    /// Desktop file ID without the ending, such as `org.kde.dolphin`.
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Window {
    pub id: String,
    pub title: String,
    /// Desktop file ID, if the window tells it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// Name of the application, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    pub active: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    /// IDs of the virtual desktops it is on; none means all of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub desktops: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Desktop {
    pub id: String,
    pub name: String,
    pub active: bool,
}

/// Windows with the last used first, and the virtual desktops in their order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Windows {
    pub windows: Vec<Window>,
    pub desktops: Vec<Desktop>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WindowAction {
    /// Also brings it back from being minimized and switches to its desktop.
    Focus,
    /// Asks it to close, as its close button does.
    Close,
    Minimize,
    /// Maximizes, or restores the size.
    Maximize,
    Fullscreen,
}

/// The window in use and the remotes made for it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Active {
    /// Absent if no window is active, for example on an empty desktop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<Window>,
    /// IDs of installed remotes whose `apps` fit it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remotes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Folder,
    File,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    /// Bytes; 0 for folders.
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Folder {
    /// As in the request.
    pub path: String,
    /// Folders first, then by name.
    pub entries: Vec<Entry>,
    /// There are more: ask again with this as `after`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

fn is_false(v: &bool) -> bool {
    !v
}

/// Where a file is downloaded from with GET or uploaded to with PUT. Good for
/// this one file, and only if the transfer starts within a minute.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Transfer {
    pub url: String,
    pub name: String,
    pub size: u64,
    /// For downloads: names this content of the file. To go on with a broken
    /// download, `files.download` takes it and refuses if the file has changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Process {
    /// Names this very process; a later one with the same PID has another ID.
    pub id: String,
    pub pid: u32,
    pub name: String,
    /// Share of the whole processor, 0 to 1.
    pub cpu: f64,
    /// Bytes.
    pub memory: u64,
    /// Whether `processes.end` may end it. Only the user's own ones.
    pub can_end: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Processes {
    /// Load of the whole processor, 0 to 1.
    pub cpu: f64,
    /// Bytes.
    pub memory_used: u64,
    pub memory_total: u64,
    /// The most demanding ones that fit the search, sorted by load.
    pub processes: Vec<Process>,
    /// How many fit it, listed or not.
    pub found: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Clipboard {
    /// Absent if there is no text, or a password manager marked it as secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// There is a text, but it is too long to be sent.
    #[serde(default, skip_serializing_if = "is_false")]
    pub too_long: bool,
}

/// An output device or a program that plays sound.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Sound {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub volume: Volume,
    /// For outputs: the one in use.
    #[serde(default, skip_serializing_if = "is_false")]
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Audio {
    pub outputs: Vec<Sound>,
    pub programs: Vec<Sound>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    Off,
    Track,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Scheduled {
    pub action: PowerAction,
    /// Seconds that remain.
    pub in_s: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PowerState {
    /// What works on this computer.
    pub actions: Vec<PowerAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<Scheduled>,
    /// Of the screen, 0 to 1. Absent if it cannot be changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Monitor {
    pub id: String,
    pub name: String,
    /// Position and size on the desktop, in its units.
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A running picture of one monitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Screen {
    /// Answers with the newest picture, see `docs/PROTOCOL.md`.
    pub url: String,
    /// Has to be sent as the header `X-Key` with every request for a picture.
    pub key: String,
    /// Size of the pictures.
    pub width: u32,
    pub height: u32,
}

/// A computer that can be woken by this one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Machine {
    pub id: String,
    pub name: String,
    /// Hardware address, `02:00:00:00:00:01`.
    pub mac: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Wake {
    pub machines: Vec<Machine>,
    /// Hardware addresses of this computer, to be added to another one.
    pub own: Vec<String>,
}

/// A link that uses one control of a remote as it was approved when the link was
/// made, with the same value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Link {
    pub id: String,
    pub name: String,
    pub remote: String,
    pub control: String,
    /// Seconds since the Unix epoch.
    pub created: u64,
    /// When it stops working, in the same units.
    pub valid_until: u64,
    /// The remote has changed or the device may not use it any more, so the
    /// link does nothing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub broken: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<u64>,
    /// `/#run?s=<secret>`. Only in the answer to `links.create`, once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Permissions that a new device does not get by itself.
pub const SENSITIVE: [Permission; 4] =
    [Permission::Files, Permission::Clipboard, Permission::Screen, Permission::Lights];

/// Versions of the agent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Update {
    /// The one that runs, such as `0.3.0`.
    pub version: String,
    /// The newest release, if it is newer. Looked for once a day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available: Option<Release>,
    /// Whether `update.install` can work here. Otherwise the update is made at
    /// the computer, for example because the agent was built there.
    pub possible: bool,
    /// The agent came as such a package, `rpm` or `deb`. Then the new package is
    /// installed at the computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// An update is in progress. The connection ends when the agent restarts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub installing: bool,
    /// The version that runs needs `remoteanything-setup` on the computer, which
    /// asks for the administrator password. Until then something may not work.
    #[serde(default, skip_serializing_if = "is_false")]
    pub setup: bool,
    /// When a release was last looked for, in seconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<u64>,
    /// The last update, if it failed. The version from before runs then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<FailedUpdate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Release {
    pub version: String,
    /// It will need `remoteanything-setup` on the computer afterwards.
    #[serde(default, skip_serializing_if = "is_false")]
    pub setup: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FailedUpdate {
    /// Empty if it was not known yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// English, for a person.
    pub message: String,
    /// Seconds since the Unix epoch.
    pub at: u64,
}
