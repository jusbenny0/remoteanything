//! MCP server on stdin and stdout. It only uses the daemon's `agent.sock`,
//! which offers no way to approve anything.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use remoteanything_client::host::Local;
use remoteanything_daemon::files::Dirs;
use remoteanything_protocol::local::{AgentRequest, LocalReply};
use remoteanything_protocol::message::Permission;
use remoteanything_protocol::remote::{Action, Control, FORMAT_VERSION, Interpreter, Remote, Row};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Protocol revisions this server works with, newest first.
const REVISIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "RemoteAnything remotes are panels of buttons that control the user's computer. \
You can run approved remotes and draft new ones. Everything you create or change stays disabled until the \
user reviews it on the computer with `ractl approve <id>`; you cannot approve it yourself, so tell the user \
the command and stop there. Prefer the narrowest actions: keys, media, volume and launch before command and script.";

#[derive(Deserialize)]
struct RunArgs {
    remote: String,
    control: String,
    value: Option<remoteanything_protocol::remote::Value>,
}

#[derive(Deserialize)]
struct ShowArgs {
    remote: String,
}

#[derive(Deserialize)]
struct ScriptArgs {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    interpreter: Interpreter,
    source: String,
    #[serde(default = "half_a_minute")]
    timeout_s: u16,
}

fn half_a_minute() -> u16 {
    30
}

fn tools() -> Value {
    let remote = serde_json::to_value(schemars::schema_for!(Remote)).expect("schema serialises");
    let id = json!({"type": "string", "description": "ID of the remote"});
    json!([
        {
            "name": "list_remotes",
            "description": "Lists all remotes with their permissions and whether the user approved them.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "show_remote",
            "description": "Returns the TOML definition of a remote, including the IDs of its buttons.",
            "inputSchema": {"type": "object", "properties": {"remote": id}, "required": ["remote"]},
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "run_remote",
            "description": "Uses one control of an approved remote. This acts on the real computer.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "remote": id,
                    "control": {"type": "string", "description": "ID of the control"},
                    "value": {
                        "type": ["boolean", "number", "string"],
                        "description": "For a toggle, slider, list or field; not for a button"
                    }
                },
                "required": ["remote", "control"]
            },
            "annotations": {"destructiveHint": true, "openWorldHint": true}
        },
        {
            "name": "create_remote",
            "description": "Drafts a remote. It stays disabled until the user approves it on the computer. \
                            Can replace an earlier draft, but nothing the user wrote or approved.",
            "inputSchema": remote,
            "annotations": {"destructiveHint": false}
        },
        {
            "name": "create_script",
            "description": "Drafts a remote with a single button, called `run`, that runs a script. \
                            It stays disabled until the user approves it on the computer.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {"type": "string", "description": "Lowercase letters, digits and dashes"},
                    "name": {"type": "string"},
                    "description": {"type": "string"},
                    "interpreter": {"enum": ["sh", "bash", "python3"]},
                    "source": {"type": "string"},
                    "timeout_s": {"type": "integer", "minimum": 1, "maximum": 600, "default": 30}
                },
                "required": ["id", "name", "interpreter", "source"]
            },
            "annotations": {"destructiveHint": false}
        },
        {
            "name": "run_log",
            "description": "Shows the latest runs of remotes: when, who, what and whether it worked.",
            "inputSchema": {"type": "object", "properties": {"limit": {"type": "integer", "default": 20}}},
            "annotations": {"readOnlyHint": true}
        }
    ])
}

fn script(args: ScriptArgs) -> Remote {
    let ScriptArgs { id, name, description, interpreter, source, timeout_s } = args;
    let run = Control::Button {
        id: "run".into(),
        label: name.clone(),
        icon: None,
        width: 1,
        actions: vec![Action::Script { interpreter, source, timeout_s }],
        repeat: false,
        hold: None,
    };
    Remote {
        format: FORMAT_VERSION,
        id,
        name,
        description,
        icon: None,
        apps: Default::default(),
        focus: false,
        permissions: BTreeSet::from([Permission::Command]),
        http_hosts: BTreeSet::new(),
        rows: vec![Row { more: false, controls: vec![run] }],
        translations: Default::default(),
    }
}

/// Translates a tool call into a request for the daemon.
fn request(name: &str, args: Value) -> Result<AgentRequest> {
    Ok(match name {
        "list_remotes" => AgentRequest::Remotes,
        "show_remote" => {
            AgentRequest::RemoteShow { remote: serde_json::from_value::<ShowArgs>(args)?.remote }
        }
        "run_remote" => {
            let RunArgs { remote, control, value } = serde_json::from_value(args)?;
            AgentRequest::RemoteRun { remote, control, value }
        }
        "create_remote" => AgentRequest::RemoteCreate { remote: Box::new(serde_json::from_value(args)?) },
        "create_script" => {
            AgentRequest::RemoteCreate { remote: Box::new(script(serde_json::from_value(args)?)) }
        }
        "run_log" => AgentRequest::Log { limit: args["limit"].as_u64().unwrap_or(20) as usize },
        _ => bail!("unknown tool {name:?}"),
    })
}

