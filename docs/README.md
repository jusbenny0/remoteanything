# Documentation

## Using it

| | |
|---|---|
| [Setup](SETUP.md) | installing, connecting phones, permissions, settings, removing |
| [Away from home](TAILSCALE.md) | step by step with Tailscale, on the computer and the phone |
| [Troubleshooting](TROUBLESHOOTING.md) | the phone does not reach the computer, warnings, firewall |
| [Ready-made remotes](CATALOGUE.md) | which there are and what they need |
| [Your own remotes](REMOTES.md) | the file format, scripts, approval, assistants |

## How it works

| | |
|---|---|
| [Web client](WEB.md) | how the page is served, and what protects against what |
| [Mouse and keyboard](INPUT.md) | why uinput, how typing works |
| [Protocol](PROTOCOL.md) | messages, pairing, types for TypeScript |
| [Plan](PLAN.md) | what is done and what is missing |

## Parts of the source

| | |
|---|---|
| `crates/protocol` | messages, pairing maths, format of remotes |
| `crates/daemon` | `remoteanythingd`, the agent that runs on the computer |
| `crates/cli` | `ractl`, the command for pairing, devices, approvals and checks |
| `crates/mcp` | `remoteanything-mcp`, lets an assistant use and draft remotes |
| [`apps/web`](../apps/web/README.md) | the page on the phone |
| `remotes` | the ready-made remotes |

The pictures in `images` come from the real client with a pretended computer.
`npm run readme` in `apps/web` makes them again.
