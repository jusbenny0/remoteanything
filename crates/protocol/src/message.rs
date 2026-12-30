//! Messages exchanged over the WebSocket, one JSON object per text frame.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::computer::*;
use crate::light::{Light, LightChange};
use crate::remote::{CatalogueEntry, Remote, RemoteState, RemoteSummary, Value, View};

/// What a paired device, or a remote, is allowed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Move the pointer, press keys and type text.
    Input,
    /// Control media players.
    Media,
    /// Read and change the volume.
    Audio,
    /// Lock, suspend, reboot or shut down.
    Power,
    /// List and start installed applications.
    Launch,
    /// Run commands and scripts.
    Command,
    /// Send HTTP requests from the computer.
    Http,
    /// List, focus and close windows, switch desktops, see the active one.
    Windows,
    /// Browse the allowed folders, open, download and upload files.
    Files,
    /// List processes and end them.
    Processes,
    /// Read and write the clipboard.
    Clipboard,
    /// See the screen.
    Screen,
    /// Wake other computers in the network.
    Wake,
    /// Make links that press a button of a remote.
    Links,
    /// See and control the lights at home.
    Lights,
    /// Save remotes, which have to be approved on the computer if they do more
    /// than the device may do with its keyboard, players, volume and windows, and turn
    /// those that come with the agent on and off.
    Edit,
    /// Install a newer version of the agent. Which one and from where, the agent
    /// decides.
    Update,
}

impl Permission {
    pub const ALL: [Permission; 17] = [
        Permission::Input,
        Permission::Media,
        Permission::Audio,
        Permission::Power,
        Permission::Launch,
        Permission::Command,
        Permission::Http,
        Permission::Windows,
        Permission::Files,
        Permission::Processes,
        Permission::Clipboard,
        Permission::Screen,
        Permission::Wake,
        Permission::Links,
        Permission::Lights,
        Permission::Edit,
        Permission::Update,
    ];

    /// What a device gets when it is paired. The rest is allowed on the computer.
    pub fn usual() -> Vec<Permission> {
        Permission::ALL.into_iter().filter(|p| !SENSITIVE.contains(p)).collect()
    }

    pub fn name(self) -> &'static str {
        match self {
            Permission::Input => "input",
            Permission::Media => "media",
            Permission::Audio => "audio",
            Permission::Power => "power",
            Permission::Launch => "launch",
            Permission::Command => "command",
            Permission::Http => "http",
            Permission::Windows => "windows",
            Permission::Files => "files",
            Permission::Processes => "processes",
            Permission::Clipboard => "clipboard",
            Permission::Screen => "screen",
            Permission::Wake => "wake",
            Permission::Links => "links",
            Permission::Lights => "lights",
            Permission::Edit => "edit",
            Permission::Update => "update",
        }
    }
}

impl std::str::FromStr for Permission {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Permission::ALL.into_iter().find(|p| p.name() == s).ok_or_else(|| format!("unknown permission {s:?}"))
    }
}

/// A client message. Without `id` the server only answers when it fails.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Envelope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(flatten)]
    pub request: Request,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type")]
pub enum Request {
    // Allowed before authentication.
    #[serde(rename = "pair.request")]
    PairRequest {
        protocol: u32,
        method: PairMethod,
        device_name: String,
        /// Ed25519 public key, base64url without padding.
        device_key: String,
        /// Commitment to the nonce revealed in `pair.reveal`.
        commitment: String,
    },
    #[serde(rename = "pair.reveal")]
    PairReveal {
        nonce: String,
        /// Signature of the transcript by the device key.
        signature: String,
        /// Proof that the client knows the QR secret; required for `qr`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proof: Option<String>,
    },
    #[serde(rename = "auth")]
    Auth { protocol: u32, device_id: String, signature: String },