async fn call(socket: &Path, name: &str, args: Value) -> Result<String> {
    let creating = name.starts_with("create_");
    let request = request(name, args)?;
    // A connection per call: the daemon may have been restarted meanwhile.
    Ok(match Local::connect(socket).await?.call(&request).await? {
        LocalReply::Remotes(r) => serde_json::to_string_pretty(&r)?,
        LocalReply::Log(l) => serde_json::to_string_pretty(&l)?,
        LocalReply::Run(r) => format!("{} step(s) done\n{}", r.steps, r.output),
        LocalReply::Remote { toml, .. } if creating => {
            let id = Remote::from_toml(&toml).map(|r| r.id).unwrap_or_default();
            format!(
                "Saved {id:?} as a draft. It is DISABLED until the user reviews it on the computer with:\n\
                 ractl approve {id}\n\n{toml}"
            )
        }
        LocalReply::Remote { toml, approved, .. } => format!("# approved: {approved}\n{toml}"),
        other => bail!("unexpected answer from the agent: {other:?}"),
    })
}

/// Answers one JSON-RPC message; notifications get no answer.
async fn answer(socket: &Path, line: &str) -> Option<Value> {
    let error = |id: Value, code: i32, message: String| {
        Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
    };
    let message: Value = match serde_json::from_str(line) {
        Ok(m) => m,
        Err(e) => return error(Value::Null, -32700, e.to_string()),
    };
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match message["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let wanted = params["protocolVersion"].as_str().unwrap_or_default();
            let revision = REVISIONS.into_iter().find(|r| *r == wanted).unwrap_or(REVISIONS[0]);
            json!({
                "protocolVersion": revision,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "remoteanything", "version": env!("CARGO_PKG_VERSION")},
                "instructions": INSTRUCTIONS
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let args = match &params["arguments"] {
                Value::Null => json!({}),
                a => a.clone(),
            };
            let result = call(socket, params["name"].as_str().unwrap_or_default(), args).await;
            let failed = result.is_err();
            let text = result.unwrap_or_else(|e| format!("{e:#}"));
            json!({"content": [{"type": "text", "text": text}], "isError": failed})
        }
        other => return error(id, -32601, format!("method {other:?} is not supported")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let root = match (args.next(), args.next()) {
        (None, _) => None,
        (Some(flag), Some(dir)) if flag == "--root" => Some(PathBuf::from(dir)),
        _ => bail!("usage: remoteanything-mcp [--root DIR]"),
    };
    let socket = Dirs::new(root.as_deref())?.agent_socket();
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut out = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = answer(&socket, &line).await {
            out.write_all(format!("{reply}\n").as_bytes()).await?;
            out.flush().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn ask(line: &str) -> Option<Value> {
        answer(Path::new("/nonexistent"), line).await
    }

    #[tokio::test]
    async fn negotiates_the_revision() {
        let init = |v: &str| {
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": v}})
                .to_string()
        };
        assert_eq!(ask(&init("2025-06-18")).await.unwrap()["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(ask(&init("1999-01-01")).await.unwrap()["result"]["protocolVersion"], REVISIONS[0]);
    }

    #[tokio::test]
    async fn follows_json_rpc() {
        assert!(ask(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).await.is_none());
        assert_eq!(ask("nonsense").await.unwrap()["error"]["code"], -32700);
        let unknown = ask(r#"{"jsonrpc":"2.0","id":"a","method":"nope"}"#).await.unwrap();
        assert_eq!((&unknown["id"], &unknown["error"]["code"]), (&json!("a"), &json!(-32601)));
        let call = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_remotes"}}"#;
        assert_eq!(ask(call).await.unwrap()["result"]["isError"], true, "the daemon is not running");
    }

    #[test]
    fn scripts_become_valid_remotes_and_nothing_can_approve() {
        let args = json!({"id": "hi", "name": "Hi", "interpreter": "sh", "source": "echo hi"});
        let AgentRequest::RemoteCreate { remote } = request("create_script", args).unwrap() else { panic!() };
        remote.validate().unwrap();
        assert!(request("approve", json!({})).is_err());
        assert!(!tools().as_array().unwrap().iter().any(|t| t["name"].as_str().unwrap().contains("approve")));
    }
}
