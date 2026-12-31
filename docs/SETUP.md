# Setup

For the first steps see the [README](../README.md#install), for use away from home
[TAILSCALE.md](TAILSCALE.md), and when something fails
[TROUBLESHOOTING.md](TROUBLESHOOTING.md). This page has the details.

## Installing

### Packages for Linux

`remoteanything-x86_64.rpm` for Fedora and
`remoteanything-amd64.deb` for Debian from 12 and Ubuntu from 22.04. Open the file
with a double click, or run `sudo dnf install ./FILE` or `sudo apt install ./FILE`.
Then open RemoteAnything from the menu of applications. They are not signed, so
the system may say that it does not know where they come from; on Fedora plain
`rpm -i` refuses them, `dnf` does not.

A package starts nothing by itself: only a person who opens the window and
continues there gets the agent. Removing the package ends it for those who are
logged in and deletes the rules of the firewall and the access to the mouse and
keyboard. Settings and paired phones stay.

A package takes the place of a copy from [the command](#with-a-command): it removes that copy
and goes on with the same settings, phones and rules. The other way round,
`install.sh` stops beside a package. If somebody has another copy anyway, removing
the package leaves it, the rules and the access alone.

[Signatures](#signatures) tells how to check a package before it is installed.

### With a command

```sh
curl -fsSL https://github.com/jusbenny0/remoteanything/releases/latest/download/install.sh | sh
```

Downloads the latest release and checks its sum, installs it into `~/.local`,
starts the agent now and at every login, and opens [the window](#the-window),
which does the rest. The administrator password is needed at most once, for the
steps below. The same command updates it. `remoteanything-uninstall` removes it
again. Without a desktop, over SSH, without `pkexec` or with `--terminal` the
questions come in the terminal instead.

The sum finds a damaged download. It lies next to the archive, so it does not
protect from somebody who can change the release.

Each version is in a directory of its own below `~/.local/lib/remoteanything`.
The link `current` leads to the one in use, and the programs in `~/.local/bin`
are links to it. The version before stays until the next update.

Needed: a systemd desktop session, libxkbcommon, WirePlumber (`wpctl`) for the
volume. The ready made programs run on x86_64 with glibc 2.35 or newer.

### Windows

The installer is prepared; the agent for Windows is still being written, see
[WINDOWS.md](WINDOWS.md). `RemoteAnything-Setup.exe` installs for the current user
into `%LOCALAPPDATA%\Programs\RemoteAnything`, adds an entry to Start, starts at
every login and opens the window at the end.

- **The file is not signed.** Windows shows a blue window, *Windows protected your
  PC*, with *Unknown publisher*. *More info* and then *Run anyway* continue. The
  browser may warn before, because few people have downloaded the file. With Smart
  App Control turned on, Windows blocks such files and offers no way to continue.
- **One question of the administrator**, for *Network Command Shell* by Microsoft
  Windows. It adds one rule to the firewall, `RemoteAnything`: TCP port 9797, only
  for the agent, only in networks marked as private. Without it the rest is
  installed, but the firewall keeps phones out. An update does not ask again.
  If you set another `port` in `config.toml`, allow that one in the firewall
  yourself; the window reminds you under Network.
- **Removing** in the settings of Windows ends the programs and deletes them, the
  entry in Start, the start at login and, after the same question, the rule. It
  asks whether to delete paired phones and settings too.

### Building it yourself

```sh
git clone https://github.com/jusbenny0/remoteanything
remoteanything/install.sh --build
```

Needs Rust 1.91, a C compiler and the development files of libxkbcommon. The
script looks for them first and, when something is missing, prints the command
that installs it for dnf, apt or pacman; it never installs anything itself. The
web client is in the source already built. If it is not, the script builds it
with Node.js 22.18 or newer, or stops.

## What needs the administrator

`remoteanything-setup` works out what is missing and runs only that;
`remoteanything-setup --print` shows it first.

### Mouse and keyboard

Only if `/dev/uinput` is not writable yet. The setup writes
`/etc/udev/rules.d/60-remoteanything.rules`:

```
KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
```

| Part | Meaning |
|---|---|
| `KERNEL=="uinput", SUBSYSTEM=="misc"` | applies to the device that creates virtual input devices, nothing else |
| `TAG+="uaccess"` | logind gives access to whoever is logged in at the screen, and takes it back when they leave; no group, no access over SSH for others |
| `OPTIONS+="static_node=uinput"` | sets the permission even before the module is loaded |

The file number must be below 73, where logind evaluates the tag.
`/etc/modules-load.d/remoteanything.conf` loads the module at every start.
Consequence: every program of the logged in user may create input devices.

### Firewall

Phones are let in from two places only, never from every network:

- **Your home network.** The setup asks which of the connected networks that
  is; `--home NAME` answers in advance. In the firewalld zone where this network
  already is, or in ufw, it adds a rule for TCP port 9797 that holds only for
  senders from the subnet of this network, for example `192.168.1.0/24`. With
  firewalld a second one lets in the search for computers (mDNS, UDP port 5353).
  Nothing else in the zone changes. Wi-Fi without a password is refused, because
  anyone can imitate it. A cable connection usually stands for *any* network
  plugged into that adapter; choose it only if it stays at home.
- **Tailscale.** The port is opened for connections from a Tailscale address
  to a Tailscale address (`100.64.0.0/10`, `fd7a:115c:a1e0::/48`).
  `--no-tailscale` skips this, or closes it again; that is remembered until
  `--tailscale`. A few providers hand out
  `100.64.0.0/10` themselves; there the rule matches too, but the agent does not
  listen on such an address outside Tailscale.

Before asking for the password, the setup lists the subnets and ports. Look at
them: a network with a wide subnet such as `10.0.0.0/8` lets in more devices.

A café can have the same subnet as your home, and the rules match there too. The
agent does not listen in networks that are not chosen, so TCP port 9797 leads
nowhere, unless you use `interfaces` or `networks = "everywhere"` (see "Network"
below). UDP port 5353 is a shared one: if Avahi or systemd-resolved answers mDNS
on this computer, people in that café can ask it for the computer's name and what
it offers. `discovery` below does not change that, it only concerns the agent.

The subnet is known only while the network is connected, so run the setup at
home. Run it again after:

- a change of `port` in `config.toml`,
- a new router with another subnet, or another zone for the network,
- a new home network, or one you deleted from `home-networks`.

Each time it adds what is missing and deletes its own rules that are not wanted
any more, both in the saved configuration and in the one in force. It notes its
rules in `/etc/remoteanything.firewall` and deletes nothing else: a rule that
was there before stays, even if it is the same. If yours held only until the next
start of firewalld, that does not change. Only root can see the rules, so the
setup asks for the password in every run. If it stops halfway, run it again.

A rule of yours that rejects the port, or a zone bound to the subnet itself,
goes first; the setup does not look for those.

### Removing

`remoteanything-uninstall` removes what belongs to the user. The rest, as root:

```sh
remoteanything-setup --remove
```

The uninstaller runs this first by itself. It deletes the rules noted in
`/etc/remoteanything.firewall` and the files for the input permission. With
`--print` it only shows the commands. Your settings and paired devices stay.

A firewall that is off now, for example firewalld after a change to ufw, still
has the rules saved. The setup then prints the commands that delete them, and the
uninstaller stops before it deletes anything.

### Early versions

Before the first release, the setup moved the home network into a firewalld zone of
its own, `remoteanything`, and did not always note what it opened. If you used
such a version, undo it once, as root. `public` stands for the zone your network
was in before, and 9797 for the port you had:

```sh
nmcli --fields NAME,UUID connection show
nmcli connection modify "NAME" connection.zone public
firewall-cmd --permanent --delete-zone=remoteanything

# for Tailscale, unless you made such rules yourself
firewall-cmd --permanent --zone=public --remove-rich-rule='rule family=ipv4 source address=100.64.0.0/10 destination address=100.64.0.0/10 port port=9797 protocol=tcp accept'
firewall-cmd --permanent --zone=public --remove-rich-rule='rule family=ipv6 source address=fd7a:115c:a1e0::/48 destination address=fd7a:115c:a1e0::/48 port port=9797 protocol=tcp accept'
firewall-cmd --reload

# with ufw instead
ufw delete allow in on tailscale0 to any port 9797 proto tcp

rm -f /etc/remoteanything.port /etc/remoteanything.opened
```

Then run `remoteanything-setup` again.

## The window

RemoteAnything in the menu of applications, or a click on its icon next to the
clock.

- **The first time** it lists the connected networks. Choose the one at home;
  nothing is chosen in advance. Below it says what will change in the system, and
  the question for the password comes only if something does.
- **Connect a phone** shows the QR code, valid for two minutes. When a phone asks,
  the window shows its name and a number. Allow it only if the phone shows the
  same one. Files, the clipboard, the screen and the lights are a separate choice,
  off unless you tick it.
- **Phones** lists those that are paired. Click one to see what it may do, with a
  switch for each permission. A sensitive one asks for a second press. Changes work
  at once, and so does *Remove*, which disconnects the phone.
- **Network** is a page of its own: the network at home, Tailscale, and what is wrong,
  with a button if the window can fix it. *More options* has other networks, the port,
  whether phones find the computer by its name, where it listens now, and *Check*,
  which does what `ractl doctor` does. *All private networks* there also counts in a
  café; the firewall still lets in only the chosen ones. After a change the page sums
  up what it means and offers to save it into the same `config.toml` and
  `home-networks` as described [below](#network).

Closing the window does not end the agent. While a code is valid and the window is
closed, a phone that asks brings up a notification that opens it again.

The icon has the color of the panel or taskbar and is struck through when the agent
does not run. Its menu connects a phone, pauses (the agent ends until you resume it or log in
again) and quits both. Some desktops, for example GNOME, show no such icons;
everything else works without it.

The window is a page that a small program, `remoteanything`, serves only to a
browser of the same person on this computer. It needs a browser; one built on
Chromium shows it as a window of its own, others in a tab. It can do nothing that
`ractl` cannot.

## Pairing in a terminal

`ractl pair` shows a QR code for two minutes. The camera of the phone opens it
in the browser, nothing has to be installed. The code fits a window of 80 by 24
characters. If its top is cut off, make the letters smaller.

The browser warns once, because the computer made its certificate itself.
[Troubleshooting](TROUBLESHOOTING.md#the-browser-warns-about-the-certificate) says
how to check it.

The code holds an address, a one-time secret and the fingerprint of the
certificate. Only a device that knows the secret can ask. Compare the number on
both screens and confirm it in the terminal.

The code leads to the first address in the local network.
`ractl pair --address HOST` takes another one, for example the Tailscale name.
A browser treats every address as another site, so the phone is paired with the
one it was opened from. If the address changes, pair again and remove the old entry
with `ractl revoke`.

The first time, `ractl pair` also asks whether phones get the
[ready-made remotes](CATALOGUE.md) for the programs on this computer.
`ractl catalogue on` or `off` changes that later.

`ractl pair --pin` is for devices that cannot scan. Open the printed address
there. The device shows six digits and you type them on the computer. The two
ways exclude each other: while the QR code is shown, digits are not accepted.

A new device may control the computer. Files, the clipboard, the screen and the
lights are asked about separately. Later the window has a switch for each of
them: click the phone in the list. `ractl allow ID files clipboard screen lights`
and `ractl deny ID …` do the same. All of it takes effect at once.
The clipboard also needs the package `wl-clipboard`.

The picture of the screen needs GStreamer: `gst-launch-1.0`, the usual plugins
(base and good) and the one for PipeWire (`gst-plugin-pipewire` on Arch,
`gstreamer1.0-pipewire` on Debian and Ubuntu, `pipewire-gstreamer` on Fedora).
The first time, the desktop asks on the computer which monitors may be shared.
Choose all that you want to see and let it remember the answer, or it asks every
time. While a phone looks, Plasma shows that the screen is shared and can stop it.

`ractl devices` lists devices with their permissions. `ractl revoke ID` removes
one: its connections end, and whatever it was typing or running stops at once.

## Waking other computers

One computer with the agent can wake others in its home network (Wake on LAN). On
the phone open Computers, add one with its name and MAC address, and choose Wake.
This has to be turned on in the other computer, usually in its BIOS or UEFI. The
computer that sends has to be on; one that sleeps cannot wake itself.

## Lights

The computer talks to the lights itself, in the home network. Their keys are in
`~/.local/state/remoteanything/lights.json`, readable by you only, and never reach
a phone, the log or a message. In a foreign network nothing is sent to them.
A phone sees them after you allow *Lights* for it in [the window](#the-window), or
with `ractl allow ID lights`. This was tested with pretended lights and a pretended
Home Assistant, not with a real bulb.

**Tuya**: bulbs and plugs of many names, whose application is made by Tuya, with
version 3.3, 3.4 or 3.5 of its protocol. Plugs and old bulbs can only be switched.

    ractl lights add

listens for a few seconds, lets you choose the light and asks for its name and its
local key of 16 characters. The key comes from the maker's cloud:

1. Pair the light with the application Smart Life. Those of other names mostly
   do not give the key away.
2. Get the device ID and the local key with a tool that signs in by a QR code
   scanned in Smart Life, such as the cloud assisted setup of
   [tuya-local](https://github.com/make-all/tuya-local), or with a free developer
   account and the wizard of [tinytuya](https://github.com/jasonacox/tinytuya).
3. Close the application: most of these lights accept one local connection.

The key works without the cloud, until the light is paired again. Then run
`ractl lights add` once more with the new one; quick actions keep working. If the
light is not heard, a firewall may hold back UDP port 6667, or the light is in
another network. Then `ractl lights add --device ID --address IP`.

**Home Assistant**: all its lights at once.

    ractl lights home-assistant http://homeassistant.local:8123

It asks for a long-lived access token, which you create at the bottom of your
profile in Home Assistant, under Security. Outside of the home network, also
over Tailscale, the address has to begin with `https://`. The token can do whatever
its user can, so create a user for this who is no administrator.

`ractl lights` lists them and says why one does not answer. `ractl lights remove ID`
or `remove home-assistant` forgets one with its key. Keys can also be read with
`--key-file` and `--token-file` or come through a pipe. They are not accepted as
arguments, which other programs can see.

### For programs on this computer

The socket `host.sock` takes one line of JSON per request and answers with one:

| `op` | Fields | Answer |
|---|---|---|
| `lights` | | `lights` |
| `lights_find` | takes 8 seconds | `lights_found`: `device`, `address`, `version`, `known` |
| `light_add` | `name`, `device`, `key`; `address` and `version` if not to be found by listening | `lights` |
| `light_remove` | `light` | `lights` |
| `home_assistant_set` | `address`, `token` | `lights` |
| `home_assistant_remove` | | `lights` |

`lights` has `lights`, each with `light` as in the protocol, `device`, `address`,
`version` and `problem`, and `home_assistant` with `address`, `lights` and
`problem`. A light or a Home Assistant that does not answer is not added; `error`
says why, in words for people and without the key. Adding a known `device` again
replaces its key and name.

## When it does not work

Step by step: [TROUBLESHOOTING.md](TROUBLESHOOTING.md).

`ractl doctor` names the cause and prints the command that fixes it. It knows about
the agent not running, no access to `/dev/uinput`, a port in use, the firewall,
Tailscale off or not signed in, and no network. Only root can see the rules of the
firewall. So about those it tells what the setup did, never that they are fine now.

`ractl doctor --connect HOST` on another computer tells apart a firewall, a
different network, Tailscale being off and an agent that is not running.

## Network

The agent listens on loopback, on Tailscale, and in the networks chosen as home.
In a café, a hotel or a train nobody around can reach it, and Tailscale still
works. The setup asks which network is home and keeps the answer in
`~/.config/remoteanything/home-networks`, one NetworkManager UUID per line; to
add another one run `remoteanything-setup --home NAME`, to forget one
`remoteanything-setup --forget UUID`. Changes and new networks are picked up within five seconds.

It never listens on public addresses and refuses peers with one. A
foreign network cannot reach the address of the home network either while the
computer is in both, because the agent answers there only what arrives through
an interface in a home network. If a cable and Wi-Fi both lead to your home,
choose both. With only one, phones may be refused, and `ractl doctor` says so.
Programs on the computer itself use `127.0.0.1`.

That needs Linux 5.7 or newer. On an older one the agent works only on the
computer itself, and its log and `ractl doctor` say why.

For the same reason a connection that comes through a VPN cannot use the address
of the computer at home. Over Tailscale use its Tailscale address or name; that
also holds if this computer is the subnet router itself. For a VPN of your own,
name its interface in `interfaces` and use the address the computer has in it.

If no home network is chosen, or without NetworkManager, only Tailscale works.
Two settings change that:

- `interfaces = ["br0"]` names interfaces to listen on in whatever network, for
  example a bridge, or a computer that stays at home and uses systemd-networkd.
  Add `"tailscale0"` if it should stay reachable there.
- `networks = "everywhere"` listens on private addresses of all real network
  cards, in foreign networks too. Containers and virtual machines are left out.

The agent also refuses connections whose `Host` is neither the address they
arrived at nor its full Tailscale name. So short names, `name.local`, forwarded
ports and other DNS names do not work in a browser.

**Tailscale subnet routes** of another device: use the computer's local address.
The subnet router normally replaces the sender by its own local address, so nothing
has to be set. Without that (`--snat-subnet-routes=false`) the phone appears with
its Tailscale address. The agent accepts it, but the firewall rules do not. This was
not tested on a real subnet route yet.

## Settings

`~/.config/remoteanything/config.toml`, all optional. The agent reads it only
when it starts, so after a change run `systemctl --user restart remoteanything`:

```toml
name = "desk"               # shown on the phone, default: host name
port = 9797
networks = "home"           # or "everywhere", see "Network"
interfaces = ["eth0"]       # exactly these instead; include "tailscale0" if wanted
discovery = "home"          # or "everywhere", "off", see below
tailscale_https = false     # no browser warnings, but see "Tailscale" in WEB.md
power_dry_run = false       # only pretend to suspend, reboot…
layouts = ["cz:qwerty"]     # desktops other than KDE Plasma
updates = true              # look for a new version once a day, see "Updates"
folders = ["~/Downloads", "/data/Films"]  # for devices with the permission "files"
```

Without `folders`, these are Downloads, Documents, Pictures, Music, Videos and
Desktop, wherever the desktop has them. `folders = []` allows none. A new device
does not have the permission `files`; it is given on the computer. Symbolic links
in these folders are not followed, so add the folder they lead to instead.

`discovery` decides where the computer announces itself over mDNS. Everybody in
that network then sees its name, address and certificate fingerprint. `"home"`
means the networks chosen in `remoteanything-setup`. `ractl doctor` says when the
computer is not in one.
`"everywhere"` includes foreign Wi-Fi, so use it only on a computer that stays
at home. The QR code contains the address and works without all this. After a
change of network, the choice is made again within five seconds.

## Updates

Once a day the agent asks GitHub whether there is a newer release. It downloads
nothing else and installs nothing by itself. GitHub sees the address of the
computer, as with any visit, and nothing about it or you. `updates = false` in the
settings turns all of this off.

A phone with the permission `update` can then ask for the update. New phones have
it; to one that was paired before, give it in
[the window](#the-window) with *Updating RemoteAnything*, or with `ractl allow PHONE update`. The
phone says only yes. Where the release comes from and what the files are called
is part of the program. The agent

1. looks for the newest release again and stops unless it is signed with the key
   of the project and newer than itself; until then it downloads two small files,
2. downloads the archive over HTTPS and compares its SHA-256 sum with the signed one,
3. unpacks it, unless it has more than 500 MB or 2000 files, and starts the new
   program once, to see that it runs and is the version announced,
4. lets a helper outside of its own service run `install.sh` of the new version,
   which changes all programs in one step, and restart the service,
5. goes back to the version before, with its service file, unless the new one
   answers within 45 seconds, listens if the old one did, and still runs five
   seconds later. One that crashes again and again is not given that long.

Settings, paired devices and approvals are left alone, also when it goes back.

If the computer is turned off or you log out in the middle, the update ends at the
next login. A new version that was being watched then has two minutes to show that
it works, and stays. If it does not work, or was only half installed, the version
before comes back. For that the agent writes `update-pending.json` into its state
directory and adds the user service `remoteanything-update.service` before it
changes anything, and removes both at the end. Until then no other update begins.

If the agent does not start even so, run [the command](#with-a-command) again.

No step needs the administrator. When a new version needs
`remoteanything-setup` again, the phone says so, and you run it at the computer.

The icon next to the clock changes to the new version by itself.

An agent that runs from anywhere else than where this `install.sh` puts it only
tells that there is a newer version. One from a package is updated with the new
package, [the way it was installed](#packages-for-linux); `install.sh` stops there
and prints the commands. Any other one is updated by
[the command](#with-a-command).

### What this protects from

| | |
|---|---|
| A download that is damaged or stops halfway | Yes, by the sum. |
| Somebody in the network who changes it | Yes, by HTTPS. |
| A phone, lost or taken over, that wants to install something else | Yes. It can only start the update to the newest release. But a phone that may type can do as much as you, see the permissions in [PROTOCOL.md](PROTOCOL.md#requests). |
| An older version with known problems | Yes. The number is part of what is signed, and only a higher one is installed. |
| A version that does not start | Yes, it goes back. Not from one that starts and has other faults. |
| Somebody who can publish releases of the project, or GitHub itself | Yes, for updates: they do not have the key. **Not** if the maintainer signs what they put into the draft, and not for `install.sh` from the internet, which checks no signature. |
| Somebody who has the private key and can publish releases | **No.** |
| Another program of the same user on this computer | No. It could replace the programs without any update. |

### Signatures

`remoteanything-x86_64-linux.json` has the version and the sums of all files of the
release, also of the packages and the setup for Windows.
`remoteanything-x86_64-linux.json.sig` is the Ed25519 signature of that file, 64
bytes. The private key is not on GitHub, also not as a secret of a workflow. The
public one is in `KEYS` in `crates/daemon/src/update.rs`. An agent refuses a
release without a right signature, and does not offer it either.

The agent checks the archive by itself. For any other file, download it with these
two and look:

```sh
echo MCowBQYDK2VwAyEAspVK3eTUZ4nSfehA1YjSYUo3IreuZHPFur4+hCUit64= | base64 -d >key
openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey key \
    -in remoteanything-x86_64-linux.json -sigfile remoteanything-x86_64-linux.json.sig
grep -c "\"remoteanything-amd64.deb\": \"$(sha256sum <remoteanything-amd64.deb | cut -c 1-64)\"" \
    remoteanything-x86_64-linux.json
```

It is the right file if the first says *Signature Verified Successfully* and the
second prints 1.

There is a second, empty place for the next key. To change it, put the new public
key there, publish that version signed with the old key, and sign with the new
one only when the agents have updated. Agents from before have to be updated with
[the command](#with-a-command). The same is the only way when the private
key is lost or stolen.

## Making a release

For maintainers. Set `version` in `Cargo.toml`, commit it, and push a tag with the
same number, such as `v0.3.0`. GitHub builds the web client, checks that it is the
one in the repository, builds the programs in Ubuntu 22.04 and attaches them to
a draft of the release. Nobody can download it until you publish the draft.

Sign it before that, on the computer with the private key and from the source of
the tag:

```sh
gh release download v0.3.0 --dir release
cp RemoteAnything-0.3.0.apk RemoteAnything-0.3.0.apk.sha256 release/
scripts/describe-release.sh release >described && mv described release/remoteanything-x86_64-linux.json
scripts/sign-release.sh release KEY.pem
gh release upload v0.3.0 --clobber release/*.apk release/*.apk.sha256 release/*.json release/*.json.sig
```

The second and third line add the Android app, which is signed with a key of its
own and [built apart](ANDROID.md). The signature covers it like the other files.

The script needs OpenSSL 3. It compares the sums of all files, signs, and writes the signature
only if a public key in the source fits. It does not look into the archive: what
you sign is what GitHub built from the tag, so look at the tag and at the run that
built it first. A release that is published without the signature is refused by
every agent until it is uploaded.

When everybody has to run `remoteanything-setup` again, raise `level` in
that script; never otherwise. What a version writes into the state directory has
to be readable by the version before, or going back does not work.
`python3 tests/update.py` tries updates that work, fail and are refused, and
`tests/sign.sh` the script above, both with keys of their own.