    // Everything below needs an authenticated device.
    #[serde(rename = "ping")]
    Ping,
    #[serde(rename = "pointer.move")]
    PointerMove { dx: f64, dy: f64 },
    #[serde(rename = "pointer.button")]
    PointerButton { button: Button, action: Press },
    /// Wheel notches; fractions are allowed. Positive `dy` scrolls down.
    #[serde(rename = "pointer.scroll")]
    PointerScroll {
        #[serde(default)]
        dx: f64,
        #[serde(default)]
        dy: f64,
    },
    /// A combination such as `ctrl+shift+t`.
    #[serde(rename = "key.combo")]
    KeyCombo { keys: String },
    #[serde(rename = "key.event")]
    KeyEvent { key: String, action: Press },
    #[serde(rename = "text.type")]
    TextType { text: String },
    #[serde(rename = "media.players")]
    MediaPlayers,
    #[serde(rename = "media.control")]
    MediaControl {
        command: MediaCommand,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
    },
    #[serde(rename = "media.seek")]
    MediaSeek {
        offset_ms: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
    },
    #[serde(rename = "volume.get")]
    VolumeGet,
    #[serde(rename = "volume.set")]
    VolumeSet(VolumeChange),
    #[serde(rename = "power")]
    Power {
        action: PowerAction,
        #[serde(default)]
        dry_run: bool,
    },
    /// Does it later, at most a day. Replaces what was scheduled before.
    #[serde(rename = "power.schedule")]
    PowerSchedule {
        action: PowerAction,
        #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 86400)))]
        after_s: u32,
    },
    #[serde(rename = "remotes.list")]
    RemotesList,
    /// What an approved remote looks like. What its controls do stays on the
    /// computer.
    #[serde(rename = "remotes.get")]
    RemotesGet { remote: String },
    /// The complete definition, only of a remote that this device saved and
    /// nobody changed or disabled on the computer.
    #[serde(rename = "remotes.draft")]
    RemotesDraft { remote: String },
    #[serde(rename = "remotes.run")]
    RemotesRun {
        remote: String,
        control: String,
        /// For toggles, sliders, lists and fields.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
    },
    /// Brings the window that the keys of a remote go to in front, before the
    /// phone types there itself. Does nothing for a remote without `focus`.
    #[serde(rename = "remotes.aim")]
    RemotesAim { remote: String },
    /// Saves a remote, new or in place of one that this device saved. The answer
    /// tells whether it works at once or waits for approval on the computer.
    #[serde(rename = "remotes.save")]
    RemotesSave { remote: Box<Remote> },
    /// Removes a remote that was saved this way.
    #[serde(rename = "remotes.remove")]
    RemotesRemove { remote: String },
    /// The remotes that come with the agent. This group works only after a
    /// person has allowed them on the computer.
    #[serde(rename = "catalogue.list")]
    CatalogueList,
    #[serde(rename = "catalogue.enable")]
    CatalogueEnable { remote: String },
    #[serde(rename = "catalogue.disable")]
    CatalogueDisable { remote: String },

    /// Replaces what the connection watches. Each topic is reported now and
    /// whenever it changes, as an `event`.
    #[serde(rename = "watch")]
    Watch {
        topics: Vec<Topic>,
        /// Whose values to report, for the topic `state`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remote: Option<String>,
    },

    #[serde(rename = "apps.list")]
    AppsList,
    #[serde(rename = "apps.start")]
    AppsStart { app: String },
    #[serde(rename = "windows.list")]
    WindowsList,
    #[serde(rename = "windows.active")]
    WindowsActive,
    #[serde(rename = "windows.control")]
    WindowsControl { window: String, action: WindowAction },
    #[serde(rename = "desktops.switch")]
    DesktopsSwitch { desktop: String },

    /// An empty path lists the allowed folders. Otherwise it starts with the
    /// name of one, parts are separated by `/`.
    #[serde(rename = "files.list")]
    FilesList {
        #[serde(default)]
        path: String,
        /// Include names that start with a dot.
        #[serde(default)]
        hidden: bool,
        /// Go on behind this entry, from `next`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<String>,
    },
    /// Opens a file or folder on the computer.
    #[serde(rename = "files.open")]
    FilesOpen { path: String },
    #[serde(rename = "files.download")]
    FilesDownload {
        path: String,
        /// Only if this is still the content, see `Transfer`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
    },
    /// Prepares an upload into an existing folder. `name` is a single name, not
    /// a path. Nothing is overwritten.
    #[serde(rename = "files.upload")]
    FilesUpload { folder: String, name: String, size: u64 },

    #[serde(rename = "processes.list")]
    ProcessesList {
        /// Part of the name, else all.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        search: String,
    },
    #[serde(rename = "processes.end")]
    ProcessesEnd {
        process: String,
        /// Without a chance to save anything.
        #[serde(default)]
        force: bool,
    },

