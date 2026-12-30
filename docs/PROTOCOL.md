# RemoteAnything protocol, version 2

One JSON object per WebSocket **text** frame, over TLS. Everything a client
needs (phone, web, MCP, tests) is here; the Rust types are in
`crates/protocol`.

Types for TypeScript and other languages come from the JSON Schema in
[`protocol.schema.json`](protocol.schema.json):

```sh
npx json-schema-to-typescript docs/protocol.schema.json > protocol.ts
```

Fields without a value are left out, never `null`.

After changing a message, regenerate it with `scripts/update-schema.sh`.

## Connection

| | |
|---|---|
| URL | `wss://<address>:9797/` |
| Discovery | only in networks the person allowed: DNS-SD `_remoteanything._tcp`, TXT `v=2`, `id=<server id>`, `fp=<certificate fingerprint>` |
| Messages | from the client up to 64 KiB, from the server up to 1 MiB, UTF-8 JSON; binary frames are an error |
| Keep-alive | WebSocket ping from the server after 15 s of silence; a client silent for 45 s is disconnected. **While it holds a key or button down it has to send some message at least every 2 s**, for example `ping` with an `id`; after 5 s without one it is disconnected, which releases everything. Pongs do not count, browsers send them for frozen pages too |
| `Host` header | exactly the address used, or the full Tailscale name, with the port, or `<server id>.remoteanything.internal` without one; anything else is refused |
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
{"type": "hello", "protocol": 2, "server_id": "…", "server_name": "desk", "fingerprint": "…", "nonce": "…"}
```

`protocol` is the version the server speaks; `pair.request` and `auth` repeat
the version of the client. A mismatch gives `unsupported_protocol`, and both
sides say which of them has to be updated. New optional fields, message types,
features and permissions do not change the number, so clients ignore names of
these that they do not know. Anything that breaks an old client changes it, and
so does a new field that an old server must not ignore, unless the message type
is new too. Labels such as `remoteanything/1 pair` below are fixed texts, not
the version. `nonce` is fresh for every connection.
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
| 4. server | `pair.pending`; the computer shows the device name and, for `qr`, the `code` below. The client shows `code` too |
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
certificate. It must not send the real name of the computer in the TLS handshake
(SNI) but a fixed one such as `remoteanything.local`: for its Tailscale name the
computer may show another certificate, made for browsers. The secret works once and dies with the window. Whoever photographs
the code could be faster than its owner, therefore both screens show the same
`code` and the person compares them before accepting. Nobody types it.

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
{"type": "auth", "protocol": 2, "device_id": "…", "signature": "…"}
```

`signature` is Ed25519 over `H("remoteanything/1 auth", fingerprint, nonce, device_id)`
with the nonce from `hello`. The answer is

```json
{"type": "auth.ok", "device_id": "…", "permissions": ["input", "media"], "addresses": ["192.0.2.5:9797"], "features": ["apps"]}
```

`permissions` are those of the device, `features` the groups of requests from the
table of newer requests that work on this computer. A client shows a request of
that table if its group is in `features` **and** the device has the permission
in its last column; the two have different names, for example `apps` and
`launch`. The requests of the first table work with empty `features` too. A
request outside of `features` is answered with `unavailable`. When the person
changes the permissions of a device, its connections are closed; it connects
again and learns the new ones.

Before this, everything except `pair.*` and `auth` is `unauthorized` and ends
the connection. A connection that neither pairs nor authenticates is closed
after 10 seconds without a message. After `pair.pending` that time does not run,
the person has as long as the pairing window is open. One address may have 16 such connections, all addresses together
48, with 16 more places for addresses where a paired device was seen since the
agent started. An authenticated device may have 8 connections. Five failures from one address within a minute block it for a
minute (`rate_limited`). When a device is removed or a connection ends, its
waiting requests are dropped, running ones are stopped and held keys released.

