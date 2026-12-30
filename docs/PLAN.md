# Plan

## Rules

1. Nothing is behind a payment. No ads.
2. Pairing is required. Each device has its own key and can be revoked.
3. The agent listens in the networks chosen as home and on Tailscale only, never
   on a public address.
4. Remotes and scripts created through MCP stay disabled until approved on the
   computer.
5. Linux on Wayland is a first-class target. Windows and macOS follow.

## Done

| Part | |
|---|---|
| Agent | pairing, mouse, keyboard, media, volume, power, applications, windows, programs, files, clipboard, screen, Wake on LAN |
| Lights | Tuya lights in the home network and all lights of Home Assistant; not tried with a real bulb |
| Web client | all of this on the phone, light and dark, six colours, English and Czech |
| Remotes | the format, 72 ready-made ones, an editor on the phone, scripts with approval |
| Links | a button as a link, QR code or NFC tag |
| Assistants | use remotes and draft new ones over MCP |
| Installing | packages for Fedora, Debian and Ubuntu, or one command; ready-made programs for x86_64 Linux |
| Window | choosing the home network, connecting phones and what each may do, checking what is wrong; an icon next to the clock |
| Updates | the agent finds and installs signed releases, and goes back if one does not start; one tap on the phone. Not tried with a real release yet |
| Android app | checks the certificate of the computer, one pairing for home and Tailscale, finds a changed address, volume buttons |

"Done" means that it is in the program and has tests. What was tried on a real
computer is KDE Plasma 6.8 on Wayland: pairing, mouse, keyboard including Czech,
media, volume, remotes and MCP. Power actions were only tried as dry runs.

## Missing

- Windows, which is being written, and macOS.
- Ready-made programs for Linux on computers other than x86_64.
- Trying it on iPhones, on desktops other than Plasma, and with a real certificate
  from Tailscale.
- What a page in a browser cannot do, so it needs the app: widgets, tiles in the
  quick settings, a remote floating over other apps, infrared, a watch.

## Goal for the setup

From the download to a moving pointer in under two minutes, without typing an
address. This was not measured yet.