    #[serde(rename = "clipboard.get")]
    ClipboardGet,
    #[serde(rename = "clipboard.set")]
    ClipboardSet { text: String },

    #[serde(rename = "media.set")]
    MediaSet {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
        #[serde(flatten)]
        change: PlayerChange,
    },
    #[serde(rename = "audio.list")]
    AudioList,
    /// Volume of one output or program.
    #[serde(rename = "audio.set")]
    AudioSet {
        sound: String,
        #[serde(flatten)]
        change: VolumeChange,
    },
    /// Chooses the output in use.
    #[serde(rename = "audio.output")]
    AudioOutput { sound: String },

    #[serde(rename = "power.get")]
    PowerGet,
    /// Cancels what was scheduled.
    #[serde(rename = "power.cancel")]
    PowerCancel,
    /// Exactly one of `level` and `delta`.
    #[serde(rename = "brightness.set")]
    #[cfg_attr(feature = "schema", schemars(extend("oneOf" = [{"required": ["level"]}, {"required": ["delta"]}])))]
    BrightnessSet {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 1)))]
        level: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "schema", schemars(range(min = -1, max = 1)))]
        delta: Option<f64>,
    },

    #[serde(rename = "screen.monitors")]
    ScreenMonitors,
    /// Starts the picture of a monitor, instead of an earlier one.
    #[serde(rename = "screen.start")]
    ScreenStart {
        monitor: String,
        /// The picture is made smaller to fit, never larger.
        #[cfg_attr(feature = "schema", schemars(range(min = 16, max = 7680)))]
        max_width: u32,
        #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 100)))]
        quality: u8,
    },
    #[serde(rename = "screen.stop")]
    ScreenStop,
    /// Moves the pointer to a place on a monitor, both 0 to 1.
    #[serde(rename = "pointer.move_to")]
    PointerMoveTo {
        monitor: String,
        #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 1)))]
        x: f64,
        #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 1)))]
        y: f64,
    },

    #[serde(rename = "wake.list")]
    WakeList,
    #[serde(rename = "wake.add")]
    WakeAdd { name: String, mac: String },
    #[serde(rename = "wake.remove")]
    WakeRemove { machine: String },
    #[serde(rename = "wake.send")]
    WakeSend { machine: String },

    /// The versions of the agent: the one that runs and a newer one.
    #[serde(rename = "update.get")]
    UpdateGet,
    /// Installs the newest release. Answers before that is done.
    #[serde(rename = "update.install")]
    UpdateInstall,

    #[serde(rename = "links.list")]
    LinksList,
    #[serde(rename = "links.create")]
    LinksCreate {
        name: String,
        remote: String,
        control: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
        /// At most a year.
        #[cfg_attr(feature = "schema", schemars(range(min = 60, max = 31536000)))]
        valid_s: u32,
    },
    #[serde(rename = "links.remove")]
    LinksRemove { link: String },

    #[serde(rename = "lights.list")]
    LightsList,
    #[serde(rename = "lights.set")]
    LightsSet {
        light: String,
        #[serde(flatten)]
        change: LightChange,
    },
}

impl Request {
    /// Refuses values outside of their range. Whether something exists and is
    /// allowed is checked later.
    pub fn check(&self) -> Result<(), String> {
        let within = |name: &str, value: f64, min: f64, max: f64| {
            if (min..=max).contains(&value) {
                return Ok(());
            }
            Err(format!("{name} must be between {min} and {max}"))
        };
        match self {
            Request::TextType { text } if text.chars().count() > crate::MAX_TEXT_CHARS => {
                Err("text is too long".into())
            }
            Request::VolumeSet(change) | Request::AudioSet { change, .. } => change.validate(),
            Request::MediaSet { change, .. } => change.validate(),
            Request::LightsSet { change, .. } => change.validate(),
            Request::PowerSchedule { after_s, .. } => within("after_s", (*after_s).into(), 1.0, 86400.0),
            Request::BrightnessSet { level, delta } => {
                VolumeChange { level: *level, delta: *delta, mute: None }.validate()
            }
            Request::ScreenStart { max_width, quality, .. } => {
                within("max_width", (*max_width).into(), 16.0, 7680.0)?;
                within("quality", (*quality).into(), 1.0, 100.0)
            }
            Request::PointerMoveTo { x, y, .. } => within("x", *x, 0.0, 1.0).and(within("y", *y, 0.0, 1.0)),
            Request::LinksCreate { valid_s, .. } => within("valid_s", (*valid_s).into(), 60.0, 31_536_000.0),
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    /// As from `windows.active`.
    Active,
    /// As from `windows.list`.
    Windows,
    /// As from `media.players`.
    Players,
    /// As from `volume.get`.
    Volume,
    /// As from `audio.list`.
    Audio,
    /// As from `power.get`.
    Power,
    /// Values shown by the controls of one remote.
    State,
}

/// Everything is optional, but something has to be given.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(extend("anyOf" = [
    {"required": ["position_ms"]}, {"required": ["shuffle"]}, {"required": ["repeat"]}, {"required": ["volume"]}])))]
