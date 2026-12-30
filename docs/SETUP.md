# Setup

```sh
curl -fsSL https://github.com/jusbenny0/remoteanything/releases/latest/download/install.sh | sh
```

Downloads the latest release and checks its sum, installs it into `~/.local`,
starts the agent now and at every login, checks the computer and shows the
pairing code. The administrator password is needed at most once, for the steps
below. The same command updates it. `remoteanything-uninstall` removes it
again.

The sum finds a damaged download. It lies next to the archive, so it does not
protect from somebody who can change the release.

Needed: a systemd desktop session, libxkbcommon, WirePlumber (`wpctl`) for the
volume. The ready made programs run on x86_64 with glibc 2.35 or newer.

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

Phones are let in from two places only, never from every network. The agent
listens only there too, so this also holds without a firewall:

- **Your home network.** The setup asks which of the connected networks that
  is; `--home NAME` answers in advance. With firewalld this NetworkManager
  connection gets its own zone, `remoteanything`: a copy of what its zone
  allows now, plus TCP port 9797 and mDNS. In a café the computer is in its
  usual zone, where nothing was opened. Wi-Fi without a password is refused,
  because anyone can imitate it. A cable connection usually stands for *any*
  network plugged into that adapter; choose it only if it stays at home.
- **Tailscale.** The port is opened for connections from a Tailscale address
  to a Tailscale address (`100.64.0.0/10`, `fd7a:115c:a1e0::/48`).
  `--no-tailscale` skips this. A few providers hand out `100.64.0.0/10`
  themselves; there the rule matches too, but the agent does not listen on such
  an address outside Tailscale.

The port is the one in `config.toml`. After changing it, run
`remoteanything-setup` again: it opens the new port and closes the previous
one, which it remembers in `/etc/remoteanything.port`.

Later changes to the old zone are not copied. Creating the zone reloads
firewalld, which drops rules that were set only until the next start.

**ufw** has no notion of networks, so the setup opens only the interface
`tailscale0`. On a computer that never leaves home you can add the local
network yourself, with its real range. The agent does not listen in networks
that are not chosen as home, so the open port leads nowhere there:

```sh
sudo ufw allow from 192.168.1.0/24 to any port 9797 proto tcp
sudo ufw allow from 192.168.1.0/24 to any port 5353 proto udp
```

### Removing

`remoteanything-uninstall` removes what belongs to the user. The rest, as root:

```sh
# input permission, valid after the next start
rm /etc/udev/rules.d/60-remoteanything.rules /etc/modules-load.d/remoteanything.conf

# home network: give every connection its usual zone back, then drop the zone
nmcli --fields NAME,UUID connection show
nmcli connection modify "NAME" connection.zone ""
firewall-cmd --permanent --delete-zone=remoteanything

# Tailscale; `public` stands for the zone shown by the first command
firewall-cmd --get-zone-of-interface=tailscale0 || firewall-cmd --get-default-zone
firewall-cmd --permanent --zone=public --remove-rich-rule='rule family=ipv4 source address=100.64.0.0/10 destination address=100.64.0.0/10 port port=9797 protocol=tcp accept'
firewall-cmd --permanent --zone=public --remove-rich-rule='rule family=ipv6 source address=fd7a:115c:a1e0::/48 destination address=fd7a:115c:a1e0::/48 port port=9797 protocol=tcp accept'
firewall-cmd --reload

# with ufw instead
ufw delete allow in on tailscale0 to any port 9797 proto tcp

rm /etc/remoteanything.port
```

## Pairing

`ractl pair` shows a QR code for two minutes. The camera of the phone opens it
in the browser, nothing has to be installed. The browser warns once, because
the computer made its certificate itself; what that means and how to check it is
in [WEB.md](WEB.md). The code holds an address, a one-time secret and the
fingerprint of the certificate. Only a device that knows the secret can ask;
compare the number on both screens and confirm it in the terminal.

