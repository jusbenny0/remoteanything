//! Prints the JSON Schema of the wire protocol; see docs/PROTOCOL.md.

use remoteanything_protocol::message::{Envelope, ServerMessage};
use schemars::JsonSchema;

/// Root that names both directions, so generators emit one file.
#[derive(JsonSchema)]
#[allow(dead_code)]
struct RemoteAnythingProtocol {
    client_message: Envelope,
    server_message: ServerMessage,
}

fn main() {
    let schema = schemars::schema_for!(RemoteAnythingProtocol);
    println!("{}", serde_json::to_string_pretty(&schema).expect("schema serialises"));
}
