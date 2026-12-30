# RemoteAnything

Control your computer from your phone: mouse, keyboard, media, volume, power
and your own remotes. Free and open source, with nothing behind a payment.

Linux with KDE Plasma on Wayland is the first target. The phone uses a web page
that the computer serves itself. That page is being written; so far there are
the computer side and a small command line client.

| | |
|---|---|
| [docs/SETUP.md](docs/SETUP.md) | installing, pairing, what needs the administrator |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | messages, pairing, TypeScript types |
| [docs/WEB.md](docs/WEB.md) | the web client: how it is served, what protects against what |
| [docs/REMOTES.md](docs/REMOTES.md) | writing remotes and scripts, approval |
| [docs/CATALOGUE.md](docs/CATALOGUE.md) | the ready-made remotes and what they control |
| [docs/INPUT.md](docs/INPUT.md) | why uinput, how typing works |
| [docs/PLAN.md](docs/PLAN.md) | milestones |

## Status

Tried on KDE Plasma 6.8 on Wayland: pairing, mouse, keyboard including Czech,
media, volume, remotes, MCP. Power actions were only tried as dry runs.
Missing: web client, Windows, macOS. The agent already offers files, the screen,
Wake on LAN and links, but nothing shows them yet.

## Install

```sh
./install.sh
```

## Parts

| Crate | Job |
|---|---|
| `crates/protocol` | messages, pairing maths, remote format |
| `crates/daemon` | `remoteanythingd`, the agent on the computer |
| `crates/cli` | `ractl`: pairing window, devices, approvals, check, test client |
| `crates/mcp` | `remoteanything-mcp`, lets an assistant use and draft remotes |

## Licence

MIT