Clients should remember `addresses` and try them in order when the network
changes; the fingerprint proves that it is still the same computer. The `Host`
`<server id>.remoteanything.internal` is right at all of them. Web pages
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
| `remotes.get` | `remote`, approved | `remote`: how it looks, without what it does | |
| `remotes.run` | `remote`, `control` | `run` | everything the remote declares |
| `remotes.aim` | `remote` | | `input` and everything the remote declares |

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
| `files` | `files.list` | `path`, `hidden`, `after` | `folder` | `files` |
| | `files.open` | `path` | | `files` |
| | `files.download` | `path`, `version` | `transfer` | `files` |
| | `files.upload` | `folder`, `name`, `size` | `transfer` | `files` |
| `processes` | `processes.list` | `search` | `processes` | `processes` |
| | `processes.end` | `process`, `force` | | `processes` |
| `clipboard` | `clipboard.get` | | `clipboard` | `clipboard` |
| | `clipboard.set` | `text` | | `clipboard` |
| `player` | `media.set` | `position_ms`, `shuffle`, `repeat`: `off` `track` `all`, `volume`; `player` | | `media` |
| `audio` | `audio.list` | | `audio` | `audio` |
| | `audio.set` | `sound`, then as `volume.set` | `audio` | `audio` |
| | `audio.output` | `sound` | `audio` | `audio` |
| `power` | `power.get` | | `power_state` | `power` |
| | `power` | also `log_out`, `screen_off` | `power` | `power` |
| | `power.schedule` | `action`, `after_s` 1 to 86400 | `power_state` | `power` |
| | `power.cancel` | | | `power` |
| | `brightness.set` | `level` or `delta` | `power_state` | `power` |
| `controls` | `remotes.run` | also `value` | `run` | everything the remote declares |
| `edit` | `remotes.draft` | `remote` | `draft` | `edit` |
| | `remotes.save` | `remote`, complete | `saved` | `edit` |
| | `remotes.remove` | `remote` | | `edit` |
| `catalogue` | `catalogue.list` | | `catalogue` | `edit` |
| | `catalogue.enable` | `remote` | | `edit` |
| | `catalogue.disable` | `remote` | | `edit` |
| `screen` | `screen.monitors` | | `monitors` | `screen` |
| | `screen.start` | `monitor`, `max_width`, `quality` 1 to 100 | `screen` | `screen` |
| | `screen.stop` | | | `screen` |
| `point` | `pointer.move_to` | `monitor`, `x`, `y`, both 0 to 1 | | `input` |
| `wake` | `wake.list` | | `wake` | `wake` |
| | `wake.add` | `name`, `mac` | `wake` | `wake` |
| | `wake.remove` | `machine` | `wake` | `wake` |
| | `wake.send` | `machine` | | `wake` |
| `update` | `update.get` | | `update` | |
| | `update.install` | | `update` | `update` |
| `links` | `links.list` | | `links` | `links` |
| | `links.create` | `name`, `remote`, `control`, `value`, `valid_s` 60 to 31536000 | `link` with `url` | `links` |
| | `links.remove` | `link` | | `links` |
| `lights` | `lights.list` | | `lights` | `lights` |
| | `lights.set` | `light`; `on`, `level`, `temperature` or `color` with `hue` and `saturation` | `light` | `lights` |

IDs (`window`, `sound`, `process`, `monitor`, …) come from the list before and
mean nothing else. A stale one gives `not_found`.

**Permissions.** `files`, `clipboard`, `screen` and `lights` are sensitive: a new device
does not get them, a person allows them on the computer, never the device
itself. The others come with pairing. Devices paired before a permission existed
do not have it.

What this protects is the direct way: without `files` no message lists a
folder, without `screen` none carries a picture. It is no wall around a device
that has `input` or runs approved commands. Whoever types can open a terminal
and act as the person who is logged in. Pair only devices of people you would
let sit at the computer.

**Translations.** `remotes.list` (name and description) and `remotes.get` (every
text) can have `translations`: language, original text, translated text, such as
`{ "cs": { "Next": "Další" } }`. The texts themselves stay original. A client
shows `translations[language][text]` and, when any part of that is missing, the
text. A client that edits a remote from `remotes.draft` sends the field back
with `remotes.save`, otherwise it is lost.

**Remotes.** A device sees remotes, not their insides: commands, scripts,
addresses, headers and passwords in them never leave the computer. `remotes.get`
answers `not_approved` until the remote works.

**Remotes of a device.** `remotes.save` makes a new remote or replaces one that
the same device saved. It never takes the ID of a remote that comes with the
agent, that somebody else made, or that a person changed or disabled on the
computer (`forbidden`). The answer is

