# Documentation

## Using it

| | |
|---|---|
| [Setup](SETUP.md) | installing, the window, connecting phones, permissions, lights, settings, updates, removing |
| [Using it](USING.md) | everything on the phone: mouse, keyboard, remotes, files, settings |
| [Away from home](TAILSCALE.md) | step by step with Tailscale, on the computer and the phone |
| [Troubleshooting](TROUBLESHOOTING.md) | the phone does not reach the computer, warnings, firewall |
| [Ready-made remotes](CATALOGUE.md) | which there are and what they need |
| [Android app](ANDROID.md) | installing it, what it adds to the browser, building it |
| [Your own remotes](REMOTES.md) | the file format, scripts, approval, assistants |

## How it works

| | |
|---|---|
| [Web client](WEB.md) | how the page is served, and what protects against what |
| [Mouse and keyboard](INPUT.md) | why uinput, how typing works |
| [Windows](WINDOWS.md) | the agent on Windows, still being written |
| [Protocol](PROTOCOL.md) | messages, pairing, types for TypeScript |
| [Plan](PLAN.md) | what is done and what is missing |

## Parts of the source

| | |
|---|---|
| `crates/protocol` | messages, pairing maths, format of remotes |
| `crates/daemon` | `remoteanythingd`, the agent that runs on the computer |
| `crates/cli` | `ractl`, the command for pairing, devices, approvals and checks |
| `crates/window` | the window and the icon next to the clock |
| `crates/local` | how programs on the same computer reach the agent |
| `crates/mcp` | `remoteanything-mcp`, lets an assistant use and draft remotes |
| [`apps/web`](../apps/web/README.md) | the page on the phone |
| `apps/android` | the Android app |
| `remotes` | the ready-made remotes |

The pictures in `images` come from the real client with a pretended computer.
`npm run readme` in `apps/web` makes them again.
