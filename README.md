# RemoteAnything

RemoteAnything turns your phone into a remote control for your computer.

<img src="docs/images/room.svg" width="100%" alt="A small room in pixels: a phone starts a film on the computer, turns it up and switches the computer off, and the cat wakes up">

## What it does

- **Mouse and keyboard.** Move the pointer with a finger, scroll with two, and
  type with the keyboard of the phone.
- **Music and films.** Play, pause, skip and change the volume.
- **Remotes for your programs.** 72 come with it, for example for VLC, Firefox
  and LibreOffice Impress. The list shows those for the programs you have, and
  general ones are under *More remotes*. You can make your own on the phone.
- **The computer itself.** Start programs, switch windows, send files both ways,
  copy text between the two, see the screen, lock it or shut it down.
- **Lights at home.** Turn them on, dim them and change their colour, through Home
  Assistant or straight to lights that work with Tuya. [Set them up](docs/SETUP.md#lights)
  on the computer first. Not tried with a real bulb yet.

It is free and open source. There is no account and no paid version. Nothing has
to be installed on the phone: it opens a page that your computer serves. For
Android there is also [an app](docs/ANDROID.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/phone-dark.webp">
  <img src="docs/images/phone-light.webp" alt="Three screens on a phone: the list of remotes, the remote for VLC, and a music player with volume">
</picture>

## Install

You need a computer with Linux and a phone on the same Wi-Fi.

### Without a terminal

1. **Download the package** on the computer:
   - [for Fedora](https://github.com/jusbenny0/remoteanything/releases/latest/download/remoteanything-x86_64.rpm) (`.rpm`)
   - [for Debian and Ubuntu](https://github.com/jusbenny0/remoteanything/releases/latest/download/remoteanything-amd64.deb) (`.deb`)
2. **Open the file** with a double click and install it. The system may say that it
   does not know where the package comes from, because it is not signed.
   [How to check it](docs/SETUP.md#signatures).
3. **Open RemoteAnything** from the menu of applications. Choose your home network,
   then *Continue*. It may ask for your password once.
4. **Scan the code** in the window with the camera of the phone. The browser warns
   once; [this is why](docs/TROUBLESHOOTING.md#the-browser-warns-about-the-certificate).
5. If the phone shows the same number as the computer, choose **Allow**.

### With a command

For Arch, and for anybody who prefers it. Open the program *Terminal* (in Plasma
*Konsole*) from the menu of applications, paste the command with Ctrl+Shift+V and
press Enter; when it asks for your password, nothing shows while you type. Run it
as yourself, not as root:

```sh
curl -fsSL https://github.com/jusbenny0/remoteanything/releases/latest/download/install.sh | sh
```

If `curl` is missing, install it first, on Debian and Ubuntu with
`sudo apt install curl`. The window opens by itself; go on with step 3 above.

**[How to use it](docs/USING.md)** goes through everything on the phone, from the
mouse to your own remote.

### Later

- **Another phone:** open RemoteAnything and choose *Connect a phone*.
- **What a phone may do:** open RemoteAnything and click the phone. Files, the
  clipboard, the screen and the lights are off until you allow them.
- **A new version:** the phone tells you. If you installed with the command, choose
  *Update* there. With a package, download the new one and
  install it the same way.
- **Removing:** remove the package `remoteanything` like any other program. After
  the command, run `remoteanything-uninstall`. If the terminal says *command not
  found*, write `~/.local/bin/` before it: `~/.local/bin/remoteanything-uninstall`.

## Where it works today

| | Does it work? |
|---|---|
| Linux with KDE Plasma on Wayland | Yes. It is made and tried here. |
| Linux with another desktop | Partly, and not tried much. Switching windows, logging out and noticing which program you use need Plasma. Typing needs [one setting](docs/SETUP.md#settings). GNOME shows no icon next to the clock. |
| Windows | Not yet. The part for Windows is [being written](docs/WINDOWS.md), and there is nothing to install. |
| macOS | No. |
| Android phone | Yes, in the browser. So far only first tries. The [app](docs/ANDROID.md) needs Android 10 or newer. |
| iPhone | Not tried. Safari may refuse the connection without [a certificate from Tailscale](docs/TAILSCALE.md#without-the-browser-warning). |

The ready-made programs need a 64-bit Intel or AMD computer with Fedora, Arch,
Debian 12 or newer, or Ubuntu 22.04 or newer. You have to be logged in on the
computer, and it must not be asleep.

This is a young project. Version 0.1.0 cannot update itself: install the new one
over it once, either way.

## Security

A phone can connect only after you allow it on the computer. In the window you
see what each phone may do, and *Remove* disconnects it at once. The connection is encrypted, and the computer listens only in
the networks you chose as home and on Tailscale, never on the open internet. A
connected phone can do almost everything you can do at the keyboard, so connect
only your own, and do it at home.

## More

- [Control it away from home](docs/TAILSCALE.md)
- [When something does not work](docs/TROUBLESHOOTING.md)
- [Installing, settings and removing in detail](docs/SETUP.md)
- [Updates](docs/SETUP.md#updates)
- [Ready-made remotes](docs/CATALOGUE.md) and [making your own](docs/REMOTES.md)
- [All documentation](docs/README.md), also for developers

Licence: [MIT](LICENSE)
