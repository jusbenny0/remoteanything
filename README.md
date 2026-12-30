# RemoteAnything

RemoteAnything turns your phone into a remote control for your computer.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/phone-dark.webp">
  <img src="docs/images/phone-light.webp" alt="Three screens on a phone: the list of remotes, the remote for VLC, and a music player with volume">
</picture>

## What it does

- **Mouse and keyboard.** Move the pointer with a finger, scroll with two, and
  type with the keyboard of the phone.
- **Music and films.** Play, pause, skip and change the volume.
- **Remotes for your programs.** 72 come with it, for example for VLC, Firefox
  and LibreOffice Impress. You can make your own on the phone.
- **The computer itself.** Start programs, switch windows, send files both ways,
  copy text between the two, see the screen, lock it or shut it down.

It is free and open source. There is no account and no paid version. Nothing is
installed on the phone: it opens a page that your computer serves.

## Install

1. **On the computer**, open a terminal and run this as yourself, not as root:

   ```sh
   curl -fsSL https://github.com/jusbenny0/remoteanything/releases/latest/download/install.sh | sh
   ```

2. **A window opens.** Choose your home network. It may ask for your password
   once.
3. **Choose *Connect a phone*** and scan the code with the camera of the phone, which has to be on the
   same Wi-Fi. The browser warns once; [this is why](docs/TROUBLESHOOTING.md#the-browser-warns-about-the-certificate).
   Then confirm the phone on the computer.

To connect another phone later, open RemoteAnything from the menu of applications. The phone tells you when there
is a new version and installs it if you agree. To remove everything, run
`remoteanything-uninstall`.

## Where it works today

| | Does it work? |
|---|---|
| Linux with KDE Plasma on Wayland | Yes. It is made and tried here. |
| Linux with another desktop | Partly, and not tried much. Switching windows, logging out and noticing which program you use need Plasma. Typing needs [one setting](docs/SETUP.md#settings). |
| Windows | Not yet. The part for Windows is [being written](docs/WINDOWS.md), and there is nothing to install. |
| macOS | No. |
| Android phone | Yes, in the browser. So far only first tries. An [app](docs/ANDROID.md) is in the source, but not ready to download. |
| iPhone | Not tried. Safari may refuse the connection without [a certificate from Tailscale](docs/TAILSCALE.md#without-the-browser-warning). |

The ready-made programs need a 64-bit Intel or AMD computer with Fedora, Arch,
Debian 12 or newer, or Ubuntu 22.04 or newer. You have to be logged in on the
computer, and it must not be asleep.

This is a young project. The latest release is 0.1.0; the pictures show 0.2.0,
which is being prepared.

## Security

A phone can connect only after you allow it on the computer, and `ractl revoke`
removes it at once. The connection is encrypted, and the computer listens only in
the networks you chose as home and on Tailscale, never on the open internet. A
connected phone can do almost everything you can do at the keyboard, so connect
only your own, and do it at home.

## More

- [Control it away from home](docs/TAILSCALE.md)
- [When something does not work](docs/TROUBLESHOOTING.md)
- [Updates](docs/SETUP.md#updates)
- [Installing, settings and removing in detail](docs/SETUP.md)
- [Ready-made remotes](docs/CATALOGUE.md) and [making your own](docs/REMOTES.md)
- [All documentation](docs/README.md), also for developers

Licence: [MIT](LICENSE)
