# Setup

```sh
./install.sh
```

Installs into `~/.local`, starts the agent now and at every login, checks the
computer and shows the pairing code. The administrator password is needed at
most once, for the steps below. `./uninstall.sh` removes it again.

Needed: a systemd desktop session, libxkbcommon, WirePlumber (`wpctl`) for the
volume; for building also Rust 1.91 and a C compiler.

## What needs the administrator

`remoteanything-setup` works out what is missing and runs only that;
`remoteanything-setup --print` shows it first.

**Mouse and keyboard**, unless `/dev/uinput` is already writable:

```sh
echo 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"' | sudo tee /etc/udev/rules.d/60-remoteanything.rules
echo uinput | sudo tee /etc/modules-load.d/remoteanything.conf
sudo modprobe uinput
sudo udevadm control --reload
sudo udevadm trigger --settle /dev/uinput
```

**Firewall**, with firewalld (`public` stands for your zone):

```sh
sudo firewall-cmd --zone=public --add-port=9797/tcp
sudo firewall-cmd --permanent --zone=public --add-port=9797/tcp
sudo firewall-cmd --zone=public --add-service=mdns
sudo firewall-cmd --permanent --zone=public --add-service=mdns
```

or with ufw:

```sh
sudo ufw allow 9797/tcp
sudo ufw allow 5353/udp
```

The port is needed for the local network and, with firewalld, for Tailscale as
well. mDNS only makes the computer appear by itself; the QR code works without.

## Pairing

`ractl pair` shows a QR code for two minutes. It holds a one-time secret, the
fingerprint of the computer's certificate and its local and Tailscale
addresses. Confirm the device in the terminal. `ractl devices` lists devices,
`ractl revoke ID` removes one and disconnects it at once.

## When it does not work

`ractl doctor` names the cause and prints the command that fixes it: agent not
running, no access to `/dev/uinput`, port taken, firewall, Tailscale off or not
signed in, no network. `ractl doctor --connect HOST` on another computer tells
apart a firewall, a different network, Tailscale being off and an agent that is
not running. firewalld is judged by its saved configuration; the rules of ufw
and nftables cannot be read without the administrator.

## Network

The agent listens on loopback, on private addresses of real network cards and
on Tailscale. It never listens on public addresses and refuses peers with one.
Containers and virtual machines are left out. New networks are picked up
within five seconds.

**Tailscale subnet routes:** use the computer's local address. A subnet router
normally replaces the sender by its own local address, so nothing has to be
set. Without that (`--snat-subnet-routes=false`) the phone appears with its
Tailscale address, which is accepted too. Not tested on a real subnet route yet.

## Settings

`~/.config/remoteanything/config.toml`, all optional:

```toml
name = "desk"               # shown on the phone, default: host name
port = 9797
interfaces = ["enp8s0"]     # instead of all; include "tailscale0" if wanted
discovery = true            # announce on the local network
power_dry_run = false       # only pretend to suspend, reboot…
layouts = ["cz:qwerty"]     # desktops other than KDE Plasma
```