```json
{"saved": {"approved": true}}
{"saved": {"approved": false, "waits_for": ["command"]}}
```

`approved` means that it works now. That needs no approval if the remote declares
nothing but `input`, `media`, `audio` and `windows`, and the device has all of
these itself (`windows` also for `focus = true`). Otherwise it waits for
`ractl approve`, and `waits_for` names the permissions that are the reason.
Replacing an approved remote ends its approval, unless nothing has changed.
Agents before this answer without `saved`; there every remote waits.

In `remotes.list`, `own` marks the remotes that this device saved and can get with
`remotes.draft`, replace and remove, whether they work or not. `unreviewed` marks
those that work without an approval, for every device that has the permissions.
They stop as soon as the device that saved them loses `edit` or one of these
permissions, or is removed; `remotes.run` then answers `not_approved`. They do not
start programs: the action `focus` only finds an open window. Links and assistants
need a remote that a person has approved.

**Ready-made remotes.** The group `catalogue` is in `features` only while the
person at the computer allows the remotes that come with the agent; otherwise
its requests answer `unavailable`. `catalogue.list` gives an array of `id`,
`name`, `description`, `translations`, `on`, `missing_programs` and `decided`.
`missing_programs` names what the remote needs and this computer lacks: a
program, a desktop such as `GNOME`, or a device. It is left out when nothing is
missing; a client can put the others apart. `decided` is `true` when a person approved or disabled the remote
at the computer, and otherwise left out: a device cannot change it then. Remotes
that are on are in `remotes.list` as `approved`, also for devices without
`edit`, so ask for both lists again after a change. `catalogue.enable` answers
`not_approved` when the remote was disabled at the computer or runs a program
that the user could change; both need `ractl approve`. It answers `forbidden` when the computer has its own version of the
remote, `unavailable` for templates and `not_found` for an unknown ID. The first
two and the templates have to be settled at the computer. `catalogue.disable`
answers `forbidden` when the remote was approved there.

Buttons with `hold` are not run: the client sends `key.event` with that key,
`down` and `up`. For `repeat` it sends `remotes.run` again after the answer to
the one before, at most ten times a second. The computer checks every value
again: type, range and step of a slider, membership in a list, one line of at
most 4096 characters for a field.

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
With an `id`, a `result` confirms that the topics are watched now; events may
come before it. After connecting again a client has to `watch` again. On a slow
connection only the newest state of each topic is kept, and answers go first. A topic without permission is `forbidden` and nothing changes. Position of a
player: reported when it jumps, not while it runs.

**Size of messages.** The limits at the top count the encoded JSON. A client
measures what it is about to send, tells the person when a text or a remote is
too long and never shortens it by itself: a longer message ends the connection.
A remote in a file may have 256 KiB; one that does not fit into a message can
only be edited on the computer. `clipboard.get` answers `too_long` instead of
the text above 512 KiB, or 1000 KiB as JSON. A list of files has at most 500 entries, then `next`
says how to get the following ones; a list of processes 200, the rest is found
with `search`.

**Large data** goes over HTTPS on the same port, never through messages. The
client gets a `url` in an answer, a path that begins with `/t/`. Whoever has it
can use it, there is no other proof of who asks. So it is made of a random
secret, stands for one thing, must not be stored or passed on, and stops
working with the connection that got it. Wrong or old ones are 404. Failures are
JSON `{"code": "…", "message": "…"}` with the codes below. Except for icons and
pictures of players, answers carry `Cache-Control: no-store`, and a service
worker must not keep them either.

- *Icons and pictures of players* (`icon_url`, `art_url`): `GET`, usable in
  `<img>`, as long as the connection lasts.
- *Download:* one `GET`, started within a minute, with `Content-Disposition:
  attachment`. The computer keeps the file open that it checked, so replacing it
  meanwhile changes nothing. To go on after an interruption, ask
  `files.download` again with the same `version` and send the new address a
  `Range`. If the file is a different one now, the answer is `failed`.
- *Upload:* one `PUT` with exactly `size` bytes, started within a minute. The
  answer 201 says that the file is complete and has its name; only then it is
  visible. If the answer is lost, look with `files.list`. An incomplete upload is
  deleted and starts from the beginning. An existing name is refused by
  `files.upload`, and again at the end if it has appeared meanwhile.
