# Windows

Windows 10 and 11, x86_64. The tests run on Windows Server in GitHub Actions, on
its own desktop without a person. Nobody has tried it on a real computer yet.

## Running

`remoteanythingd.exe` runs in the desktop session of the user, never as a
service: a service cannot see the desktop. It needs no administrator.

| | |
|---|---|
| `remoteanythingd` | runs until somebody ends it, without a window; a second one ends at once |
| `remoteanythingd --autostart on` or `off` | start at login, a value under `HKCU\...\CurrentVersion\Run` |
| `remoteanythingd --quit` | ends the running agent and waits for that, for example before an update |
| `ractl doctor` | says what is missing |
| `%LOCALAPPDATA%\RemoteAnything\state\agent.log` | what it has to say when it was not started from a console |

## Networks

The agent listens in networks that Windows calls private, and over Tailscale.
Windows treats a new network as public until somebody says otherwise (Settings,
Network & internet, the network, Private). A network can also be allowed by its
ID in `config\home-networks`, one per line. The firewall has to let TCP port 9797
in for `remoteanythingd.exe`, in private networks only. The agent itself never
changes the firewall or the kind of a network.

## What works

| | |
|---|---|
| Mouse, wheel, keys | yes; shortcuts follow the layout of the window in front |
| Text | any character, also emoji, whatever the layout is |
| Windows | list, focus, close, minimize, maximize; full screen through F11, with an error if the application does not know it. No list of virtual desktops, but there is a remote with their shortcuts |
| Applications | everything in the Start menu, with pictures |
| Files, clipboard | yes |
| Picture of the screen | yes, after somebody at the computer has said yes once. A banner says who sees it |
| Commands | programs on `PATH`; `sh` only if it is installed, `python3` also means `python` |

The agent does not offer groups of requests that do not work yet, so clients do
not show them.

## What Windows does not allow

- **Windows that run as administrator.** Input for them would be dropped. The
  agent looks first and answers with an error.
- **The question for permission of Windows (UAC), the lock screen and
  Ctrl+Alt+Del.** They are on a desktop of their own. A device sees and presses
  nothing there, and the picture of the screen ends when it is locked.
- **Full screen games** may read the mouse in ways that ignore other programs.

While the question about the picture of the screen is open, no device can press
anything, so that none can answer it itself.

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
