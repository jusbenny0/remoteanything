# Windows

Windows 10 and 11, x86_64.

## Files and the local channel

| | |
|---|---|
| Files | `%LOCALAPPDATA%\RemoteAnything` with `config`, `state` and `run`; only the user and the system itself may open them |
| With `--root DIR` | everything below `DIR` |
| For the person at the computer | `\\.\pipe\remoteanything-<SID>-host` |
| For assistants | `\\.\pipe\remoteanything-<SID>-agent` |

`<SID>` is that of the user, as `whoami /user` shows it. With `--root` the names
have one more part, so that several agents do not meet.

What is said there is the same as on the Unix sockets: one JSON object per line,
`HostRequest` in and `LocalReply` out, see `crates/protocol/src/local.rs`. Rust
programs use `Dirs` and `Local` of `crates/local`, which work on both systems:

```rust
let mut agent = Local::connect(&Dirs::new(None)?.host_socket()).await?;
let status = agent.call(&HostRequest::Status).await?;
```

A pairing window belongs to the connection that opened it. It closes when that
connection ends, so the program keeps one open for `pair_open`, `pair_wait` and
`pair_decide`.

Anybody on the computer could make a pipe of any free name. So the agent lets
only its own user in, refuses the network and does not start if the name is
taken, and a program has to check that the pipe belongs to its own user before
it sends anything. `Local::connect` does that.
