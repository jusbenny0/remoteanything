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

The phone shows the main controls first and the rest under **More**. A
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

## Unified Remote comparison

The [public catalogue](https://www.unifiedremote.com/remotes) advertises
125 rows. [Browse All](https://www.unifiedremote.com/remotes/all) lists
[Launcher](https://www.unifiedremote.com/remotes/launcher) twice at the
same URL. We count 124 distinct entries, using only names and purposes.
When a detail page was unavailable, we used the purpose indicated by the
listing. Several apps share one set of controls.

- **Remote** (35) links to a file for the named task. The scope column
  describes what it does. This does not imply identical features.
- **Covered by** (38) points to another remote, a template or a local
  tool. Some cover only part of the original.
- **Built in** (10) is a screen of the phone client, without a remote.
- **Planned** (2) needs a feature that is not finished.
- **Phone only** (1) is a feature of the phone rather than of a computer.
- **No Linux target** (38) means the specified client, platform or
  legacy interface has no verified native Linux route here. This leaves open
  third-party ports, compatibility layers and untested hardware.

| Unified Remote | Scope or limitation | Where | Status |
| --- | --- | --- | --- |
| Amazon Prime Video | Web video with captions and seeking | [Prime Video](../remotes/prime-video.toml) | Remote |
| Anki | Reveal and grade flashcards | [Anki review](../remotes/anki.toml) | Remote |
| Basic Input | Move and click with the touchpad and open the client keyboard. | [Touchpad](../remotes/touchpad.toml) | Remote |
| Beamer | Stream to Apple TV. The reference targets a Mac sender. | — | No Linux target |
| Blender Numpad | Change viewport orientation with Blender’s Emulate Numpad enabled. | [Blender views](../remotes/blender-views.toml) | Remote |
| Blender Numpad Advanced | Orbit, swap projection and select the opposite views in More. No independent hardware keypad events. | [Blender views](../remotes/blender-views.toml) | Remote |
| Boxee (Keyboard) (Legacy) | Discontinued Boxee desktop client. No supported keymap for the legacy release. | — | No Linux target |
| Boxee Advanced (Legacy) | Legacy Boxee network interface. No current service to target. | — | No Linux target |
| BSPlayer | Play video and navigate DVDs. No native Linux BSPlayer bindings verified. | — | No Linux target |
| CD/DVD Tray | Eject or close the optical tray | [Disc tray](../remotes/disc.toml) | Remote |
| Chrome | History, tabs, search, address bar and pointer in Chrome. | [Browser](../remotes/browser.toml), [Browser tabs](../remotes/tabs.toml) | Remote |
| Command | Approved command actions, including diagnostics. No unrestricted shell prompt. | [Desk](../examples/remotes/desk.toml) | Covered by |
| Crunchyroll (Web) | Browser MPRIS playback while Crunchyroll owns the session. | [Video](../remotes/video.toml) | Covered by |
| Custom HTTP | HTTP templates for lights and scenes through a local relay. | [Home Assistant light](../remotes/home-assistant.toml), [Hue scenes](../remotes/hue.toml) | Covered by |
| Custom IR | Configure receiver codes with LIRC and a supported transmitter. | [Infrared volume](../remotes/ir-volume.toml) | Covered by |
| Custom IR (Offline) | IR sent by the phone itself, without a computer. This needs hardware in the phone, not a Linux target. | — | Phone only |
| Custom Keys | Two-key example showing how to send a shortcut. | [Slide clicker](../remotes/slides.toml) | Covered by |
| Custom Run | Example starting desktop applications by ID. | [KDE launcher](../remotes/kde-launcher.toml) | Covered by |
| Custom Scripts | The Desk example demonstrates scripts outside the catalogue. | [Desk](../examples/remotes/desk.toml) | Covered by |
| Custom USB-UIRT | Adapt the LIRC template if lircd can send through your USB-UIRT model. Hardware untested. | [Infrared volume](../remotes/ir-volume.toml) | Covered by |
| Disney+ | Web video including intro skip | [Netflix and Disney+](../remotes/netflix-disney.toml) | Remote |
| DVBViewer EN | Navigate live TV. No native Linux DVBViewer controls verified. | — | No Linux target |
| Edge | Edge for Linux. Shared history, search, address and tab actions. | [Browser](../remotes/browser.toml) | Remote |
| EyeTV | Watch TV in the Mac client. No Linux EyeTV target verified. | — | No Linux target |
| File Manager | Keys for the focused file manager. The phone also browses, downloads and uploads files itself. | [File manager](../remotes/files.toml) | Covered by |
| Firefox | Browse, switch tabs, enter addresses and search within a page. | [Browser](../remotes/browser.toml), [Browser tabs](../remotes/tabs.toml), [Web reading](../remotes/reading.toml) | Remote |
| foobar2000 | Play music in foobar2000. No native Linux command interface verified. | — | No Linux target |
| GOM Player | Watch videos in GOM Player. No native Linux bindings verified. | — | No Linux target |
| Google Music | For the successor YouTube Music use browser MPRIS. The original Google Music service is retired. | [Music](../remotes/music.toml) | Covered by |
| Google Presentation | Present slides and point to content | [Google Slides](../remotes/google-slides.toml) | Remote |
| Groove | Play music in the Windows Groove app. No Linux target. | — | No Linux target |
| HBO GO | Browser playback where the current regional service publishes a session. No legacy HBO GO API. | [Video](../remotes/video.toml) | Covered by |
| Hulu (Desktop) | The Hulu desktop client is discontinued. Web playback has a separate entry. | — | No Linux target |
| Hulu (Web) | Browser MPRIS playback and seeking when advertised. | [Video](../remotes/video.toml) | Covered by |
| Internet Explorer | Browse in Internet Explorer. No Linux target. | — | No Linux target |
| iPhoto | Browse an iPhoto library. The reference targets a Mac app. | — | No Linux target |
| IrfanView'er | View images in IrfanView. No native Linux keymap verified. | — | No Linux target |
| iTunes | Browse and play an iTunes library. No Linux iTunes client verified. | — | No Linux target |
| J River | Skip, jump, mute, shuffle the remaining queue and adjust volume. | [JRiver Media Center](../remotes/jriver.toml) | Remote |
| Keyboard | Types text with the keyboard of the phone, any character that a layout of the computer has. | Phone client | Built in |
| Keyboard (Arabic) | The keyboard of the phone, with an Arabic layout enabled on the computer. | Phone client | Built in |
| Keyboard (Dvorak) | The keyboard of the phone. Named physical keys remain separate. | Phone client | Built in |
| Keyboard (Function) | Send F1 through F12 | [Function keys](../remotes/function-keys.toml) | Remote |
| Keyboard (German) | The keyboard of the phone, with a German layout enabled on the computer. | Phone client | Built in |
| Keyboard (Russian) | The keyboard of the phone, with a Russian layout enabled on the computer. | Phone client | Built in |
| Keyboard (Swedish) | The keyboard of the phone, with a Swedish layout enabled on the computer. | Phone client | Built in |
| Keynote | Control the web presentation with the pointer and keyboard. No native Keynote presenter interface. | [Touchpad](../remotes/touchpad.toml) | Covered by |
| KMPlayer | Watch in KMPlayer. No native Linux controls verified. | — | No Linux target |
| KMPlayer X64 | Control the 64-bit KMPlayer variant. No Linux bindings verified. | — | No Linux target |
| Kodi (Keyboard) | Navigate menus, queue items and control playback. | [Kodi](../remotes/kodi.toml), [Navigation](../remotes/navigation.toml) | Remote |
| Kodi (Keyboard) Dpad | Move and select in Kodi menus | [Kodi](../remotes/kodi.toml), [Navigation](../remotes/navigation.toml) | Remote |
| Kodi Advanced | On-screen playlists and playback. No remote Kodi library API. | [Kodi](../remotes/kodi.toml), [Navigation](../remotes/navigation.toml) | Covered by |
| Kodi for video | Seek, control volume, adjust audio delay and change subtitles. | [Kodi](../remotes/kodi.toml) | Remote |
| Launcher | Launch a fixed pair of apps. The phone also lists all installed applications. | [KDE launcher](../remotes/kde-launcher.toml) | Covered by |
| Mac OS X | Control the macOS desktop. This agent targets Linux. | — | No Linux target |
| Magnifier | GNOME magnification and zoom on the Linux desktop. | [GNOME magnifier](../remotes/magnifier.toml) | Remote |
| Media | Transport, seek, track information and system volume through the active MPRIS session. | [Music](../remotes/music.toml) | Remote |
| Media Monkey | Play a MediaMonkey library. No native Linux control path verified. | — | No Linux target |
| Media Portal | Operate MediaPortal. No verified Linux frontend. | — | No Linux target |
| Minecraft | Movement, inventory and held keys in Minecraft. No automation macros. | [Minecraft movement](../remotes/minecraft.toml) | Remote |
| Monitor | X11 display power and laptop backlight. The phone can also set the brightness and turn the screen off under Power. | [X11 display](../remotes/monitor.toml), [Backlight](../remotes/brightness.toml) | Remote |
| Movies & TV | Watch in the Windows Movies & TV app. No Linux target. | — | No Linux target |
| MPC-BE | Control Media Player Classic Black Edition. No native Linux target verified. | — | No Linux target |
| MPC-HC | Control Media Player Classic Home Cinema. No native Linux target verified. | — | No Linux target |
| MPlayerX | Play video in MPlayerX. This entry targets the Mac app. | — | No Linux target |
| Music | Apple Music in a browser via the active MPRIS session, without native library browsing. | [Music](../remotes/music.toml) | Covered by |
| MusicBee | Play a MusicBee library. No native Linux control path verified. | — | No Linux target |
| Napster | Browser MPRIS if a Napster player advertises a session. | [Music](../remotes/music.toml) | Covered by |
| Navigation | Direction keys, back and select. More includes Kodi-specific keys. | [Navigation](../remotes/navigation.toml) | Remote |
| Netflix (App W10) | Netflix Windows 10 client. Web playback has a separate entry. | — | No Linux target |
| Netflix (App) | Netflix Windows 8 client. Web playback has a separate entry. | — | No Linux target |
| Netflix (Web) | Seek, skip intros, adjust volume and enter or exit full screen. | [Netflix and Disney+](../remotes/netflix-disney.toml) | Remote |
| Numpad | Enter digits on an unshifted number row. No separate keypad events. | [Digits](../remotes/digits.toml) | Covered by |
| Opera | Opera history, search, address bar and tabs. | [Browser](../remotes/browser.toml) | Remote |
| Pandora | Browser MPRIS where Pandora and the browser permit transport. | [Music](../remotes/music.toml) | Covered by |
| Performance | Read memory usage and average load on demand. No continuous chart. | [System load](../remotes/performance.toml) | Remote |
| Photos | Browse Apple Photos. No matching Linux library interface. | — | No Linux target |
| Picasa (Legacy) | View pictures in legacy Picasa. No current official controls verified. | — | No Linux target |
| Pixel Color | Planned. Screen delivery is tracked in #3 and a colour picker is still needed. | [Screen · #3](https://github.com/jusbenny0/remoteanything/issues/3) | Planned |
| Plex (Home Theater) (Legacy) | Use Plex Desktop or classic Plex Media Player as a replacement. No compatibility claim for old Home Theater. | [Plex Desktop](../remotes/plex-desktop.toml), [Plex Media Player](../remotes/plex.toml) | Covered by |
| Plex (Win 10) | Play, seek and change items in Plex Desktop for Linux. | [Plex Desktop](../remotes/plex-desktop.toml) | Remote |
| Plex Media Player | Video playback, tracks, delays and picture controls in classic Plex Media Player. | [Plex Media Player](../remotes/plex.toml) | Remote |
| Popcorn Time | Generic transport only if a running player exposes MPRIS. No fork-specific keys. | [Video](../remotes/video.toml) | Covered by |
| Porthole | Route Mac audio to AirPlay speakers. No Porthole Linux target. | — | No Linux target |
| PotPlayer | Control PotPlayer. No native Linux keymap verified. | — | No Linux target |
| Powder Player | Generic transport if Powder Player exports MPRIS. Client integration unverified. | [Video](../remotes/video.toml) | Covered by |
| Power | Lock, suspend or hibernate. The phone also has restart, shutdown, a timer and Wake on LAN. | [Lock and sleep](../remotes/power.toml) | Remote |
| PowerPoint Advanced | PowerPoint web navigation or present an imported deck in Impress. No presenter preview. | [Slide clicker](../remotes/slides.toml), [LibreOffice Impress](../remotes/impress.toml) | Covered by |
| PowerPoint Basic | Previous and next in a running PowerPoint web show. | [Slide clicker](../remotes/slides.toml) | Remote |
| Pyxel Edit-H | Use pointer and keyboard for the horizontal Pyxel Edit workspace. No verified tool palette. | [Touchpad](../remotes/touchpad.toml) | Covered by |
| Pyxel Edit-V | Use pointer and keyboard for the vertical Pyxel Edit workspace. No verified tool palette. | [Touchpad](../remotes/touchpad.toml) | Covered by |
| QuickTime Player | Control QuickTime Player. No Linux QuickTime client verified. | — | No Linux target |
| Safari | Browse Safari. No current native Linux target. | — | No Linux target |
| Screen | Shows a chosen monitor and moves the pointer in it. | Phone client | Built in |
| Scroll Wheel | Two fingers on the touchpad scroll in both directions. | Phone client | Built in |
| Send Text | Writes a text on the phone and sends it to the focused window. | Phone client | Built in |
| Server Manager | Manage the agent locally with ractl. No control of a Unified Remote server. | [Local CLI](SETUP.md) | Covered by |
| Skype (Legacy) | Use Teams web meeting controls for a current calling workflow. The Skype integration is retired. | [Teams web](../remotes/teams.toml) | Covered by |
| Slide Show | Advance an already running slide show. | [Slide clicker](../remotes/slides.toml) | Remote |
| SoundCloud | SoundCloud playback through browser MPRIS. Queue controls depend on the site. | [Music](../remotes/music.toml) | Covered by |
| Spotify | MPRIS transport and system volume. More opens library and queue views in the focused app. | [Spotify](../remotes/spotify.toml) | Remote |
| Spotify Advanced (Legacy) | Open playlists, filter and browse the queue on the computer. No phone-side library. | [Spotify](../remotes/spotify.toml) | Covered by |
| Spy Mouse | Planned. Pointer location needs a visible cursor in screen frames, tracked in #3. | [Screen · #3](https://github.com/jusbenny0/remoteanything/issues/3) | Planned |
| Start | Start a fixed app or open GNOME’s application overview. | [KDE launcher](../remotes/kde-launcher.toml), [GNOME windows](../remotes/windows.toml) | Covered by |
| Stremio | Playback, audio and subtitle menus, speed and volume. | [Stremio Web](../remotes/stremio.toml) | Remote |
| Task Manager | Lists processes and ends them, with the permission for it. | Phone client | Built in |
| TellStick | Control a TellStick switch exposed in Home Assistant through a relay. | [Home Assistant switch](../remotes/home-switch.toml) | Covered by |
| TellStick Live | Use a compatible Telldus Live switch entity in Home Assistant. Requires separate setup. | [Home Assistant switch](../remotes/home-switch.toml) | Covered by |
| Twitch (Web) | Twitch via browser MPRIS. Live broadcasts may reject seeking. | [Video](../remotes/video.toml) | Covered by |
| USB-UIRT | Requires a transmitter and a working LIRC send configuration. USB-UIRT support depends on the driver. | [Infrared volume](../remotes/ir-volume.toml) | Covered by |
| VLC | MPRIS transport plus VLC volume, subtitles, full screen, audio tracks and speed. | [VLC](../remotes/vlc.toml) | Remote |
| VLC Advanced | Track selection, timing and playback controls in More. No VLC web library. | [VLC](../remotes/vlc.toml) | Covered by |
| Volume | Set system volume and mute | [Volume](../remotes/volume.toml) | Remote |
| Winamp | Control Winamp. No verified native Linux interface for this client. | — | No Linux target |
| Windows | Switch, arrange or close windows with Linux desktop equivalents. | [Plasma windows](../remotes/plasma-windows.toml), [GNOME windows](../remotes/windows.toml) | Covered by |
| Windows 8 | Navigate Windows 8. Its shell is specific to Windows. | — | No Linux target |
| Windows Media Center | Control Windows Media Center. No Linux target. | — | No Linux target |
| Windows Media Player | Control Windows Media Player. No Linux target. | — | No Linux target |
| Windows Photo Viewer | Browse photos in Windows Photo Viewer. No Linux target. | — | No Linux target |
| Windows Photos | Browse images in Windows Photos. No Linux target. | — | No Linux target |
| XBMC (Keyboard) (Legacy) | Use current Kodi controls. Legacy XBMC keys unverified. | [Kodi](../remotes/kodi.toml), [Navigation](../remotes/navigation.toml) | Covered by |
| XBMC Advanced (Legacy) | Use Kodi playback and menus. No legacy XBMC network interface. | [Kodi](../remotes/kodi.toml), [Navigation](../remotes/navigation.toml) | Covered by |
| YouTube (Web) | Seek, captions, speed, frames, playlist controls and system volume. | [YouTube](../remotes/youtube.toml) | Remote |
| Zoom | Meeting audio, camera, hand, participants and screen sharing. | [Zoom meeting](../remotes/zoom.toml) | Remote |
