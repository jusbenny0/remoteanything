# Remotes

A remote is one TOML file: a layout, the actions behind its buttons and the
permissions these need. Examples are in [`examples/remotes`](../examples/remotes).

```toml
format = 1
id = "lights"                  # lowercase letters, digits, dashes; also the file name
name = "Lights"
description = "Lamp in the study"
permissions = ["http"]
http_hosts = ["lamp.local"]    # the only hosts it may contact
icon = "light"                 # optional
apps = ["org.kde.kate"]        # optional: offered first while one of these is in use

[[rows]]
controls = [
  { type = "label", text = "Study" },
  { type = "button", id = "toggle", label = "Lamp", icon = "light", width = 2, actions = [
    { do = "http", method = "POST", url = "http://lamp.local/toggle" },
  ] },
]
```

Rows go from top to bottom, controls from left to right. `width` (1 to 12) is
relative to the other controls in the row.

A row can have `more = true`. Show the other rows in order on first open,
then reveal the extra rows together on expansion. A client can also show
all rows. At least one non-empty row must be visible initially. Collapsing
rows never changes permissions, button IDs, approval or what a client can
invoke. Include every row in the approval preview.

`apps` contains desktop IDs without the `.desktop` suffix or window classes.
Clients use it to offer the remote that fits the active window.
A browser ID cannot identify a particular tab.

With `focus = true`, `keys` and `text` are only for `apps`. Before each of them
the agent looks which window is in front. If it is not one of theirs, their last
used window comes to the front first; without one nothing is pressed and the
answer is `not_found`. This needs KDE Plasma. Other desktops do not tell which
window is in front, so there the keys go to it as they do without `focus`.

With several windows of these applications open, the one in front gets the keys.
If another program is in front, the one used last comes forward. The window of
a `keyboard` control comes to the front when the keyboard is opened; what is
typed afterwards goes to whatever is in front then. `hold` and `touchpad` are
not covered.

The ready-made remotes for web pages (YouTube, Netflix and Disney+, Prime Video,
Vimeo, Stremio, Teams, Google Slides) use this with the browsers, Stremio and
Teams also with their own programs. No browser tells which page a tab shows: the
keys go to the tab that is open in that window, whatever it is. A page installed
as an app of its own may not count as a browser, so nothing is pressed there.

Remotes without `focus` press keys wherever you are, on purpose: digits and
function keys, the slide clicker (any presentation program), the shortcuts of
the desktop (`magnifier`, `projector`, `plasma-desktops`, `plasma-windows`,
`windows`, `workspaces`), and `jriver` and `minecraft`, whose windows cannot be
told by a fixed name.

```toml
format = 1
id = "video"
name = "Video"
apps = ["vlc", "org.videolan.VLC"]
permissions = ["media"]

[[rows]]
controls = [
  { type = "button", id = "play", label = "Play / pause", actions = [
    { do = "media", command = "play_pause", player = "vlc" },
  ] },
]

[[rows]]
more = true
controls = [
  { type = "button", id = "back", label = "Back 10 s", actions = [
    { do = "media_seek", offset_ms = -10000, player = "vlc" },
  ] },
]
```

For the actions `media`, `media_seek` and `volume`, `player` matches a whole
MPRIS ID or a family of instances separated by a dot. For example, `vlc` matches
`vlc.instance42` and excludes `vlcx`. Prefer a playing match, then a paused
match. If no match exists, return `not_found`. Omit `player` to choose among all
players, or, with `volume`, to change the volume of the computer.
The direct `media.control` and `media.seek` requests still use exact IDs.
Offsets are signed, nonzero milliseconds that must fit in microseconds on
D-Bus. Players decide whether a track can seek.

For approved files, `remotes.list` and `ractl remotes` report missing
bare command names in `missing_programs` when the agent cannot find an
executable on its PATH. This hint covers action and source commands. It
does not inspect scripts, explicit paths, arguments or running services.
Launching the command can still fail after the check.

