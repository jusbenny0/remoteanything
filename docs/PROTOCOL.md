# RemoteAnything protocol, version 1

One JSON object per WebSocket **text** frame, over TLS. Everything a client
needs (phone, web, MCP, tests) is here; the Rust types are in
`crates/protocol`.

Types for TypeScript and other languages come from the JSON Schema in
[`protocol.schema.json`](protocol.schema.json):

```sh
npx json-schema-to-typescript docs/protocol.schema.json > protocol.ts
```

After changing a message, regenerate it with `scripts/update-schema.sh`.

## Connection

| | |
|---|---|
| URL | `wss://<address>:9797/` |
| Discovery | only in networks the person allowed: DNS-SD `_remoteanything._tcp`, TXT `v=1`, `id=<server id>`, `fp=<certificate fingerprint>` |
| Messages | from the client up to 64 KiB, from the server up to 1 MiB, UTF-8 JSON; binary frames are an error |
| Keep-alive | WebSocket ping from the server after 15 s of silence; a client silent for 45 s is disconnected. While it holds a key or button down, the server pings every second and disconnects after 5 s, which releases everything |
| `Host` header | the address used, or the computer's own name; anything else is refused |
| `Origin` header | absent, or `https://` plus the `Host` header, as the client served by the agent itself sends it; anything else is refused, so that no other web page can use a browser as a bridge |

The server certificate is self-signed. **Clients pin its fingerprint** (SHA-256
of the DER certificate) instead of checking a name or an authority, but must
still let TLS verify the handshake signature. DNS-SD data is unauthenticated:
use it to find addresses, never to learn a fingerprint to trust.

*Web pages* cannot pin, because a browser does not show them the certificate.
What they do instead, and what that costs, is in [WEB.md](WEB.md).

Binary values are **base64url without padding**. Nonces and keys have 32 bytes.

## Envelope

Client messages have a `type`, their own fields, and an optional integer `id`:

```json
{"id": 7, "type": "volume.set", "delta": 0.05}
```

With an `id`, the server answers with exactly one `result` or `error` carrying
the same `id`. Without one, it stays silent on success. Send pointer motion
without an `id`.

```json
{"type": "result", "id": 7, "data": {"volume": {"level": 0.33, "muted": false}}}
{"type": "error", "id": 7, "code": "forbidden", "message": "…"}
```

`data` is absent when there is nothing to return, otherwise an object with one
key naming the payload.

Pointer, key and text messages of one connection are performed in the order they
were sent. Connections take turns, one request or one character of a text at a
time. A connection has 256 places for them, all together 1024; a key or button
that is down occupies one for its release, so letting go is always accepted.
Movements and scrolling without an `id` that have to wait are added together. Other requests run
side by side, 32 at a time, and 256 more may wait. Beyond these limits the answer
is `rate_limited`. Answers may overtake each other.
Receivers ignore unknown fields. Unknown message types are `bad_request`.

## Versioning

The first server message is

```json
{"type": "hello", "protocol": 1, "server_id": "…", "server_name": "desk", "fingerprint": "…", "nonce": "…"}
```

`protocol` is the version the server speaks; `pair.request` and `auth` repeat
the version of the client. A mismatch gives `unsupported_protocol`. New
optional fields and message types do not change the number; anything that
breaks an old client does. `nonce` is fresh for every connection.
`fingerprint` is only for web pages, which cannot see the certificate. A client
that can see it must use what it saw and ignore this field: a relay would lie.

## Hash function

`H(label, f1, f2, …)` is SHA-256 over the label and all fields, each preceded
by its length as a 32-bit big-endian integer. Text is UTF-8.

## Pairing

The device creates an Ed25519 key pair once per computer or per installation
and keeps the private key in secure storage. The person opens a pairing window
on the computer for one of the two methods (120 seconds, one device; by code
three attempts). A request with the other method gets `pairing_closed`.