- *Both:* two at a time for each device, others get 429. A transfer without
  progress for 30 seconds ends. An upload is refused if it would leave less than
  1 GiB free after all others that wait or run, and ends if that happens on the
  way. If only the connection is lost, a transfer that has started goes
  on; nothing new starts with an old address. If the device is removed or loses
  `files`, it stops at once.
- *Screen:* `GET <url>?after=<number>` with the header `X-Key: <key>` from the
  same answer, so an address alone shows nothing. The answer is a JPEG newer than
  that number, whose own number is in the header `X-Frame`; start with 0. If
  nothing changes for 10 seconds, the answer is 204 and the client asks again.
  One request at a time, so a slow phone gets fewer pictures instead of late
  ones. With 100 ms to the computer and back that is less than 10 pictures a
  second; a client that measures more than 300 ms from asking to showing starts
  again with a smaller `max_width` or `quality`.

**Screen.** Besides the permission, the desktop may ask the person in a dialog
of its own; `screen.start` waits for that up to a minute. As long as a picture is
sent, the computer shows it and offers to stop it. It ends at once with
`screen.stop`, the connection, the permission or when the session is locked.
Pointer messages do not wait for pictures. A tap on the picture is
`pointer.move_to` followed by `pointer.button`, which keep their order. The
position needs a desktop that takes absolute positions, so it has a feature of
its own, `point`. Without it the picture is only for looking, and the pointer is
moved as with a touchpad.

At most two pictures are sent at the same time, counted by connection. `forbidden` also means that the person
refused, or did not choose this monitor. After an end the address is 404. The
list of monitors comes from KWin so far; on other desktops it is `unavailable`,
and so are the picture and the place. `pointer.move_to` uses the last list and
does not need a picture; before the first list it is `not_found`. But `screen.monitors` needs the permission `screen`.

**Clipboard.** Nothing is ever read by itself, only for a `clipboard.get`, and
not while the session is locked. What a password manager marks as secret is
answered like an empty clipboard. An empty text clears it. The computer needs
`wl-clipboard` and a Wayland desktop that shares the clipboard with it, such as
KDE Plasma, else the answer is `unavailable`.

**Players and sounds.** `art_url` is there if the player names a picture in a
file; pictures from the internet are left out, because the computer would have
to load any address that a web page tells a player. `media.set` answers
`unavailable` if the player does not offer one of the changes, and then changes
nothing. On Linux the IDs of sounds come from PipeWire and are never used twice;
the number of a program changes when it opens its sound again. On Windows they
come from Core Audio, an output keeps its own, and players are those that Windows
shows next to its volume. VLC 3 is not one of them.

**Power.** One thing can be scheduled at a time, for everybody: a new one
replaces it and every device with `power` can cancel it. It is given up when the
device that wanted it is removed or its permissions change, and when the agent
ends. Time in which the computer sleeps does not count. `log_out` and
`screen_off` work on KDE Plasma and Windows; `actions` says what works here. A
Windows computer that sleeps whenever its screen is off has no `screen_off`.
`brightness` is that of a built-in screen on Windows, and never set below 1
percent. Changes by others are reported on KDE Plasma only.

**Files.** Paths start with the name of an allowed folder, `Downloads/a/b.pdf`,
and are never absolute. Which folders are allowed is set on the computer.
Nothing outside of them is reachable: `..` and symbolic links are `not_found`,
also if one appears between the check and the use. The `name` of an upload is a
single name that does not begin with a dot. `files.open` refuses programs,
scripts and `.desktop` files, judged by the ending and the first bytes. It shows
the file with the application the desktop uses for it. That application gets a
path, so for `files.open` alone, a program that already runs as the same user
could still replace the file between the check and the use.

**Processes.** Only names are sent, never command lines, which may contain
passwords. `cpu` is measured for 0.3 seconds, so the answer takes that long.
`memory` leaves out what is shared with other programs. Threads of the kernel are
missing. `can_end` is false for programs of other users, for the agent and what
it runs in, and for the desktop itself: ending that would end the session.
`processes.end` asks the program to end; the next list says whether it did.