The code leads to the first address in the local network.
`ractl pair --address HOST` takes another one, for example the Tailscale name.
A browser treats every address as another site, so the phone is paired with the
one it was opened from. If the address changes, pair again and remove the old entry
with `ractl revoke`.

`ractl pair --pin` is for devices that cannot scan. Open the printed address
there. The device shows six
digits and you type them on the computer. The two ways exclude each other: a
window for the QR code never accepts pairing by code.

A new device may control the computer. Files, the clipboard and the screen are
asked about separately; later `ractl allow ID files clipboard screen` allows
them and `ractl deny ID …` takes any permission away, both at once.
The clipboard also needs the package `wl-clipboard`.

The picture of the screen needs GStreamer: `gst-launch-1.0`, the usual plugins
(base and good) and the one for PipeWire (`gst-plugin-pipewire` on Arch,
`gstreamer1.0-pipewire` on Debian and Ubuntu, `pipewire-gstreamer` on Fedora).
The first time, the desktop asks on the computer which monitors may be shared.
Choose all that you want to see and let it remember the answer, or it asks every
time. While a phone looks, Plasma shows that the screen is shared and can stop it.

`ractl devices` lists devices with their permissions. `ractl revoke ID` removes one: its connections
end and whatever it was typing or running stops at once.

## When it does not work

`ractl doctor` names the cause and prints the command that fixes it: agent not
running, no access to `/dev/uinput`, port taken, firewall, Tailscale off or not
signed in, no network. `ractl doctor --connect HOST` on another computer tells
apart a firewall, a different network, Tailscale being off and an agent that is
not running. firewalld is judged by its saved configuration; the rules of ufw
and nftables cannot be read without the administrator.

## Network

The agent listens on loopback, on Tailscale, and in the networks chosen as home.
In a café, a hotel or a train nobody around can reach it, and Tailscale still
works. The setup asks which network is home and keeps the answer in
`~/.config/remoteanything/home-networks`, one NetworkManager UUID per line; to
add another one run `remoteanything-setup --home NAME`, to forget one delete its
line. Changes and new networks are picked up within five seconds.

It never listens on public addresses and refuses peers with one.

If no home network is chosen, or without NetworkManager, only Tailscale works.
Two settings change that:

- `interfaces = ["br0"]` names interfaces to listen on in whatever network, for
  example a bridge, or a computer that stays at home and uses systemd-networkd.
  Add `"tailscale0"` if it should stay reachable there.
- `networks = "everywhere"` listens on private addresses of all real network
  cards, in foreign networks too. Containers and virtual machines are left out.

The agent also refuses connections whose `Host` is neither the address they
arrived at nor its full Tailscale name. Short names, `name.local`, forwarded ports and other DNS names therefore do not work in a browser.

**Tailscale subnet routes:** use the computer's local address. A subnet router
normally replaces the sender by its own local address, so nothing has to be
set. Without that (`--snat-subnet-routes=false`) the phone appears with its
Tailscale address, which is accepted too. Not tested on a real subnet route yet.

## Settings

`~/.config/remoteanything/config.toml`, all optional:

```toml
name = "desk"               # shown on the phone, default: host name
port = 9797
networks = "home"           # or "everywhere", see "Network"
interfaces = ["eth0"]       # exactly these instead; include "tailscale0" if wanted
discovery = "home"          # or "everywhere", "off", see below
tailscale_https = false     # no browser warnings, but see "Tailscale" in WEB.md
power_dry_run = false       # only pretend to suspend, reboot…
layouts = ["cz:qwerty"]     # desktops other than KDE Plasma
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

## Making a release

For maintainers. Set `version` in `Cargo.toml`, commit it, and push a tag with the same
number, such as `v0.1.0`. GitHub builds the web client, checks that it is the
one in the repository, builds the programs in Ubuntu 22.04 and attaches them to
a draft of the release. Nobody can download it until you publish the draft.
