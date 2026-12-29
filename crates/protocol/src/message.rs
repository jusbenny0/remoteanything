//! Messages exchanged over the WebSocket, one JSON object per text frame.

use serde::{Deserialize, Serialize};

use crate::remote::{Remote, RemoteSummary};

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
    /// Start installed applications.
    Launch,
    /// Run commands and scripts.
    Command,
    /// Send HTTP requests from the computer.
    Http,
}

impl Permission {
    pub const ALL: [Permission; 7] = [
        Permission::Input,
        Permission::Media,
        Permission::Audio,
        Permission::Power,
        Permission::Launch,
        Permission::Command,
        Permission::Http,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Permission::Input => "input",
            Permission::Media => "media",
            Permission::Audio => "audio",
            Permission::Power => "power",
            Permission::Launch => "launch",
            Permission::Command => "command",
            Permission::Http => "http",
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
    #[serde(rename = "remotes.list")]
    RemotesList,
    #[serde(rename = "remotes.get")]
    RemotesGet { remote: String },
    #[serde(rename = "remotes.run")]
    RemotesRun { remote: String, control: String },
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
pub struct VolumeChange {
    /// Absolute volume, 0.0 to 1.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    /// Relative change, -1.0 to 1.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type")]
pub enum ServerMessage {
    /// First message on every connection.
    #[serde(rename = "hello")]
    Hello { protocol: u32, server_id: String, server_name: String, nonce: String },
    #[serde(rename = "pair.challenge")]
    PairChallenge { nonce: String },
    /// The request is waiting for the person at the computer.
    #[serde(rename = "pair.pending")]
    PairPending,
    #[serde(rename = "pair.done")]
    PairDone { device_id: String, permissions: Vec<Permission> },
    #[serde(rename = "auth.ok")]
    AuthOk {
        device_id: String,
        permissions: Vec<Permission>,
        /// Current `host:port` addresses of the computer, local network first.
        /// Clients remember them to switch between networks.
        addresses: Vec<String>,
    },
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
    Remote(Box<Remote>),
    Run(RunReport),
}

impl Reply {
    pub fn is_empty(&self) -> bool {
        matches!(self, Reply::Empty)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    fn volume_changes_are_checked() {
        let ok = |level, delta, mute| VolumeChange { level, delta, mute }.validate().is_ok();
        assert!(ok(Some(1.0), None, None) && ok(None, Some(-0.1), None) && ok(None, None, Some(Mute::On)));
        assert!(!ok(None, None, None) && !ok(Some(0.1), Some(0.1), None));
        assert!(!ok(Some(1.5), None, None) && !ok(Some(f64::NAN), None, None));
    }
}
