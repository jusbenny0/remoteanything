# Mouse and keyboard on Wayland

Wayland has no way for one program to send input to others. Two routes exist
on KDE Plasma. This is what was found on Plasma 6.8.4 and why the agent uses
uinput.

| | uinput (chosen) | RemoteDesktop portal with libei |
|---|---|---|
| How | the kernel creates a virtual mouse and keyboard | the desktop hands out an input connection after asking |
| Works on | every desktop; while the screen is locked it should too (not tested) | desktops whose portal offers it; Plasma does (interface version 2, keyboard, pointer and touch) |
| Permission | access to `/dev/uinput`, set up once by the administrator | a dialog; how long a stored consent lasts on Plasma is not verified |
| Phone use | works right after login, nobody has to be at the computer | the dialog must be answered at the computer first |
| Pointer | relative, goes through the desktop's acceleration; a second device with absolute positions only for taps on the picture of the screen | relative and absolute |
| Text | key positions only | key positions, with the keymap provided by the desktop; whether Plasma accepts characters directly is not verified |
| Risk | any program of the user can create input devices | limited to the program that was allowed |

The deciding point is the phone lying next to a television: it must work after
a restart without walking to the computer. The cost is that the user account
as a whole may create input devices. The udev rule keeps this small: `uaccess`
gives access only to the person logged in locally, not to a group and not to
other users or remote sessions.

The portal route was only inspected over D-Bus, not used, because it needs a
person to answer its dialog. It stays interesting for sandboxed installations
such as Flatpak. A second backend has to implement the `Sink` trait in
`crates/daemon/src/input`.

## Typing text

A virtual keyboard sends key positions, and the desktop decides which character
each one means. So the agent

1. asks KWin for the configured layouts (D-Bus) and their variants
   (`kxkbrc`, KWin does not report them),
2. compiles each with libxkbcommon and simulates every key with Shift and
   AltGr to learn which characters it gives, including those made of a dead
   key and a letter (`ď`, `ť`, `ň`, `Ř`…),
3. uses the active layout if it has all characters, otherwise another
   configured one, and switches back afterwards.

If no layout has a character, nothing is typed and the client gets
`unsupported_text` with the missing characters. Emoji are the common case. For
Czech, a Czech layout must be among the configured ones; it need not be active.

Known limits:

- Desktops other than Plasma do not tell their layouts; `layouts` in
  `config.toml` names the active one, and there is no switching.
- Physical modifier keys held down during typing affect the result.
- Dead keys rely on the application combining them, as with a real keyboard.
- Letters, digits and signs in combinations mean what they type (`ctrl+z` is
  right on QWERTZ, `7` is a seven under `cz`). If a digit or a sign needs Shift
  or AltGr in the active layout, a shortcut with Ctrl, Alt or Meta is pressed in
  another configured layout that does without. With only one layout, Shift or
  AltGr is held too, as a person would do it: `ctrl+1` under `cz` or `fr` holds
  Shift, `ctrl+[` under `de` holds AltGr. Plasma, Qt programs and Firefox take
  the first for the shortcut without Shift. Chromium does not, and Plasma cannot
  tell `meta+shift+1` from `meta+1` there, just as from a real keyboard. A second
  layout such as `us` solves both. What no layout has uses its position on a US
  keyboard.
- Keys that are held (`key.event`, `hold`) use the position, except letters.

## Pointer

Fractions of a pixel are added up, so slow movements are not lost. Wheel events
use the high resolution axes and also report whole notches for older programs.
The virtual device appears in the system settings as "RemoteAnything virtual
input" from the first use until the agent stops; its speed can be set there.

## Testing

`cargo test` uses recorded events only. `tests/live/run.sh` moves the real
pointer and types into a window of its own; it refuses to start while the mouse
is moving and stops if its window loses the focus.
