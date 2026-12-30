# Remote catalogue

RemoteAnything comes with 72 ready-made remotes. The first `ractl pair` shows
which of them fit this computer and asks once whether to put them on your
phones. After a yes they are under Remotes on the phone, and the others are
under **+**, each with a switch. Nothing has to be copied or approved one by one.

- **On by themselves** are remotes whose program is installed, such as VLC,
  Firefox or Impress, and those of the desktop that is running: Plasma, GNOME
  or Sway. Without Impress there is the slide clicker, with a browser also
  YouTube. A program installed later brings its remote within a minute.
- **On request** are those that repeat what the phone has anyway (volume,
  power, touchpad), second ones for the same program, and those that need
  settings in the program, see [below](#how-the-controls-work). The phone shows
  apart those that cannot work here: the program, the desktop they are for or a
  device such as an optical drive is missing.
- **Only on the computer** are the four templates under Home. They need your
  addresses and names first, see [your own version](#your-own-version).

A phone needs the permission `edit` to turn remotes on and off, which it has
after pairing, and every permission of a remote to use it. Turning one on gives
no phone a new permission. The switches belong to the computer, so all phones
see the same.

```sh
ractl catalogue          # all, what is on and what is missing
ractl catalogue on       # shows the list and asks
ractl catalogue off      # phones see only what you approved one by one
ractl disable vlc        # turns one off, ractl approve vlc turns it on
```

What you disable or approve this way, phones cannot change.

After `off`, or a no to the question, every remote needs its own
[approval](REMOTES.md#approval), these too: `ractl approve vlc`.

The yes covers these remotes exactly as they come with the program, also in its
later versions, so an update brings improved remotes by itself. If a remote
starts a program that belongs to you and not to the system, for example
`obs-cmd` in your home directory, it stays off until you approve that remote.

What you approved one by one stays approved after an update, and links to these
remotes keep working, unless the update changes
[what the remote does](REMOTES.md#approval). Then approve it and make the links
again.

## Your own version

```sh
ractl show vlc > vlc.toml
ractl import vlc.toml    # after editing; shows it and asks
```

A file with the ID of a ready-made remote takes its place. It needs approval as
any file, updates never touch it, and the phone cannot turn it on or off. Delete
it from `~/.config/remoteanything/remotes` to get the original back.
`ractl remotes` lists such files, also copies that an older version left there.

## Choose a remote

An agent offers only remotes for its own system: those of Windows do not show on
Linux, and those for KDE, GNOME and Linux programs do not show on Windows.

| Task | Files |
| --- | --- |
| Pointer and keys | [Touchpad](../remotes/touchpad.toml), [Navigation](../remotes/navigation.toml), [Digits](../remotes/digits.toml), [Function keys](../remotes/function-keys.toml) |
| Desktop and displays | [Windows desktops](../remotes/windows-desktops.toml), [Windows: arrange](../remotes/windows-snap.toml), [Plasma windows](../remotes/plasma-windows.toml), [Plasma desktops](../remotes/plasma-desktops.toml), [GNOME windows](../remotes/windows.toml), [GNOME workspaces](../remotes/workspaces.toml), [Sway workspaces](../remotes/sway.toml), [Projector](../remotes/projector.toml), [GNOME magnifier](../remotes/magnifier.toml), [X11 display](../remotes/monitor.toml), [Backlight](../remotes/brightness.toml) |
| Computer | [Lock and sleep](../remotes/power.toml), [System load](../remotes/performance.toml), [Disc tray](../remotes/disc.toml), [KDE launcher](../remotes/kde-launcher.toml), [File manager](../remotes/files.toml), [GNOME Terminal](../remotes/terminal.toml), [Konsole](../remotes/konsole.toml), [Steam](../remotes/steam.toml), [Minecraft movement](../remotes/minecraft.toml) |
| Presentations | [Slide clicker](../remotes/slides.toml), [LibreOffice Impress](../remotes/impress.toml), [Google Slides](../remotes/google-slides.toml), [Okular presentation](../remotes/okular.toml) |
| Browser | [Browser](../remotes/browser.toml), [Browser tabs](../remotes/tabs.toml), [Web reading](../remotes/reading.toml) |
| Reading and study | [Okular reading](../remotes/okular-read.toml), [Evince](../remotes/evince.toml), [Calibre reader](../remotes/calibre.toml), [Zathura](../remotes/zathura.toml), [LibreOffice Writer](../remotes/writer.toml), [Anki review](../remotes/anki.toml) |
| Photos and artwork | [Gwenview](../remotes/gwenview.toml), [feh slideshow](../remotes/feh.toml), [GIMP](../remotes/gimp.toml), [Krita](../remotes/krita.toml) |
| Production and code | [Blender timeline](../remotes/blender.toml), [Kdenlive](../remotes/kdenlive.toml), [OBS recording](../remotes/obs.toml), [VS Code](../remotes/vscode.toml), [Blender views](../remotes/blender-views.toml) |
| Meetings and chat | [Zoom meeting](../remotes/zoom.toml), [Teams web](../remotes/teams.toml), [Discord voice](../remotes/discord.toml), [Telegram Desktop](../remotes/telegram.toml) |
| Sound and music | [Volume](../remotes/volume.toml), [Music](../remotes/music.toml), [Spotify](../remotes/spotify.toml), [MPD](../remotes/mpd.toml), [cmus](../remotes/cmus.toml), [Rhythmbox](../remotes/rhythmbox.toml), [Audacious](../remotes/audacious.toml), [JRiver Media Center](../remotes/jriver.toml) |
| Video | [Video](../remotes/video.toml), [VLC](../remotes/vlc.toml), [VLC on Windows](../remotes/vlc-windows.toml), [mpv](../remotes/mpv.toml), [Navigation](../remotes/navigation.toml), [Kodi](../remotes/kodi.toml), [Plex Desktop](../remotes/plex-desktop.toml), [Plex Media Player](../remotes/plex.toml), [Jellyfin](../remotes/jellyfin.toml), [Stremio Web](../remotes/stremio.toml) |
| Streaming | [YouTube](../remotes/youtube.toml), [Netflix and Disney+](../remotes/netflix-disney.toml), [Prime Video](../remotes/prime-video.toml), [Vimeo review](../remotes/vimeo.toml) |
| Home (templates) | [Home Assistant light](../remotes/home-assistant.toml), [Hue scenes](../remotes/hue.toml), [Home Assistant switch](../remotes/home-switch.toml), [Infrared volume](../remotes/ir-volume.toml) |

Some generic remotes (browser, slide clicker, desktop shortcuts) are on but kept
under "More remotes" on the phone. A search finds them, a favourite one stays in
the list, and one that you switched on yourself does too.

## How the controls work

The phone shows the main controls first. The rest appear when you pull down the
handle below them. A
numeric keypad keeps its whole grid together, and Kodi shows its direction pad
with volume and play/pause. Other remotes have at most six primary controls. For example,
VLC starts with volume, full screen, play/pause and two ten-second jumps.
Expand it for playlist, subtitles, audio tracks, playback speed, sync and
frame controls.

**One program.** On Plasma, a remote for one program brings its window to the
front before it presses a key, and presses nothing when the program is not
running. Other desktops do not tell about windows, and a web page cannot be told
from others in a browser: YouTube, Netflix and Disney+, Prime Video, Vimeo,
Stremio Web, Teams web, Google Slides and the slide clicker. These, Minecraft
and JRiver Media Center have to be focused first.

**Focused apps.** There, keys always go to the focused window. Application IDs are
suggestion hints. They cannot select a tab or focus an app. Focus a web
video before using its keys. Use the documented default keymap. Digits
and signs work in every layout of the computer, see [INPUT.md](INPUT.md#typing-text).
Enable Emulate Numpad for Blender views. Assign the three Discord bindings
listed in its file. Keep only one VLC instance open when mixing shortcuts
and MPRIS. Terminal programs and browser sites cannot be identified reliably
by the surrounding terminal or browser window.

**Media.** The agent sends transport and relative seeks directly over MPRIS.
Music and Video prefer a playing session, then a paused one. App-specific
remotes select only matching players. Check `media.players` if a player is
missing. Enable its MPRIS integration where needed. MPD needs a running
[mpd-mpris](https://github.com/natsukagami/mpd-mpris) or
[mpDris2](https://github.com/eonpatapon/mpDris2). A volume slider always adjusts
system output. In VLC, Louder and Quieter change its own volume
over MPRIS, in others with their keys. Seeking, stop and track navigation depend on the stream.

**Browser sessions.** Both [Firefox on Linux](https://support.mozilla.org/en-US/kb/control-audio-or-video-playback-your-keyboard)
and [Chromium with D-Bus](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/components/system_media_controls/linux/README.md)
publish MPRIS controls. Start playback first. The browser and the site's
[Media Session handlers](https://developer.mozilla.org/en-US/docs/Web/API/Media_Session_API)
determine which actions work. Try Music for SoundCloud, Pandora, Apple
Music and YouTube Music, or Video for Twitch, Crunchyroll and Hulu. These
are conditional browser mappings. No individual service, subscription or
live stream was tested. Microsoft documents [Edge for Linux](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems)
and its [browser commands](https://learn.microsoft.com/en-us/deployedge/edge-learnmore-configurable-edge-commands).

**Local tools.** `ractl catalogue` and the phone tell which program is missing.
A present tool may still need hardware, a running service or a supported session. Start Steam first.
OBS uses `obs-cmd` with an authenticated OBS WebSocket v5 connection.
Configure it in the agent environment. Its scene buttons expect the scene
names written in the file. System load returns text in the run
result. Power can disconnect the phone.

**Four setup templates.** For infrared volume, configure a transmitter and
replace the receiver and key names with the output of
[`irsend list`](https://www.lirc.org/html/irsend.html). The three HTTP
templates expect a separately configured loopback relay on port 8124 that
adds a Home Assistant bearer token upstream. Only allow the specified POST
paths and entity IDs, and only where local callers are trusted. Replace
the example light, switch and imported Hue scene IDs in
[your own version](#your-own-version). Keep
credentials and webhook secrets out of TOML: it is a plain file that people
share. Clients never get the actions. Without the appropriate relay they do nothing.
See the [REST API](https://developers.home-assistant.io/docs/api/rest/),
[Hue scenes](https://www.home-assistant.io/integrations/hue/#scenes),
[TellStick](https://www.home-assistant.io/integrations/tellstick/) and
[Telldus Live](https://www.home-assistant.io/integrations/tellduslive/).

**Czech.** Every file has its Czech texts in `[translations.cs]`, see
[Translations](REMOTES.md#translations). A test fails when a text has no Czech
one, or when a translation belongs to no text of the file.

## Verification

Each file records references and a check date. Run
`cargo test --locked -p remoteanything-protocol --test catalogue` to validate
the catalogue without executing actions. On 2026-12-30 a separate agent
check used a private D-Bus session and a simulated VLC instance. It received
play/pause, previous, next and both signed ten-second seeks. An absent Spotify
target did not reach VLC. The agent also reported a missing OBS utility and
returned real load and memory data. Real players, shortcuts, phone rendering,
desktop launches, devices and external services still need live checks.
