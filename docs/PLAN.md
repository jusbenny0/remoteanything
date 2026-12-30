# Plan

## Parts

| Part | Built with | Job |
|---|---|---|
| Agent | Rust | Runs on the computer: input, media, power, files, screen, scripts, remotes, MCP |
| Protocol | WebSocket over TLS, versioned messages | One protocol for phone, web and MCP |
| Web client | HTML and TypeScript, served by the agent | Interface, connection, remotes, editor; see [WEB.md](WEB.md) |
| Remotes | Text definition plus optional script | The same format for built-in and user remotes |

## Rules

1. Nothing is behind a payment. No ads.
2. Pairing is required. Each device has its own key and can be revoked.
3. The agent listens in the networks chosen as home and on Tailscale only, never on a public address.
4. Remotes and scripts created through MCP stay disabled until approved on the computer.
5. Linux on Wayland is a first-class target. Windows and macOS follow.

## Easy setup

Goal: from download to moving the mouse in under two minutes, with no address or port to type. Not measured yet; building from source alone takes minutes, so this needs ready made programs for the common distributions.

1. Install the agent with one package or one command. It asks for the administrator password at most once (input permission) and offers to start at login.
2. The agent opens a window with a QR code. The code carries a one-time pairing secret, the agent's key fingerprint and one address: the Tailscale name if browsers trust its certificate, else the local one. `ractl pair` shows the same in a terminal.
3. The phone scans the code and shows a working touchpad straight away.

- A native app tries the local network first and Tailscale second, and switches on its own when the network changes. The web client cannot, it belongs to the address it was opened from; see [WEB.md](WEB.md).
- In a native app, computers on the same network appear by themselves. Typing an address stays as a fallback, also for subnet routes.
- When something fails, a check names the exact cause (firewall, input permission, different network, Tailscale off) and offers a fix.
- Remotes for apps installed on the computer are suggested after pairing.
- Setup for Claude is one command to copy, shown in the agent.

## Features to cover

Mouse with multi-touch gestures, keyboard, extended keyboard (Ctrl, Alt, Super, F-keys), media, volume, power, file manager, screen mirroring, task manager, launcher, 70+ remotes for individual apps, custom remotes, floating remotes over other apps, widgets, quick actions in notifications and quick settings, voice commands, NFC actions, IR actions (phones with an IR blaster), Wake on LAN, automatic discovery, Tailscale and subnet routes, Wear OS, Tasker, light and dark theme.

## Milestones

1. **Agent core:** pairing, mouse, keyboard, media, volume, power; tested on KDE Wayland.
2. **Web client:** design, connection, basic remotes.
3. **Remotes and scripts:** format, editor, app remotes, launcher, files, screen mirroring.
4. **System features:** widgets, tiles, floating remotes, NFC, IR, voice, Wake on LAN, Wear OS, Tasker.
5. **MCP:** use remotes, create remotes and scripts with approval.
6. **Windows, macOS, iOS.**