| Control | Fields |
|---|---|
| `button` | `id`, `label`, `actions`, optional `icon`, `width`; `repeat = true` presses again while held |
| `button` with `hold` | `id`, `label`, `hold`: a key that is down as long as the button, instead of `actions`; needs `input` |
| `toggle` | `id`, `label`, `on` and `off` (actions), optional `icon`, `state`, `on_when` |
| `slider` | `id`, `label`, `min`, `max`, `step` (1), `actions`, optional `state` |
| `list` | `id`, `label`, `actions`, and `items = [{ value, label }]` or `source`; optional `state` |
| `field` | `id`, `label`, `actions`: a line of text to write |
| `value` | `id`, `state`, optional `label`: text from the computer |
| `now_playing` | picture, title and position; optional `player`; needs `media` |
| `keyboard` | opens the keyboard, needs `input` |
| `label` | `text` |
| `touchpad` | needs `input` |
| `volume` | slider, needs `audio` |

| Action | Fields | Permission |
|---|---|---|
| `keys` | `keys`, for example `ctrl+l` | `input` |
| `text` | `text` | `input` |
| `media` | `command`, as in the protocol; optional `player`: beginning of its ID, such as `vlc` | `media` |
| `media_seek` | signed `offset_ms`, optional `player` | `media` |
| `focus` | `app`: brings its last used window to the front, or starts it if the device has `launch` too | `windows` |
| `volume` | `set = { level, delta, mute }`; with `player`, the volume of that player itself, without `mute` | `audio`, with `player` `media` |
| `power` | `action` | `power` |
| `launch` | `app`: desktop file ID such as `org.kde.dolphin` | `launch` |
| `command` | `argv`: program and arguments, no shell; `timeout_s` (30) | `command` |
| `script` | `interpreter` (`sh`, `bash`, `python3`), `source`, `timeout_s` | `command` |
| `http` | `method`, `url`, optional `headers`, `body` | `http` |
| `wait` | `ms`, up to 10000 | |

A command or script is over when the program itself ends. What it leaves in the
background goes on without a time limit, but for an application `launch` is
better: its output does not depend on the agent, so it also survives a restart
of the agent.

Actions run in order and stop at the first failure. Unknown fields, undeclared
permissions and undeclared hosts make the file invalid. HTTP redirects are not
followed.

## Values

A toggle, slider, list or field gives its actions a value: `true` or `false`, a
number, the `value` of the item, or the text. `{value}` stands for it in

- `text`,
- the arguments of `command`, always as part of one argument,
- `url` (escaped) and `body` of `http`.

A `script` finds it in the environment variable `VALUE`, never in its source.
Other places and other controls do not replace anything. A value cannot choose
the program: `{value}` in the first argument is not replaced.

The computer checks a value before it is used, whoever sends it: `true` or
`false`, a number between `min` and `max` on a `step`, an item of the list, one
line of at most 4096 characters. That does not make every text safe for every
program: as an argument of its own, `--output=/home/…` is an option for many of
them. Write `argv = ["program", "--", "{value}"]` if the program knows `--`, or
check the text in a script. The same holds for programs that read an argument as
code, such as `sh -c` or `ssh`.

`state` and `source` say where a shown value comes from:

| `from` | Fields | Permission |
|---|---|---|
| `command` | `argv`, `every_s` (5) | `command` |
| `script` | `interpreter`, `source`, `every_s` | `command` |
| `http` | `url`, optional `headers`, `pointer` such as `/state/on`, `every_s` | `http` |
| `player` | `field`: `status` `title` `artist` `album` `shuffle` `repeat` `volume`; optional `player` | `media` |
| `volume`, `muted` | | `audio` |
| `brightness` | | `power` |

```toml
{ type = "toggle", id = "lamp", label = "Lamp",
  state = { from = "command", argv = ["lamp", "state"], every_s = 10 },
  on = [{ do = "command", argv = ["lamp", "on"] }],
  off = [{ do = "command", argv = ["lamp", "off"] }] }
```

(In a file, TOML wants an inline table on one line.)

Sources run **without anybody pressing a button**, but only in an approved
remote and only while a phone shows it, at least 2 seconds apart, one at a time
and at most 5 seconds long. After an action they are read again at once. The
approval lists them like actions, and the log has one entry when watching
starts. A source for a `list` prints one item per line, `value` or
`value<Tab>label`, at most 200. When reading fails, the phone hears only that it
did, not what was printed; look with `REMOTEANYTHING_LOG=debug` on the computer. In an
address, `.` and `..` are refused as a value.

