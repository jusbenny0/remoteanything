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

/// What is not there is left out in messages, never `null`.
fn without_null(schema: &mut serde_json::Value) {
    let is_null = |s: &serde_json::Value| s["type"] == "null";
    if let Some(all) = schema.as_object_mut() {
        if let Some(serde_json::Value::Array(types)) = all.get_mut("type") {
            types.retain(|t| t != "null");
            if let [only] = types.as_slice() {
                all["type"] = only.clone();
            }
        }
        if let Some(serde_json::Value::Array(any)) = all.get_mut("anyOf") {
            any.retain(|s| !is_null(s));
            if let [serde_json::Value::Object(only)] = any.as_mut_slice() {
                let only = std::mem::take(only);
                all.remove("anyOf");
                all.extend(only);
            }
        }
        all.values_mut().for_each(without_null);
    } else if let Some(all) = schema.as_array_mut() {
        all.iter_mut().for_each(without_null);
    }
}

fn main() {
    let mut schema = schemars::schema_for!(RemoteAnythingProtocol).to_value();
    without_null(&mut schema);
    // Keeps the usual order of the keywords.
    let schema = schemars::Schema::try_from(schema).expect("still a schema");
    println!("{}", serde_json::to_string_pretty(&schema).expect("schema serialises"));
}