| Step | Message |
|---|---|
| 1. client | `pair.request` with `protocol`, `method` (`qr` or `pin`), `device_name` (1 to 64 characters), `device_key`, `commitment` = `H("remoteanything/1 commit", client_nonce)` |
| 2. server | `pair.challenge` with `nonce`, or `error` |
| 3. client | `pair.reveal` with `nonce` = client_nonce, `signature` = Ed25519 over the transcript, and for `qr` also `proof` = HMAC-SHA256(secret, transcript) |
| 4. server | `pair.pending`; the computer shows the device name |
| 5. server | `pair.done` with `device_id` and `permissions`, or `error` `pairing_rejected` |

```
transcript = H("remoteanything/1 pair", fingerprint, device_key, device_name, client_nonce, server_nonce)
code       = first 8 bytes of H("remoteanything/1 code", transcript), as a big-endian number, modulo 1000000, six digits
device_id  = first 16 bytes of H("remoteanything/1 device", device_key), in lowercase hex
```

`fingerprint` is that of the certificate **the client saw**. A web page uses the
one from the QR code, or from `hello` when pairing by code.

**QR.** The code contains
`https://<host:port>/#pair?v=1&fp=<fingerprint>&s=<16 byte secret>`, which opens
the web client. A native client connects to `host:port` and must refuse any other
certificate. The secret works once and dies with the window.

**PIN.** For devices that cannot scan. The client does not know the
certificate yet, so after step 4 it shows `code` and the person **types it on
the computer**, which never displays it. Someone relaying the connection has a
different certificate on each side and therefore different codes, so the
computer refuses (not if the client is a web page, see [WEB.md](WEB.md)); the commitment stops them from searching for a matching one.
Such a relay could still tell the client that all went well. The client must
therefore store the fingerprint only after `pair.done` **and** after its user
confirmed that the computer reported success.

Either way nothing is stored until the person accepts on the computer.
After `pair.done`, continue with `auth` on the same connection.

## Authentication

```json
{"type": "auth", "protocol": 1, "device_id": "…", "signature": "…"}
```

`signature` is Ed25519 over `H("remoteanything/1 auth", fingerprint, nonce, device_id)`
with the nonce from `hello`. The answer is

```json
{"type": "auth.ok", "device_id": "…", "permissions": ["input", "media"], "addresses": ["192.0.2.5:9797"], "features": ["apps"]}
```

`permissions` are those of the device, `features` the groups of requests from the
table below that work on this computer. A client shows only what is in both. A
request outside of `features` is answered with `unavailable`. When the person
changes the permissions of a device, its connections are closed; it connects
again and learns the new ones.

Before this, everything except `pair.*` and `auth` is `unauthorized` and ends
the connection. Connections that neither pair nor authenticate are closed after
10 seconds. One address may have 16 such connections, all addresses together
48, with 16 more places for addresses where a paired device was seen since the
agent started. An authenticated device may have 8 connections. Five failures from one address within a minute block it for a
minute (`rate_limited`). When a device is removed or a connection ends, its
waiting requests are dropped, running ones are stopped and held keys released.

Clients should remember `addresses` and try them in order when the network
changes; the fingerprint proves that it is still the same computer. Web pages
cannot, they stay with the address they were opened from.

## Requests

| Type | Fields | Result | Permission |
|---|---|---|---|
| `ping` | | | |
| `pointer.move` | `dx`, `dy` in pixels before acceleration, fractions add up | | `input` |
| `pointer.button` | `button`: `left` `right` `middle` `back` `forward`; `action`: `down` `up` `click` | | `input` |
| `pointer.scroll` | `dx`, `dy` in wheel notches, fractions allowed, positive is right and down | | `input` |
| `key.combo` | `keys`, for example `ctrl+shift+t` | | `input` |
| `key.event` | `key`, `action`: `down` `up` `click` | | `input` |
| `text.type` | `text`, at most 4096 characters | | `input` |
| `media.players` | | `players` | `media` |
| `media.control` | `command`: `play` `pause` `play_pause` `stop` `next` `previous`; optional `player` | | `media` |
| `media.seek` | `offset_ms`, optional `player` | | `media` |
| `volume.get` | | `volume` | `audio` |
| `volume.set` | `level` 0 to 1, or `delta` -1 to 1; `mute`: `on` `off` `toggle` | `volume` | `audio` |
| `power` | `action`: `lock` `suspend` `hibernate` `reboot` `power_off`; `dry_run` | `power` | `power` |
| `remotes.list` | | `remotes` | |
| `remotes.get` | `remote` | `remote` | |
| `remotes.run` | `remote`, `control` | `run` | everything the remote declares |