pub struct PlayerChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 0)))]
    pub position_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shuffle: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    /// Of the player itself, 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 1)))]
    pub volume: Option<f64>,
}

impl PlayerChange {
    pub fn validate(&self) -> Result<(), String> {
        if *self == PlayerChange::default() {
            return Err("nothing to change".into());
        }
        if self.position_ms.is_some_and(|p| p < 0) {
            return Err("position_ms must not be negative".into());
        }
        if self.volume.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
            return Err("volume must be between 0 and 1".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PairMethod {
    /// The client scanned the QR code: it knows the certificate and the secret.
    Qr,
    /// The user compares a six digit code on both screens.
    Pin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Press {
    Down,
    Up,
    Click,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MediaCommand {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
}

/// Exactly one of `level` and `delta` may be given; `mute` combines with both.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(extend(
    "anyOf" = [{"required": ["level"]}, {"required": ["delta"]}, {"required": ["mute"]}],
    "not" = {"required": ["level", "delta"]})))]
pub struct VolumeChange {
    /// Absolute volume, 0.0 to 1.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 0, max = 1)))]
    pub level: Option<f64>,
    /// Relative change, -1.0 to 1.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = -1, max = 1)))]
    pub delta: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mute: Option<Mute>,
}

impl VolumeChange {
    pub fn validate(&self) -> Result<(), String> {
        if self.level.is_some() && self.delta.is_some() {
            return Err("use either level or delta, not both".into());
        }
        if self.level.is_none() && self.delta.is_none() && self.mute.is_none() {
            return Err("nothing to change".into());
        }
        if self.level.is_some_and(|l| !(0.0..=1.0).contains(&l)) {
            return Err("level must be between 0 and 1".into());
        }
        if self.delta.is_some_and(|d| !(-1.0..=1.0).contains(&d)) {
            return Err("delta must be between -1 and 1".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Mute {
    On,
    Off,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    Lock,
    Suspend,
    Hibernate,
    Reboot,
    PowerOff,
    /// Ends the session; programs may ask to save.
    LogOut,
    /// Until the next input.
    ScreenOff,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type")]
pub enum ServerMessage {
    /// First message on every connection.
    #[serde(rename = "hello")]
    Hello {
        protocol: u32,
        server_id: String,
        server_name: String,
        /// For web pages only, which cannot see the certificate. Whoever can
        /// see it must not trust this.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fingerprint: Option<String>,
        nonce: String,
    },
    #[serde(rename = "pair.challenge")]
    PairChallenge { nonce: String },
    /// The request is waiting for the person at the computer.
    #[serde(rename = "pair.pending")]
    PairPending,
    #[serde(rename = "pair.done")]
    PairDone {
        device_id: String,
        #[serde(deserialize_with = "known")]
        permissions: Vec<Permission>,
    },
    #[serde(rename = "auth.ok")]
    AuthOk {
        device_id: String,
        #[serde(deserialize_with = "known")]
        permissions: Vec<Permission>,
        /// Current `host:port` addresses of the computer, local network first.
        /// Clients remember them to switch between networks.
        addresses: Vec<String>,
        /// Groups of requests that work on this computer, see the protocol.
        #[serde(default)]
        features: Vec<String>,
    },
    /// Something watched has changed.
    #[serde(rename = "event")]
    Event { data: Reply },
    #[serde(rename = "result")]
    Result {
        id: u64,
        #[serde(default, skip_serializing_if = "Reply::is_empty")]
        data: Reply,
    },
    #[serde(rename = "error")]
    Error {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<u64>,
        code: ErrorCode,
        message: String,
    },
}

/// Leaves out permissions that a newer computer has and this client does not know.
fn known<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Permission>, D::Error> {
    Ok(Vec::<String>::deserialize(d)?.iter().filter_map(|name| name.parse().ok()).collect())
}

/// Data carried by a successful result, keyed by what it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    #[default]
    Empty,
    Players(Vec<Player>),
    Volume(Volume),
    Power(PowerReport),
    Remotes(Vec<RemoteSummary>),
    Remote(Box<View>),
    Draft(Box<Remote>),
    Saved(Saved),
    Catalogue(Vec<CatalogueEntry>),
    Run(RunReport),
    State(RemoteState),
    Apps(Vec<App>),
    Windows(Windows),
    Active(Active),
    Folder(Folder),
    Transfer(Transfer),
    Processes(Processes),
    Clipboard(Clipboard),
    Audio(Audio),
    PowerState(PowerState),
    Monitors(Vec<Monitor>),
    Screen(Screen),
    Wake(Wake),
    Links(Vec<Link>),
    Link(Link),
    Lights(Vec<Light>),
    Light(Light),
    Update(Update),
}

impl Reply {
    pub fn is_empty(&self) -> bool {
        matches!(self, Reply::Empty)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Saved {
    /// Whether the remote works now.
    pub approved: bool,
    /// Otherwise the permissions because of which a person has to approve it on
    /// the computer.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub waits_for: BTreeSet<Permission>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Player {
    pub id: String,
    pub name: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// At the moment of the message; while playing, the client counts on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<i64>,
    /// Picture of the album or film.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art_url: Option<String>,
    /// These three are absent if the player does not offer them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shuffle: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(default)]
    pub can_seek: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Volume {
    pub level: f64,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PowerReport {
    pub action: PowerAction,
    /// False for a dry run.
    pub performed: bool,
    /// Answer of logind: `yes`, `no`, `na`, `challenge`, or `inhibited` while
    /// a program prevents it. Only `yes` is ever performed.
    pub allowed: String,
}

/// Outcome of the actions behind one control of a remote.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RunReport {
    pub steps: usize,
    /// Output of commands and HTTP requests, shortened.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Malformed or out of range message.
    BadRequest,
    UnsupportedProtocol,
    /// The connection is not authenticated.
    Unauthorized,
    /// The device or remote lacks the permission.
    Forbidden,
    /// No pairing window is open on the computer.
    PairingClosed,
    PairingRejected,
    RateLimited,
    NotFound,
    /// The remote has not been approved on the computer.
    NotApproved,
    /// The text contains characters that no active layout can type.
    UnsupportedText,
    /// The feature does not work on this computer.
    Unavailable,
    Failed,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(v: serde_json::Value) -> Envelope {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn requests_have_a_flat_shape() {
        let e = parse(json!({"id": 3, "type": "pointer.move", "dx": 4, "dy": -2.5}));
        assert_eq!(e, Envelope { id: Some(3), request: Request::PointerMove { dx: 4.0, dy: -2.5 } });
        let e = parse(json!({"type": "volume.set", "delta": 0.05, "mute": "off"}));
        assert_eq!(e.id, None);
        assert_eq!(
            e.request,
            Request::VolumeSet(VolumeChange { level: None, delta: Some(0.05), mute: Some(Mute::Off) })
        );
        let text = serde_json::to_value(Envelope { id: None, request: Request::Ping }).unwrap();
        assert_eq!(text, json!({"type": "ping"}));
    }

    #[test]
    fn unknown_types_are_refused_and_unknown_fields_ignored() {
        assert!(serde_json::from_value::<Envelope>(json!({"type": "shell"})).is_err());
        assert_eq!(parse(json!({"type": "ping", "future": 1})).request, Request::Ping);
    }

    #[test]
    fn results_name_their_payload() {
        let m = ServerMessage::Result { id: 1, data: Reply::Volume(Volume { level: 0.5, muted: false }) };
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v, json!({"type": "result", "id": 1, "data": {"volume": {"level": 0.5, "muted": false}}}));
        assert_eq!(serde_json::from_value::<ServerMessage>(v).unwrap(), m);
        let empty = ServerMessage::Result { id: 2, data: Reply::Empty };
        assert_eq!(serde_json::to_value(&empty).unwrap(), json!({"type": "result", "id": 2}));
        assert_eq!(
            serde_json::from_value::<ServerMessage>(json!({"type": "result", "id": 2})).unwrap(),
            empty
        );
    }

    #[test]
    fn nested_changes_stay_flat() {
        let e = parse(json!({"type": "audio.set", "sound": "51", "level": 0.5}));
        let change = VolumeChange { level: Some(0.5), ..Default::default() };
        assert_eq!(e.request, Request::AudioSet { sound: "51".into(), change });
        let e = parse(json!({"type": "media.set", "repeat": "all"}));
        let change = PlayerChange { repeat: Some(Repeat::All), ..Default::default() };
        assert_eq!(e.request, Request::MediaSet { player: None, change });
        let run = parse(json!({"type": "remotes.run", "remote": "a", "control": "b", "value": 0.5})).request;
        let value = Some(Value::Number(0.5));
        assert_eq!(run, Request::RemotesRun { remote: "a".into(), control: "b".into(), value });
    }

    #[test]
    fn values_out_of_range_are_refused() {
        for good in [
            json!({"type": "power.schedule", "action": "suspend", "after_s": 86400}),
            json!({"type": "screen.start", "monitor": "1", "max_width": 800, "quality": 100}),
            json!({"type": "pointer.move_to", "monitor": "1", "x": 0, "y": 1}),
            json!({"type": "media.set", "position_ms": 0}),
            json!({"type": "brightness.set", "delta": -0.1}),
        ] {
            assert_eq!(parse(good.clone()).request.check(), Ok(()), "{good}");
        }
        for bad in [
            json!({"type": "power.schedule", "action": "suspend", "after_s": 86401}),
            json!({"type": "power.schedule", "action": "suspend", "after_s": 0}),
            json!({"type": "screen.start", "monitor": "1", "max_width": 800, "quality": 101}),
            json!({"type": "screen.start", "monitor": "1", "max_width": 0, "quality": 50}),
            json!({"type": "pointer.move_to", "monitor": "1", "x": -1, "y": 0}),
            json!({"type": "pointer.move_to", "monitor": "1", "x": 0, "y": 2}),
            json!({"type": "media.set"}),
            json!({"type": "media.set", "volume": 1.1}),
            json!({"type": "brightness.set", "level": 0.5, "delta": 0.1}),
            json!({"type": "brightness.set"}),
            json!({"type": "audio.set", "sound": "1", "level": 2}),
            json!({"type": "links.create", "name": "a", "remote": "a", "control": "a", "valid_s": 1}),
        ] {
            assert!(parse(bad.clone()).request.check().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_newer_computer_may_know_more_permissions() {
        let ok = json!({"type": "auth.ok", "device_id": "d", "permissions": ["input", "teleport"], "addresses": []});
        let ServerMessage::AuthOk { permissions, .. } = serde_json::from_value(ok).unwrap() else { panic!() };
        assert_eq!(permissions, [Permission::Input]);
    }

    #[test]
    fn sensitive_permissions_are_not_usual() {
        let usual = Permission::usual();
        assert!(!usual.contains(&Permission::Files) && !usual.contains(&Permission::Screen));
        assert!(!usual.contains(&Permission::Clipboard) && usual.contains(&Permission::Input));
        assert_eq!(usual.len() + SENSITIVE.len(), Permission::ALL.len());
        for p in Permission::ALL {
            assert_eq!(serde_json::to_value(p).unwrap(), p.name());
        }
    }

    #[test]
    fn volume_changes_are_checked() {
        let ok = |level, delta, mute| VolumeChange { level, delta, mute }.validate().is_ok();
        assert!(ok(Some(1.0), None, None) && ok(None, Some(-0.1), None) && ok(None, None, Some(Mute::On)));
        assert!(!ok(None, None, None) && !ok(Some(0.1), Some(0.1), None));
        assert!(!ok(Some(1.5), None, None) && !ok(Some(f64::NAN), None, None));
    }
}
