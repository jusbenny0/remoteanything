# Web client

The agent serves the client itself. A phone needs an address or the QR code,
nothing from a store. This page is the contract between the client
(`apps/web`) and the agent; messages are in [PROTOCOL.md](PROTOCOL.md).

The certificate from Tailscale is written and tested with a stand-in, not with
a real one yet.

## Build and embedding

| | |
|---|---|
| Source | `apps/web` |
| Output | `apps/web/dist`, **committed**, so that `cargo build` and `install.sh --build` need no Node |
| Embedding | `build.rs` puts every file of `dist` into the binary |
| Entry | `index.html`, also for `/`; every other path is a file or 404, routes of the client live in the fragment |
| File names | fixed, without hashes; the agent sends an `ETag` and `Cache-Control: no-cache` |
| Limits | at most 16 files, 1 MiB together. The page needs few connections, see below |
| Types | `.html .js .css .json .webmanifest .svg .png .woff2 .txt` |

A pull request that changes the source also contains the rebuilt `dist`.

For development `remoteanythingd --web apps/web/dist` serves the directory
instead of the embedded files and reads it again for every request. This is the
way to work on the client. The agent has no switch that allows other origins. A
development server that proxies the WebSocket and replaces `Host` and `Origin`
opens the computer to every page in the same browser, unless it first compares
both with its own exact address and refuses everything else, `null` included.

## One port

Port 9797 answers three things:

| First bytes | Answer |
|---|---|
| plain HTTP | redirect to the same address with `https://`, nothing else |
| HTTPS `GET /` with `Upgrade: websocket` | the protocol |
| other HTTPS | files of the client, `/t/…` and `POST /run` |

`Host` has to be exactly the address the connection arrived at, or on a Tailscale
address the full name that the local Tailscale service gives this computer, with
the port, for all three. One more name is right everywhere,
`<server id>.remoteanything.internal` without a port: the Android app opens the
page by it and finds the way itself, so that one origin, with its key, serves all
addresses. No name server knows it, and browsers cannot use it. Short names and `desk.local` are refused: a network or a
neighbour decides who that is. `Origin`, if sent, has to be `https://` plus that
same `Host`, never `null`. Nothing sends CORS headers.

So a foreign page cannot open a WebSocket here, and a foreign name that points
here gets 403 for everything. A browser may leave `Origin` out for a plain `GET`,
such as an `<img>` in a foreign page. That gets its file or picture, which the
foreign page cannot read, and changes nothing.

`/t/<ticket>` carries what does not fit into messages: files, pictures, icons
and the screen. The client never builds such an address, it receives it in an
answer and uses it as it is; the rules are under *Large data* in the protocol.
`/#run?s=…` opens the client for a link, see *Links* there. No `GET` has any
effect besides its answer. Cookies are never used.

An address may have 16 connections that are not authenticated, pages and
WebSockets together. For pages: idle ones are closed after 5 seconds, all of them
after a minute. For a WebSocket, from the upgrade on: only the limits in the
protocol, so 10 seconds until it pairs or authenticates, and as long as the
pairing window is open while a person decides. Afterwards it does not count any
more.

Headers of every page:

```
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self';
  img-src 'self' blob: data:; font-src 'self'; media-src 'self' blob:;
  connect-src 'self' wss://<Host>; manifest-src 'self'; worker-src 'self';
  base-uri 'none'; form-action 'none'; frame-ancestors 'none'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Resource-Policy: same-origin
Permissions-Policy: accelerometer=(self), gyroscope=(self), microphone=(self), camera=(self), clipboard-read=(self), clipboard-write=(self)
```

Therefore no inline scripts, no `style` attributes in HTML (setting
`element.style` from a script is fine) and nothing from other servers.

## Pairing from the QR code

`ractl pair` shows

```
https://<host:port>/#pair?v=1&fp=<fingerprint>&s=<16 byte secret>
```

The camera of the phone opens it. The part after `#` never leaves the browser.
The client

1. reads the fragment and removes it at once with `history.replaceState`,
2. connects to `wss://<location.host>/`,
3. pairs with the method `qr` as in the protocol, with `fp` as the fingerprint,
4. shows the number from the protocol, which the computer shows next to the name
   of the phone, while the person compares both and confirms on the computer,
5. sends `auth` and opens the list of remotes at once.

Before step 2 it checks that the browser can do what is needed: a secure context,
random numbers, a key, storing it, reading it back and signing with it. If not,
it says so instead of using up the code.

