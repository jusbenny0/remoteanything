# Troubleshooting

Start on the computer. Open RemoteAnything from the menu of applications: it says
what is wrong, and often has a button that fixes it. *Network*, *More options*,
*Check* looks at everything. The same in a terminal:

```sh
ractl doctor
```

It checks what it can and prints the command that helps. If the terminal does not
know `ractl`, write `~/.local/bin/ractl` instead.

- `PROBLEM` has to be solved.
- `note` is only for your information and may be fine as it is. The one about the
  firewall always appears if you have one, because only the administrator can see
  its rules.

## The phone does not reach the computer

The page does not open, or it says that the computer does not answer. Check in this
order:

1. **Is the computer on, awake and logged in?** RemoteAnything starts when you log
   in, not before.
2. **Is the phone on the same Wi-Fi?** Mobile data, a guest network, or the Wi-Fi of
   a neighbour are other networks. Some phones go over to mobile data by themselves
   when the Wi-Fi is weak. For a test, turn mobile data off.
3. **Is another VPN on in the phone?** Turn it off for a test. Many of them do not
   let the phone reach devices at home.
4. **Is the address still right?** See [the address changed](#the-address-changed).
5. **Is this network chosen as home?** See [another Wi-Fi](#another-wi-fi).
6. **Does the firewall let the phone in?** See [firewall](#firewall).
7. **Does the router keep devices apart?** See
   [the router separates devices](#the-router-separates-devices).

If you have another Linux computer with RemoteAnything in the same network, it can
tell some of these apart. Use the address of the computer you want to reach:

```sh
ractl doctor --connect 192.168.1.20
```

The page has to begin with `https://` and end with the number `:9797`. Only the
exact address works. Short names such as `desk` or `desk.local` are refused on
purpose.

## The browser warns about the certificate

**Why.** The connection is encrypted with a certificate. Pages on the internet have
theirs confirmed by an authority. Your computer at home has nobody to confirm it, so
it makes its own, and the browser does not know it. This warning is expected **once,
when you connect the phone at home**.

**How to check it.** The window under the QR code, or `ractl pair`, shows a long number, the SHA-256 fingerprint. The
warning, or the details of the certificate in the browser, show the same kind of
number. If they are equal, you are talking to your own computer.

**How to go on.** In Chrome choose *Advanced* and then *Proceed*. In Firefox choose
*Advanced* and then *Accept the risk and continue*. Other browsers use other words.

**When to stop.** Do not go on if the warning comes

- in a café, a hotel or any other foreign network,
- again without a reason, although you accepted it before. Some browsers do ask
  again after a few days; compare the fingerprint then,
- at the name from Tailscale after you turned on
  [its certificate](TAILSCALE.md#without-the-browser-warning).

If you accepted a warning you should not have, remove the phone with
`ractl devices` and `ractl revoke ID`, and connect it again at home.

The [Android app](ANDROID.md) does not show this warning. It accepts only the
certificate from the code you scanned.

**The page opens but says that the connection failed.** The browser may accept the
certificate for the page and refuse it for the connection. Safari on iPhones is said
to do this; we have not tried it. The
[certificate from Tailscale](TAILSCALE.md#without-the-browser-warning) should help.

What the certificate protects against, and what not, is in
[WEB.md](WEB.md#certificates-what-protects-against-what).

## Firewall

A firewall on the computer keeps phones out until it is told otherwise. The
installation does that for firewalld and ufw, but only for the networks you had
chosen then. Run it again **at home**:

```sh
remoteanything-setup
```

`remoteanything-setup --print` shows first what it would change, without doing it.

You have to do it again when you got a new router, chose another home network,
installed Tailscale, or changed the port.

With nftables or iptables of your own, allow TCP port 9797 from your home network
yourself. Do not open or forward this port in the router. It would not work: the
computer refuses everybody from outside. [Use Tailscale](TAILSCALE.md) instead.

Details of the rules are in [SETUP.md](SETUP.md#firewall).

## Another Wi-Fi

The computer lets phones in only in networks that you chose as home. In every other
one it does not listen, so that nobody in a café can try to connect. After you move,
or change the name of your Wi-Fi, choose the new one while you are connected to it:

```sh
nmcli connection show --active
remoteanything-setup --home "NAME"
```

The first command shows the names, the second one takes yours.

- A Wi-Fi without a password cannot be a home network, because anybody could imitate
  it.
- If the computer uses both a cable and Wi-Fi at home, choose both.
- In a foreign network use [Tailscale](TAILSCALE.md).
- Without NetworkManager only Tailscale works, unless you
  [name the network card yourself](SETUP.md#network).

## The router separates devices

Some routers do not let devices on Wi-Fi talk to each other. This is usual in guest
networks, dormitories and offices, and a few routers do it at home. Both devices
then have internet, but the page does not open, although `ractl doctor` finds no
problem.

- Do not use the guest network, on the phone or on the computer.
- In the settings of the router look for *AP isolation*, *client isolation* or
  *wireless isolation* and turn it off.
- If the router is not yours, or that does not help, use
  [Tailscale](TAILSCALE.md). It can go around this.

## The address changed

Routers sometimes give a computer another address, for example after a power cut.
The old page then stops working. The phone has to be connected again, because a
browser keeps what belongs to one address away from all others.

1. Open RemoteAnything on the computer, choose *Connect a phone* and scan the new
   code.
2. Remove the old entry there: click it under *Phones*, then *Remove*.

The [Android app](ANDROID.md) looks for the new address in the home network by itself.

So that it does not happen again, do one of these:

- In the settings of the router give the computer a fixed address. Look for *DHCP
  reservation* or *static lease*.
- Connect the phone with [the name from Tailscale](TAILSCALE.md#3-connect-them),
  which stays the same.

If the page says that another computer is at this address now, the router has given
the address to somebody else. Do the same steps.

## It is connected, but something does nothing

| What | Why, and what to do |
|---|---|
| Pointer and keys | `ractl doctor` has to say `mouse and keyboard: allowed`. If not, run `remoteanything-setup`. |
| Some characters are not typed | No keyboard layout of the computer has them. For Czech, for example, add a Czech layout in the settings of the system. It does not have to be the active one in Plasma. |
| Volume | It needs `wpctl`, which belongs to WirePlumber. |
| Files, clipboard, screen, lights | They are off until you allow them. Open RemoteAnything on the computer, click the phone under *Phones* and turn them on. In a terminal: `ractl devices` shows the ID of the phone, then `ractl allow ID files clipboard screen lights`. |
| A remote is not in the list | General ones, such as Browser or Slide clicker, are under *More remotes* at the end of the list. The search finds them, and a favourite stays at the top. |
| Lights | They have to be [added on the computer](SETUP.md#lights) first. *Not available* means that the light has no power or does not answer. |
| Clipboard | It also needs the package `wl-clipboard`. |
| Screen | It also needs [GStreamer](SETUP.md#pairing-in-a-terminal), and the computer asks which monitor it may show. |
| Windows, logging out | They need KDE Plasma. |
| A remote says it must be allowed first | Run the command that the phone shows, `ractl approve NAME`, on the computer. |

## An update did not work

If the new version does not start, the computer goes back to the one before by
itself. If RemoteAnything does not start at all,
[install it](../README.md#install) again. Your phones and settings stay. If the
phone does not offer an update to the computer, it may have been connected before
there were any. Open RemoteAnything on the computer, click the phone under *Phones*
and turn on *Updating RemoteAnything*, or run `ractl allow ID update`. More is in
[SETUP.md](SETUP.md#updates).

## Asking for help

Open [an issue](https://github.com/jusbenny0/remoteanything/issues) with the version
(`ractl --version`), your system and desktop, the browser of the phone, and the output
of `ractl doctor`. It contains the name of the computer and its addresses at home.
Change them if you do not want to publish them. The log is in

```sh
journalctl --user -u remoteanything -n 50
```