### Newer requests

Agreed, and written one group after another. The name of the group is in
`features` once it works; until then the answer is `unavailable`. The exact
fields are in the schema.

| Group | Type | Fields | Result | Permission |
|---|---|---|---|---|
| `watch` | `watch` | `topics`; `remote` for the topic `state` | events | that of each topic |
| `apps` | `apps.list` | | `apps` | `launch` |
| | `apps.start` | `app` | | `launch` |
| `windows` | `windows.list` | | `windows` | `windows` |
| | `windows.active` | | `active` | `windows` |
| | `windows.control` | `window`, `action`: `focus` `close` `minimize` `maximize` `fullscreen` | | `windows` |
| | `desktops.switch` | `desktop` | | `windows` |
| `files` | `files.list` | `path`, `hidden` | `folder` | `files` |
| | `files.open` | `path` | | `files` |
| | `files.download` | `path` | `transfer` | `files` |
| | `files.upload` | `folder`, `name`, `size` | `transfer` | `files` |
| `processes` | `processes.list` | | `processes` | `processes` |
| | `processes.end` | `process`, `force` | | `processes` |
| `clipboard` | `clipboard.get` | | `clipboard` | `clipboard` |
| | `clipboard.set` | `text` | | `clipboard` |
| `player` | `media.set` | `position_ms`, `shuffle`, `repeat`: `off` `track` `all`, `volume`; `player` | | `media` |
| `audio` | `audio.list` | | `audio` | `audio` |
| | `audio.set` | `sound`, then as `volume.set` | `audio` | `audio` |
| | `audio.output` | `sound` | `audio` | `audio` |
| `power` | `power.get` | | `power_state` | `power` |
| | `power` | also `log_out`, `screen_off`, and `after_s` up to 86400 | `power` | `power` |
| | `power.cancel` | | | `power` |
| | `brightness.set` | `level` or `delta` | `power_state` | `power` |
| `controls` | `remotes.run` | also `value` | `run` | everything the remote declares |
| `edit` | `remotes.save` | `remote`, complete | | `edit` |
| | `remotes.remove` | `remote` | | `edit` |
| `screen` | `screen.monitors` | | `monitors` | `screen` |
| | `screen.start` | `monitor`, `max_width`, `quality` 1 to 100 | `screen` | `screen` |
| | `screen.stop` | | | `screen` |
| | `pointer.move_to` | `monitor`, `x`, `y`, both 0 to 1 | | `input` |
| `wake` | `wake.list` | | `wake` | `wake` |
| | `wake.add` | `name`, `mac` | `wake` | `wake` |
| | `wake.remove` | `machine` | `wake` | `wake` |
| | `wake.send` | `machine` | | `wake` |
| `links` | `links.list` | | `links` | `links` |
| | `links.create` | `name`, `remote`, `control`, `value` | `link` with `url` | `links` |
| | `links.remove` | `link` | | `links` |

IDs (`window`, `sound`, `process`, `monitor`, …) come from the list before and
mean nothing else. A stale one gives `not_found`.

**Permissions.** `files`, `clipboard` and `screen` are sensitive: a new device
does not get them, a person allows them on the computer. The others come with
pairing. Devices paired before a permission existed do not have it.

**Events.** `watch` works for the topics whose group works: `active` and
`windows` with `windows`, `players` with `player`, `volume` and `audio` with
`audio`, `power` with `power`, `state` with `controls`. It replaces what the
connection watched before; an empty list ends it. Every topic is reported at once and then whenever it changes:

```json
{"id": 1, "type": "watch", "topics": ["active", "volume"]}
{"type": "event", "data": {"volume": {"level": 0.33, "muted": false}}}
```

`data` has the shape of a result: `active`, `windows`, `players`, `volume`,
`audio`, `power_state` for `power`, `state` for `state`. Quick changes are
reported together, at most ten times a second, and the last one always arrives.
A topic without permission is `forbidden` and nothing changes. Position of a
player: reported when it jumps, not while it runs.

