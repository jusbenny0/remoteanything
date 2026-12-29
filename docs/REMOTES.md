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
| `button` | `id`, `label`, `actions`, optional `icon`, `width` |
| `label` | `text` |
| `touchpad` | needs `input` |
| `volume` | slider, needs `audio` |

| Action | Fields | Permission |
|---|---|---|
| `keys` | `keys`, for example `ctrl+l` | `input` |
| `text` | `text` | `input` |
| `media` | `command`, as in the protocol | `media` |
| `volume` | `set = { level, delta, mute }` | `audio` |
| `power` | `action` | `power` |
| `launch` | `app`: desktop file ID such as `org.kde.dolphin` | `launch` |
| `command` | `argv`: program and arguments, no shell; `timeout_s` (30) | `command` |
| `script` | `interpreter` (`sh`, `bash`, `python3`), `source`, `timeout_s` | `command` |
| `http` | `method`, `url`, optional `headers`, `body` | `http` |
| `wait` | `ms`, up to 10000 | |

Actions run in order and stop at the first failure. Unknown fields, undeclared
permissions and undeclared hosts make the file invalid. HTTP redirects are not
followed.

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
phone also needs every permission the remote declares.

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
