//! Everything a RemoteAnything client and server must agree on.
//!
//! The wire format is described for other implementations in `docs/PROTOCOL.md`.

pub mod computer;
pub mod handshake;
pub mod keys;
pub mod local;
pub mod message;
pub mod remote;

/// Version of the wire protocol implemented by this crate.
pub const PROTOCOL_VERSION: u32 = 1;
/// Default TCP port of the daemon.
pub const DEFAULT_PORT: u16 = 9797;
/// DNS-SD service type.
pub const SERVICE_TYPE: &str = "_remoteanything._tcp";
/// Largest WebSocket message either side accepts.
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;
/// Longest text accepted by a single `text.type`, in characters.
pub const MAX_TEXT_CHARS: usize = 4096;