There is one host in the code, because everything a browser stores belongs to
one origin. `ractl pair` picks the Tailscale name if its certificate is in use,
because browsers do not warn there and hold nothing back, else the first address
in the local network; `ractl pair --address HOST` picks another one, and the
possible ones are listed below the code.

## Pairing by code

The person opens `https://<address>:9797/` and `ractl pair --pin` runs on the
computer. The client pairs with the method `pin`, takes the fingerprint from
`hello.fingerprint` and shows the six digits, which are typed on the computer.
After `pair.done` it asks whether the computer said "paired" and stores
everything only after a yes.

An agent without `hello.fingerprint` is too old for this: the client stops and
says that it has to be updated. With a QR code it uses the fingerprint from the
code, and later the one it stored, never that from `hello`.

## Keys and storage

- The client creates its Ed25519 key per origin and keeps it in IndexedDB. If
  WebCrypto offers Ed25519, the private key is not extractable: a script can use
  it while the page is open, but not take it away.
- Otherwise a library bundled with the client does the same work with a key it
  can read, and so can any other script that ever runs in this origin, which may
  copy it and use it later from elsewhere. With the certificate from Tailscale
  that needs a hole in the client. With the own certificate it only needs a
  warning accepted in the wrong network. So there the client keeps such a key in
  memory only, pairs again after it was closed, and says why.
- After a warning that came unexpectedly, or in a foreign network, the device
  should be removed with `ractl revoke` and paired again at home.
- `crypto.getRandomValues` exists everywhere. Everything else that needs a
  trusted certificate must have a fallback or be left out quietly: service
  worker, installation, `crypto.subtle`, clipboard, motion sensors, microphone,
  wake lock. Clipboard, motion and microphone also need a tap and a yes in the
  browser with the best certificate; without them there is a text field to copy
  from, the touchpad, and dictation of the phone's keyboard.
- Next to the key it stores the fingerprint and `server_id`. If `hello` later
  shows another `server_id`, it does not send `auth` and says that this is a
  different computer. This finds a mistake, such as an address that now belongs
  to another computer. It does **not** stop a forgery, which repeats the
  `server_id` it has seen.
- The store may vanish (private window, cleared data). Then the client offers
  pairing again and says that the old entry can be removed with `ractl revoke`.
  A key is never carried over in a link.
- A page put on the home screen may have a store of its own, on iPhones for
  example. So pair where it will be used: first put it on the home screen, then
  pair in there.

## Reconnecting

When the page is hidden, the client ends all gestures and lets go of every key
and button it holds, before it may be frozen. While something is held it sends
`ping` with a new `id` every second; the agent releases everything if nothing
comes for 5 seconds, and does not count the pongs that a browser sends by itself.

After a sleep the client reconnects by itself: at once on `visibilitychange`,
`online` and `pageshow`, otherwise after 0.5, 1, 2, 4 and then every 5 seconds.
These events often come together and must lead to **one** new connection. A phone
often keeps a dead socket, so after waking up it sends `ping` with an `id` and
opens a new connection if no `result` with that `id` comes within 1.5 seconds. It then
watches the same topics again, asks for new addresses below `/t/` and, if it had
one, for a wake lock. Presses that got no answer are not repeated: nobody knows
whether they happened.

