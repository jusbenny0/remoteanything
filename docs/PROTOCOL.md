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
| Messages | up to 64 KiB, UTF-8 JSON; binary frames are an error |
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
{"type": "auth.ok", "device_id": "…", "permissions": ["input", "media"], "addresses": ["192.168.1.5:9797", "100.64.0.7:9797"]}
```

Before this, everything except `pair.*` and `auth` is `unauthorized` and ends
the connection. Connections that neither pair nor authenticate are closed after
10 seconds. One address may have 8 such connections, all addresses together
24, with 8 more places for addresses where a paired device was seen since the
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
| `not_found` | no such remote, control or player |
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
