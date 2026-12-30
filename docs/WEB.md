# Web client

The agent serves the client itself. A phone needs an address or the QR code,
nothing from a store. This page is the contract between the client
(`apps/web`) and the agent; messages are in [PROTOCOL.md](PROTOCOL.md).

The certificate from Tailscale, `/t/…` and `/run/…` are agreed, but not written
yet. Everything else here works.

## Build and embedding

| | |
|---|---|
| Source | `apps/web` |
| Output | `apps/web/dist`, **committed**, so that `cargo build` and `install.sh` need no Node |
| Embedding | `build.rs` puts every file of `dist` into the binary |
| Entry | `index.html`, also for `/`; every other path is a file or 404, routes of the client live in the fragment |
| File names | fixed, without hashes; the agent sends an `ETag` and `Cache-Control: no-cache` |
| Limits | at most 16 files, 1 MiB together. The page needs few connections, see below |
| Types | `.html .js .css .json .webmanifest .svg .png .woff2 .txt` |

A pull request that changes the source also contains the rebuilt `dist`.

For development `remoteanythingd --web apps/web/dist` serves the directory
instead of the embedded files and reads it again for every request. A
development server with hot reload has to proxy the WebSocket and set `Host` and
`Origin` to the address of the agent; the agent has no switch that allows other
origins.

## One port

Port 9797 answers three things:

| First bytes | Answer |
|---|---|
| plain HTTP | redirect to the same address with `https://`, nothing else |
| HTTPS `GET /` with `Upgrade: websocket` | the protocol |
| other HTTPS | files of the client, `/t/…` and `/run/…` |

`Host` has to be the address the connection arrived at or a name of this
computer, for all three. `Origin`, if sent, has to be `https://` plus that same
`Host`. Nothing sends CORS headers. So a foreign page, or a foreign name that
points here, gets 403.

`/t/<ticket>` carries what does not fit into messages: files, pictures, icons
and the screen. The client never builds such an address, it receives it in an
answer and uses it as it is. A ticket is a random name for one thing, valid for
the connection that got it and dead when that ends, the device is removed or the
permission is taken away. Only a download or upload already in progress survives
a lost connection. `/run/…` is described under links in the protocol.
Cookies are never used.

An address may have 16 connections that are not authenticated; idle ones are
closed after 5 seconds, others that only load the client after a minute. Requests with a valid ticket do not count.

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
4. waits for the person to confirm on the computer, then sends `auth`.

There is one host in the code, because everything a browser stores belongs to
one origin. `ractl pair` picks the Tailscale name if its certificate is in use,
else the first address in the local network; `ractl pair --address HOST` picks another
one, and the possible ones are listed below the code.

## Pairing by code

The person opens `https://<address>:9797/` and `ractl pair --pin` runs on the
computer. The client pairs with the method `pin`, takes the fingerprint from
`hello.fingerprint` and shows the six digits, which are typed on the computer.

## Keys and storage

- The client creates its Ed25519 key per origin and keeps it in IndexedDB. If
  WebCrypto offers Ed25519, the private key is not extractable; otherwise a
  library bundled with the client does the same work with a stored key.
- `crypto.getRandomValues` exists everywhere. Everything else that needs a
  trusted certificate must have a fallback or be left out quietly: service
  worker, installation, `crypto.subtle`, clipboard, motion sensors, microphone,
  wake lock.
- Next to the key it stores the fingerprint and `server_id`. If `hello` later
  shows another `server_id`, it does not send `auth` and says that this is a
  different computer.
- The store may vanish (private window, cleared data). Then the client pairs
  again; the old entry is removed with `ractl revoke`.

## Reconnecting

After a sleep the client reconnects by itself: at once on `visibilitychange`,
`online` and `pageshow`, otherwise after 0.5, 1, 2, 4 and then every 5 seconds.
A phone often keeps a dead socket, so after waking up it sends `ping` and
opens a new connection if no answer comes within 1.5 seconds. Keys held before
have been released by the agent.

`auth.ok.addresses` is of no use to a page: another address is another origin,
with its own certificate question, storage and pairing, and the agent refuses
the origin of the first one. For the same reason one page controls one
computer. The list of computers consists of links to their own pages.

If the computer gets another address, the old one stops working and the phone
has to pair at the new one. A fixed address in the router avoids that, the
Tailscale name does too and also works away from home.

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
one-time secret to pair a device of their own, or use the key of the phone while
the page is open. Two things remain. The computer shows the name and address of
whoever wants to pair and nothing happens without a yes. And `ractl pair` prints
the fingerprint, which can be compared with the certificate shown by the browser
before accepting; that comparison is a real protection. Pairing at home, in a
network of people one trusts, is the reasonable use of the own certificate.

The command line client and the MCP server are not affected, they pin the
certificate.

### Tailscale

Off by default, `tailscale_https = true` in `config.toml` turns it on. The agent
asks the local Tailscale service for the certificate of its own name, keeps it
in memory and renews it. It needs

- HTTPS certificates allowed for the tailnet in the Tailscale admin console,
- the right to ask: `sudo tailscale set --operator=$USER`, once. This also lets
  the user change other Tailscale settings without a password.

The certificate is issued by Let's Encrypt, so the full name of the computer
appears in **public** certificate transparency logs, for good. That is why it is
not on by itself.

The agent uses it only for connections that ask for that name (SNI). Everybody
else gets its own certificate, whose fingerprint remains the identity of the
computer in `hello`, pairing and `auth`, whichever certificate was used. Renewal
therefore does not unpair anything.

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

Not tried yet: any phone. Chrome for Android has the same engine as above.
**Safari on iPhones is doubtful:** it is said to refuse `wss:` with such a
certificate. If so, iPhones need the certificate from Tailscale. Whether phones
resolve `desk.local` is open too, so the QR code carries an address.
