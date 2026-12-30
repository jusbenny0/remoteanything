# RemoteAnything

Control your computer from your phone: mouse, keyboard, media, volume, power
and your own remotes. Free and open source, with nothing behind a payment.

## Install

On the computer, in a terminal, as yourself and not as root:

```sh
curl -fsSL https://github.com/jusbenny0/remoteanything/releases/latest/download/install.sh | sh
```

It asks which network is your home and at most once for your password, then
shows a QR code. Scan it with the camera of the phone. Nothing is installed on
the phone: it opens a page that the computer serves itself.

Linux with KDE Plasma on Wayland is the first target. The ready made programs
are for x86_64 with glibc 2.35 or newer: Fedora, Arch, Debian from 12, Ubuntu
from 22.04. [docs/SETUP.md](docs/SETUP.md) has the rest:
building it yourself, what the password is for, removing it.

## Documentation

| | |
|---|---|
| [docs/SETUP.md](docs/SETUP.md) | installing, pairing, what needs the administrator |
| [docs/WINDOWS.md](docs/WINDOWS.md) | the agent on Windows |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | messages, pairing, TypeScript types |
| [docs/WEB.md](docs/WEB.md) | the web client: how it is served, what protects against what |
| [docs/ANDROID.md](docs/ANDROID.md) | the Android app, an optional shell that pins the certificate |
| [docs/REMOTES.md](docs/REMOTES.md) | writing remotes and scripts, approval |
| [docs/CATALOGUE.md](docs/CATALOGUE.md) | the ready-made remotes and what they control |
| [docs/INPUT.md](docs/INPUT.md) | why uinput, how typing works |
| [docs/PLAN.md](docs/PLAN.md) | milestones |

## Status

Tried on KDE Plasma 6.8 on Wayland: pairing, mouse, keyboard including Czech,
media, volume, remotes, MCP. Power actions were only tried as dry runs.
Windows is in the works and was only tried by automatic tests, see
[docs/WINDOWS.md](docs/WINDOWS.md). Missing: macOS.

## Parts

| Crate | Job |
|---|---|
| `crates/protocol` | messages, pairing maths, remote format |
| `crates/local` | how programs on the same computer reach the agent |
| `crates/daemon` | `remoteanythingd`, the agent on the computer |
| `crates/cli` | `ractl`: pairing window, devices, approvals, check, test client |
| `crates/mcp` | `remoteanything-mcp`, lets an assistant use and draft remotes |

## Licence

MIT
