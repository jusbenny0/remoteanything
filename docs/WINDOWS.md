# Windows

For Windows 10 and 11, x86_64. **It is still being written,** and there is nothing to
install yet. This page is for people who work on it.

## Files and the local channel

| | |
|---|---|
| Files | `%LOCALAPPDATA%\RemoteAnything` with `config`, `state` and `run`; only the user and the system itself may open them |
| With `--root DIR` | everything below `DIR` |
| For the person at the computer | a named pipe, its name is in `run\host.pipe` |
| For assistants | the same in `run\agent.pipe` |

The pipes get new names at every start of the agent, because anybody on the
computer could take a name that is known before.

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

Everybody on the computer sees which pipes there are. So the agent lets only its
own user in and refuses the network, and a program has to check that the pipe
belongs to its own user before it sends anything. `Local::connect` does all of
that.

## Updates

A release has no programs for Windows yet. The agent does not look for one there
and does not offer updates to phones.