## Translations

A remote can carry its name, description and labels in other languages. The
table is the last thing in the file, its keys are the texts as they are written
above it:

```toml
[translations.cs]
"Lamp" = "Lampa"
```

The language is a code of two or three small letters. A text without a
translation is shown as it is, and so is a label that somebody has changed and
whose old key no longer fits. A remote without the table is never translated.
What a `source` prints is not translated either. The same text has one
translation in a file, but another file can translate it differently.

The table is part of the file: changing it asks for approval again, and agents
older than this field refuse a file that has it.

## Approval

The [ready-made remotes](CATALOGUE.md) are allowed all at once, as they are. Any
other remote runs only after a person approved it on the computer, except for
simple ones made on a phone (below):

```sh
ractl import lights.toml     # installs, shows it and asks
ractl approve lights         # asks again later
ractl disable lights
ractl log
```

A remote that a phone saves works at once if it only presses keys, types,
controls players, the volume or windows, and that phone may do all this itself.
It could do the same without a remote. Anything that runs a command, starts a
program, contacts a host or changes the power waits for the approval, also when
it is added later. So does a remote made by an assistant. What works this way

- stops when the phone that saved it is removed or loses the permission `edit` or
  one that the remote uses,
- runs on another phone only if that one has the permissions too,
- cannot be used by assistants and links before you approve it,
- is marked in `ractl remotes`. `ractl disable` turns it off, and phones cannot
  turn it on or replace it. A phone with `edit` can still save another one; take
  `edit` from it to prevent that.

The phone can change and delete what it saved, also after your approval. A changed
remote needs a new one if it does more than the above.

The approval belongs to the exact content. Whoever changes the file, in an
editor or through MCP, switches the remote off until it is approved again. A
phone also needs every permission the remote declares. Phones see how an
approved remote looks, never its actions, sources and headers.

A ready-made remote that you approved one by one is different, because it can
change only together with the program. An update that gives it other names,
labels, icons, translations or another layout keeps the approval. One that
changes what it does ends it: actions, permissions, hosts, sources, the
applications its keys go to, or a button more or less. As soon as you put your
own file in its place, the exact content counts again.

The approval also covers the user's own files that a `command` runs: the
program itself, executable arguments and arguments after an interpreter such as
`bash`, `env python3.14` or `make -f`. `ractl approve` lists them. If one changes, the remote is
switched off. This has limits. Not noticed are

- arguments of interpreters that the agent does not know, unless the file is
  executable, and files named inside an argument, as in `--file=a.sh` or
  `bash -c ". a.sh"`,
- a link of the user that leads to a program of the system, if it is later
  turned to another one of these,
- the `.desktop` file behind `launch`: an application of the user in
  `~/.local/share/applications` can change what an approved remote starts,
- files that such a script loads or runs itself, and paths inside a `script`,
- programs of the system (owned by root and not writable by others), which
  change with every update,
- a file replaced in the instant between the check and the start,
- for files above 4 MiB, only size, inode and change time are compared.

The preview shows control characters, invisible characters and characters that
change the reading direction as `\u{…}`.

What permissions do **not** do: they are not a sandbox. An approved `command`
or `script` can do anything the user can. Read it before approving.

Every run is recorded in `~/.local/state/remoteanything/runs.jsonl` with the
time, who asked, the button and the result. Typed text and command output are
not recorded.

## Assistants (MCP)

`remoteanything-mcp` lets an assistant list and run approved remotes, and draft
remotes and scripts. For Claude Code:

```sh
claude mcp add --scope user remoteanything -- ~/.local/bin/remoteanything-mcp
```

| Tool | |
|---|---|
| `list_remotes`, `show_remote`, `run_log` | read |
| `run_remote` | presses a button of an approved remote |
| `create_remote`, `create_script` | saves a draft that stays disabled |

Drafts can replace earlier drafts, never something the user wrote, edited,
approved or disabled.
The server talks to a separate socket that has no command to approve, pair or
revoke, and `ractl approve` insists on a terminal. This stops an assistant
that only has these tools. An assistant that may also run arbitrary commands as
the same user can do whatever the user can, including approving; only its own
permission settings limit that.