**Wake on LAN.** The computer that runs the agent wakes others, so it has to be on
and in the same local network. The list belongs to the computer, not to one
device. Packets go only into networks where the agent listens. Nobody answers
them: the empty result means that they were sent. The other computer has to allow
it in its firmware and for its network card. `own` helps to add this computer to
another one.

**Lights.** The group is in `features` only while the computer has lights. All
values are the same for every maker: `level` 0 to 1, `temperature` from 0, the
warmest white of that light, to 1, `hue` 0 to 360 and `saturation` 0 to 1.
`has_level`, `has_temperature` and `has_color` tell what it can do; the rest of a
change is left out. `temperature` is missing while it shows a colour, and `color`
while it is white. A change of how it shines also turns it on.

A light without power is no error: `available` is `false`, in the list and in the
answer to `lights.set`, which then did nothing. A client sends the next change of
a light after the answer to the one before. Keys, tokens and addresses are in no
message; they are given on the computer, see [SETUP.md](SETUP.md).

**Updates.** `update.get` tells the version that runs and whether there is a newer
one. It answers from memory; the agent looks once a day by itself. A release without a
right signature is not offered.

```json
{"id": 1, "type": "update.get"}
{"update": {"version": "0.3.0", "possible": true, "checked": 1798640000,
            "available": {"version": "0.4.0", "setup": true}}}
```

| Field | Meaning |
|---|---|
| `available` | only when there is a newer version. Its `setup`: afterwards somebody has to run `remoteanything-setup` at the computer |
| `possible` | `false`: this agent cannot update itself, it is done at the computer |
| `package` | the agent came as a package, `rpm` or `deb`: tell the person to download the new one at the computer and open it, not to run `install.sh` |
| `installing` | an update is in progress |
| `setup` | the version that runs still needs `remoteanything-setup` at the computer |
| `checked` | when it last looked, in seconds since 1970; missing before the first time |
| `failed` | the last update did not work: `version` (may be missing), `message` in English, `at` |

What is `false` is left out, except `possible`.

`update.install` has no fields. It answers at once with the same data and
`installing`, before anything is downloaded. Then ask `update.get` every second or
two. The connection ends when the agent restarts, usually within a minute; the
address, the certificate and the pairing stay. After connecting again

- `version` is the new one: it worked. `installing` is missing already, although
  the computer watches the new version for a few more seconds,
- `failed` is there: it did not, and the version before runs,
- neither, and `installing` is missing: the agent was restarted in between, ask the
  person to try again. Without `available` there was no newer release after all.

A version that does not start is replaced by the one before within about 45
seconds, so keep connecting for two minutes before telling that the computer is
gone. If the computer is turned off in the middle, the same happens at the next
login. A failure from earlier disappears when the next update starts. Load
the web client again after the update, the computer serves a new one.

`update.install` answers `unavailable` when an update is in progress already or
the new version is still watched, when
it is not `possible`, or when updates are off, and `forbidden` without the
permission. With updates off the feature `update` is missing.

**Links.** `links.create` returns `/#run?s=<secret>`, once; the computer stores
only its hash. Behind the address of the computer this is a link for a shortcut,
an NFC tag or another person. Whoever has it can use that one control with that
one value until `valid_until`, and nothing else, without pairing. The part after
`#` stays in the browser, so the secret appears in no log on the way.

Opening it shows the web client with the name of the button, which has to be
pressed: programs that preview links, and pages that open one, must not start
anything. `POST /run` with the JSON `{"secret": "…"}` answers `{"name": "…",
"valid_until": …}`; with `"press": true` it presses. The answer to that tells
whether it worked, never what a command printed. A shortcut on a phone may send
the same without showing a page.

The link belongs to the version of the remote that was approved when it was
made, to the value, and to the device that made it. A remote that comes with the
agent has changed when it does something else, not when an update only changes how it looks. If the remote changes, is
switched off, or the device is removed or loses the permission `links` or one
that the remote needs, the link stops working for good, also if the change is taken back. The
answer is then 404, as for a wrong secret. Unknown secrets count as failed
attempts, old ones do not. If a press fails, the answer is 502 and the reason is
in the log of the computer. The list shows `broken` and when a link was last used, and the log
has an entry for every press.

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