A page cannot tell a refused certificate from a computer that is off. So after two
failures in a row the client only says that the computer does not answer, and
offers to try at once. What to check is in
[TROUBLESHOOTING.md](TROUBLESHOOTING.md#the-phone-does-not-reach-the-computer).

`auth.ok.addresses` is of no use to a page: another address is another origin,
with its own certificate question, storage and pairing, and the agent refuses
the origin of the first one. For the same reason one page controls one
computer. The list of computers consists of links to their own pages.

The way back to this computer is a bookmark or an icon on the home screen. Where the
browser allows it, the settings of the client offer *Add to home screen*.

If the computer gets another address, the old one stops working. The new one is a
new origin, and a browser gives it neither the key nor anything else stored for
the old one, although the computer is the same. A link that carries the key over
would be a key for everybody who sees it. So the phone is paired again, which
is one scan and one yes. A fixed address in the router avoids that, the Tailscale
name does too and also works away from home.

## Updating the computer

After every login the client asks `update.get`. A newer version is one line on the
first page; the settings have the button. While `installing` is there it asks
again every 1.5 seconds. The agent does not tell how far it is, so the page says that it
downloads until the connection ends, and then that it installs. For two minutes
a computer that is away because of this is not called unreachable.

If the version differs from the one that the page met first, the page loads itself
again, whoever has updated the computer. It waits with that while something could
get lost, as on the keyboard or while any field has a text or the focus, and does not do
it at all where the key is only in memory. After coming back as the old version the
agent tells the reason only some seconds later, so the client waits 20 seconds
for `failed` before it says that the update was interrupted.

## In the Android app

The Android app puts `remoteAnythingApp` into the page of the paired
computer, with `postMessage` and `onmessage`, and names in `remoteAnythingAppHas`
what it can do. Messages are JSON texts. `volume-key` and `volume-keys` need the
ability `volume-keys`:

| | |
|---|---|
| page | `{"type": "volume-keys", "wanted": true}` while it is connected, may change the volume and the setting is on, else `false` |
| page | `{"type": "addresses", "list": ["192.0.2.5:9797"]}` after every login, with `auth.ok.addresses` |
| app | `{"type": "volume-key", "way": 1, "held": false}` for a button on the side of the phone, `-1` for quieter, `held` for its repetitions |

Without that message the buttons change the volume of the phone, as with an
older agent, whose page does not know them.

## Certificates: what protects against what

A browser does not tell a page which certificate it accepted. Pinning, as native
clients do it, is therefore impossible in a page.

| | Own certificate (default) | Certificate from Tailscale |
|---|---|---|
| Address | `https://192.0.2.5:9797` | `https://desk.example.ts.net:9797` |
| Browser | warns once, some browsers again after days | no warning |
| Somebody listening in the network | sees nothing | sees nothing |
| Somebody in the network who redirects the traffic to a computer of their own (first visit) | **not stopped** if the warning is accepted there | stopped by the browser |
| The same on a later visit | the browser warns again; whoever accepts that is **not protected** | stopped by the browser |
| Foreign web page in the same browser | refused | refused |
| Device that was never paired | refused | refused |
| Installation, service worker, other APIs | depends on the browser, often refused | available |

Whoever gets between the phone and the computer and has the warning accepted
delivers the page too, so no check inside the page can help: neither the
fingerprint in the QR code nor the six digits. The attacker could use the
one-time secret to pair a device of their own, use the key of the phone while
the page is open, and copy it if the browser cannot protect it. The number shown
on both screens does not help here either, a forged page shows any number; it
helps against somebody who only photographed the code. Two things remain. The
computer shows the name, number and address of whoever wants to pair and nothing
happens without a yes. And `ractl pair` prints
the fingerprint, which can be compared with the certificate shown by the browser
before accepting; that comparison is a real protection. Pairing at home, in a
network of people one trusts, is the reasonable use of the own certificate.

Away from home the agent does not listen in the local network at all, only on
Tailscale. So `https://192.0.2.5:9797` in a café, where the same private address
may belong to anybody, is never this computer, and a page or a warning that
appears there is not to be trusted. The client does not switch from the trusted
name to a local address by itself, it says that the name cannot be reached.

The command line client and the MCP server are not affected, they pin the
certificate.

### Tailscale

Off by default, `tailscale_https = true` in `config.toml` turns it on. The agent
asks the local Tailscale service for the certificate of its own name, keeps it
in memory and renews it. It needs

- HTTPS certificates allowed for the tailnet in the Tailscale admin console, see
  [the steps](TAILSCALE.md#without-the-browser-warning),
- the right to ask: `sudo tailscale set --operator=$USER`, once. This also lets
  the user change other Tailscale settings without a password.

The certificate is issued by Let's Encrypt, so the full name of the computer
appears in **public** certificate transparency logs, for good. That is why it is
not on by itself.

The agent uses it only for connections that ask for that name (SNI). Everybody
else gets its own certificate, whose fingerprint remains the identity of the
computer in `hello`, pairing and `auth`, whichever certificate was used. Renewal
therefore does not unpair anything.

While it is in use, `ractl pair` leads to that name. A phone without Tailscale
cannot open it; `ractl pair --address` with a local address is for those.
`ractl doctor` says why there is no certificate.

## Tried in browsers

With the own certificate, after accepting the warning, on a computer:

| | Chromium 158 | Firefox 162 |
|---|---|---|
| `wss:` to the same host | works | works |
| `isSecureContext`, `crypto.subtle` | yes | yes |
| Ed25519 key, not extractable, kept in IndexedDB | works | works |
| Service worker | **refused** | works |
| Clipboard, wake lock, motion and microphone interfaces | present | present |
| Request to another server | blocked by the policy | blocked by the policy |

On a phone there was only a first try, without notes on each of these points. Chrome
for Android has the same engine as above.
**Safari on iPhones is doubtful:** it is said to refuse `wss:` with such a
certificate. If so, iPhones need the certificate from Tailscale.
