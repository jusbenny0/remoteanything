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
| `focus` | `app`: brings its last used window to the front, or starts it if the device has `launch` too | `windows` |
| `volume` | `set = { level, delta, mute }` | `audio` |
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

## Approval

A remote runs only after a person approved it on the computer:

```sh
ractl import lights.toml     # installs, shows it and asks
ractl approve lights         # asks again later
ractl disable lights
ractl log
```

The approval belongs to the exact content. Whoever changes the file, in an
editor or through MCP, switches the remote off until it is approved again. A
phone also needs every permission the remote declares. Phones see how an
approved remote looks, never its actions, sources and headers.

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
