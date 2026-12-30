//! JSON lines spoken on the daemon's local Unix sockets.
//!
//! `host.sock` belongs to the person at the computer: pairing, devices,
//! approving remotes. `agent.sock` is for assistants (the MCP server) and
//! cannot approve anything.

use std::collections::BTreeMap;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::light::{FoundLight, Lights, Secret};
use crate::message::{PairMethod, Permission, RunReport};
use crate::remote::{CatalogueEntry, Remote, RemoteSummary, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HostRequest {
    Status,
    /// Opens the pairing window, replacing an earlier one.
    PairOpen {
        method: PairMethod,
        /// Address or own name for the code, else the most useful one.
        #[serde(default)]
        address: Option<String>,
    },
    /// Waits for a device to ask, or for the window to close.
    PairWait,
    /// Checks the typed digits for `pin`. Wrong ones refuse the device; after
    /// right ones it still waits for `pair_decide` with the same digits.
    PairCheck {
        device_id: String,
        code: String,
    },
    PairDecide {
        device_id: String,
        accept: bool,
        /// For `pin`: the digits the person read from the device and typed.
        #[serde(default)]
        code: String,
        /// Also allow what a new device does not get by itself.
        #[serde(default)]
        sensitive: bool,
    },
    PairClose,
    Devices,
    Revoke {
        device_id: String,
    },
    /// Gives permissions to a device or takes them away.
    Permit {
        device_id: String,
        permissions: Vec<Permission>,
        allowed: bool,
    },
    Remotes,
    /// Names of the devices that saved remotes, by the ID of the remote.
    RemoteAuthors,
    RemoteShow {
        remote: String,
    },
    /// Installs a remote file. It still has to be approved.
    RemoteImport {
        toml: String,
    },
    /// Approves exactly the content with this hash.
    RemoteApprove {
        remote: String,
        hash: String,
    },
    RemoteDisable {
        remote: String,
    },
    /// The remotes that come with the agent.
    Catalogue,
    /// Lets devices use them, or not.
    CatalogueAllow {
        allowed: bool,
    },
    /// The lights that phones with the permission control, and whether they answer.
    Lights,
    /// Listens for a few seconds for lights of the Tuya kind in the network.
    LightsFind,
    /// Adds a light of the Tuya kind, or gives a known one a new key. Only if it
    /// answers. What is left out is found by listening.
    LightAdd {
        name: String,
        device: String,
        key: Secret,
        #[serde(default)]
        address: Option<String>,
        #[serde(default)]
        version: Option<String>,
    },
    LightRemove {
        light: String,
    },
    /// Uses every light of a Home Assistant, instead of an earlier one. Only if
    /// it answers.
    HomeAssistantSet {
        address: String,
        token: Secret,
    },
    HomeAssistantRemove,
    Log {
        limit: usize,
    },
    /// Ends the agent and with it every connection, until somebody starts it or
    /// the next login.
    Quit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AgentRequest {
    Remotes,
    RemoteShow {
        remote: String,
    },
    RemoteRun {
        remote: String,
        control: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
    },
    /// Creates a remote, or replaces one that an assistant made and nobody approved yet.
    RemoteCreate {
        remote: Box<Remote>,
    },
    Log {
        limit: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalReply {
    Done,
    Error(String),
    Status(Status),
    PairingOpen {
        /// Contents of the QR code, only for `qr`.
        uri: Option<String>,
        /// `host:port` that the code leads to.
        address: String,
        /// Browsers accept the certificate there without a warning.
        #[serde(default)]
        trusted: bool,
        /// Where else the computer can be reached.
        others: Vec<String>,
        fingerprint: String,
        seconds: u64,
    },
    PairingAsk(PairingAsk),
    PairingClosed,
    Devices(Vec<Device>),
    Remotes(Vec<RemoteSummary>),
    RemoteAuthors(BTreeMap<String, String>),
    Remote {
        toml: String,
        /// Hash of the definition and the watched files.
        hash: String,
        approved: bool,
        /// It works although nobody approved it.
        #[serde(default)]
        unreviewed: bool,
        /// Programs and scripts of the user that the remote runs. Changing
        /// one withdraws the approval.
        watched: Vec<String>,
    },
    Catalogue {
        /// `None` until a person has decided.
        allowed: Option<bool>,
        /// `on` as it is, or would be if they were allowed.
        remotes: Vec<CatalogueEntry>,
        /// Files used instead of one that comes with the agent.
        #[serde(default)]
        replaced: Vec<String>,
    },
    Lights(Lights),
    LightsFound(Vec<FoundLight>),
    Run(RunReport),
    Log(Vec<LogEntry>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub server_name: String,
    pub server_id: String,
    pub fingerprint: String,
    pub listening: Vec<String>,
    /// Addresses in the networks where it should listen but cannot.
    #[serde(default)]
    pub closed: Vec<IpAddr>,
    pub connected_devices: usize,
    /// Why keyboard and mouse do not work, if they do not.
    pub input_problem: Option<String>,
    pub discovery_problem: Option<String>,
    /// Why the certificate for the Tailscale name is missing, if it is wanted.
    #[serde(default)]
    pub certificate_problem: Option<String>,
    /// Why nobody in the local network can connect, if that is so.
    #[serde(default)]
    pub local_problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PairingAsk {
    pub device_id: String,
    pub device_name: String,
    pub method: PairMethod,
    /// The number that the device shows too, only for `qr`. For `pin` it is left
    /// out on purpose: there it has to be typed.
    #[serde(default)]
    pub code: Option<String>,
    pub peer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// Ed25519 public key, base64url.
    pub key: String,
    pub permissions: Vec<Permission>,
    /// Seconds since the Unix epoch.
    pub paired_at: u64,
}

/// One use of a remote or of a power action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogEntry {
    pub time: u64,
    /// `device:<id> <name>` or `mcp`.
    pub actor: String,
    /// `remote/control`, or `power/<action>`.
    pub target: String,
    pub ok: bool,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}