**Large data** goes over HTTPS on the same port, never through messages. The
client gets a `url` (`icon_url`, `art_url`) in an answer, a path that begins
with `/t/` and works as long as the connection that got it, so it must not be
stored. Wrong or stale ones are 404.

- *Icons and pictures of players:* `GET`, usable in `<img>`.
- *Download:* `GET`, with `Content-Disposition: attachment` and `Range`. A
  transfer that has started goes on if only the connection is lost, and stops
  if the device is removed or loses the permission.
- *Upload:* one `PUT` with exactly `size` bytes, started within a minute. The
  file appears under its name once it is complete; an incomplete one is
  deleted. An existing name is refused already by `files.upload`.
- *Screen:* `GET <url>?after=<number>` answers with a JPEG newer than that
  number, whose own number is in the header `X-Frame`; start with 0. If nothing
  changes for 10 seconds, the answer is 204 and the client asks again. One
  request at a time, so a slow phone gets fewer pictures instead of late ones.
  The person may have to allow it in a dialog on the computer first;
  `screen.start` waits for that up to a minute.

Failures are JSON `{"code": "…", "message": "…"}` with the codes below.

**Files.** Paths start with the name of an allowed folder, `Downloads/a/b.pdf`,
and are never absolute. `..`, and symbolic links that lead out of the folder,
are `not_found`. Which folders are allowed is set on the computer. `files.open`
refuses programs, scripts and `.desktop` files.

**Links.** `links.create` returns a path `/run/<secret>`, once; the computer
stores only its hash. `POST` to it presses the button, without pairing. Whoever
knows the link can do that and nothing else, until it is removed or the device
that made it is. Opening it in a browser (`GET`) does nothing but show a page
with the name of the button, which then sends the `POST`: programs that preview
links must not press anything. The remote must stay approved and the device has
to have the permissions it needs.

### Details

Keys and buttons that a client holds down are released when it disconnects.
A key held by several devices goes up with the last of them. `up` always lets go
of the physical key that `down` pressed, even if the layout has changed.
A client that reconnects while a finger is still down has to send `down` again.
Without `player`, media commands go to the player that is playing, else to a
paused one. Key names are listed in `crates/protocol/src/keys.rs`; the layout of
remotes is described in [REMOTES.md](REMOTES.md).

`text.type` types nothing if some character is not available
(`unsupported_text`). It stops with `failed`, and says after how many
characters, if a key it needs is held down, or if another device holds Shift,
Ctrl, Alt or Meta, which would change the meaning. A key or shortcut whose last
key is already held down is `failed` too. A text waits until another device has
finished its own, except while its connection holds something down; then the two
take turns.

## Errors

| Code | Meaning |
|---|---|
| `bad_request` | malformed message or value out of range |
| `unsupported_protocol` | versions do not match |
| `unauthorized` | not authenticated, unknown or revoked device |
| `forbidden` | the device lacks the permission |
| `pairing_closed` | no pairing window is open on the computer |
| `pairing_rejected` | wrong proof, refused by the person, or timed out |
| `rate_limited` | too many failures, connections or waiting requests |
| `not_found` | no such remote, control, player, window, file… |
| `not_approved` | the remote has not been approved on the computer |
| `unsupported_text` | characters no configured keyboard layout can type |
| `unavailable` | the feature does not work on this computer |
| `failed` | tried and failed |

## Test vectors

Fingerprint 32 × `01`, device key 32 × `02`, name `Pixel`, client nonce
32 × `03`, server nonce 32 × `04`, QR secret 16 × `05`; all results in hex.

| Value | Result |
|---|---|
| device_id | `2191ffc9c7ebbe77897f3abbb0740919` |
| commitment | `bfb931084f90c4f7629aa5488e591039c09d4bc5d4719c42a1850114697eff22` |
| transcript | `bb77e27b945c01932a98610a517b625e7e6a8c7562dd4bc15d543a5243fcbf96` |
| code | `214711` |
| proof | `3662aeb40053f7784046888f0ff2d1fa9d93c4680ca6f256b53b7be9ecb92538` |
| auth message | `c7437620c45a821fd40c5f1c385d238937bd4647335114b99474343d952c418f` |
