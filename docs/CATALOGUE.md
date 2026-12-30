# Remote catalogue

Choose one task. The installer copies 72 optional TOML files into
`share/remoteanything/catalogue` under the installation prefix. Nothing is
approved automatically. For a running slide show, for example, use

```sh
ractl remotes
ractl import "$HOME/.local/share/remoteanything/catalogue/slides.toml"
```

From a checkout, use `ractl import remotes/slides.toml`. Check for an existing
ID first. Import replaces its definition before asking for approval. Review
every row, including **More**. The phone needs all the permissions of the
remote. See [approval](REMOTES.md#approval).

## Choose a remote

| Task | Files |
| --- | --- |
| Pointer and keys | [Touchpad](../remotes/touchpad.toml), [Navigation](../remotes/navigation.toml), [Digits](../remotes/digits.toml), [Function keys](../remotes/function-keys.toml) |
| Desktop and displays | [Plasma windows](../remotes/plasma-windows.toml), [Plasma desktops](../remotes/plasma-desktops.toml), [GNOME windows](../remotes/windows.toml), [GNOME workspaces](../remotes/workspaces.toml), [Sway workspaces](../remotes/sway.toml), [Projector](../remotes/projector.toml), [GNOME magnifier](../remotes/magnifier.toml), [X11 display](../remotes/monitor.toml), [Backlight](../remotes/brightness.toml) |
| Computer | [Power](../remotes/power.toml), [System load](../remotes/performance.toml), [Disc tray](../remotes/disc.toml), [KDE launcher](../remotes/kde-launcher.toml), [Files](../remotes/files.toml), [GNOME Terminal](../remotes/terminal.toml), [Konsole](../remotes/konsole.toml), [Steam](../remotes/steam.toml), [Minecraft movement](../remotes/minecraft.toml) |
| Presentations | [Slide clicker](../remotes/slides.toml), [LibreOffice Impress](../remotes/impress.toml), [Google Slides](../remotes/google-slides.toml), [Okular presentation](../remotes/okular.toml) |
| Browser | [Browser](../remotes/browser.toml), [Browser tabs](../remotes/tabs.toml), [Web reading](../remotes/reading.toml) |
| Reading and study | [Okular reading](../remotes/okular-read.toml), [Evince](../remotes/evince.toml), [Calibre reader](../remotes/calibre.toml), [Zathura](../remotes/zathura.toml), [LibreOffice Writer](../remotes/writer.toml), [Anki review](../remotes/anki.toml) |
| Photos and artwork | [Gwenview](../remotes/gwenview.toml), [feh slideshow](../remotes/feh.toml), [GIMP](../remotes/gimp.toml), [Krita](../remotes/krita.toml) |
| Production and code | [Blender timeline](../remotes/blender.toml), [Kdenlive](../remotes/kdenlive.toml), [OBS recording](../remotes/obs.toml), [VS Code](../remotes/vscode.toml), [Blender views](../remotes/blender-views.toml) |
| Meetings and chat | [Zoom meeting](../remotes/zoom.toml), [Teams web](../remotes/teams.toml), [Discord voice](../remotes/discord.toml), [Telegram Desktop](../remotes/telegram.toml) |
| Sound and music | [Volume](../remotes/volume.toml), [Music](../remotes/music.toml), [Spotify](../remotes/spotify.toml), [MPD](../remotes/mpd.toml), [cmus](../remotes/cmus.toml), [Rhythmbox](../remotes/rhythmbox.toml), [Audacious](../remotes/audacious.toml), [JRiver Media Center](../remotes/jriver.toml) |
| Video | [Video](../remotes/video.toml), [VLC](../remotes/vlc.toml), [mpv](../remotes/mpv.toml), [Navigation](../remotes/navigation.toml), [Kodi](../remotes/kodi.toml), [Plex Desktop](../remotes/plex-desktop.toml), [Plex Media Player](../remotes/plex.toml), [Jellyfin](../remotes/jellyfin.toml), [Stremio Web](../remotes/stremio.toml) |
| Streaming | [YouTube](../remotes/youtube.toml), [Netflix and Disney+](../remotes/netflix-disney.toml), [Prime Video](../remotes/prime-video.toml), [Vimeo review](../remotes/vimeo.toml) |
| Home (templates) | [Home Assistant light](../remotes/home-assistant.toml), [Hue scenes](../remotes/hue.toml), [Home Assistant switch](../remotes/home-switch.toml), [Infrared volume](../remotes/ir-volume.toml) |

## How the controls work

Use an agent with the [control definitions in #8](https://github.com/jusbenny0/remoteanything/pull/8)
and [media actions and extra rows in #14](https://github.com/jusbenny0/remoteanything/pull/14).
Older agents reject unknown fields. This repository has no phone client
yet. Clients will choose how to reveal **More**, render track information,
open a keyboard, repeat a key and release held keys. A numeric keypad keeps
its whole grid together, and Kodi shows its direction pad with volume and
play/pause. Other remotes have at most six primary controls. For example,
VLC starts with volume, full screen, play/pause and two ten-second jumps.
Expand it for playlist, subtitles, audio tracks, playback speed, sync and
frame controls.

**Focused apps.** Keys always go to the focused window. Application IDs are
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
[mpd-mpris bridge](https://github.com/natsukagami/mpd-mpris). A volume slider
always adjusts system output. Key-based volume controls affect the focused
app. Seeking, stop and track navigation depend on the stream.

**Browser sessions.** Both [Firefox on Linux](https://support.mozilla.org/en-US/kb/control-audio-or-video-playback-your-keyboard)
and [Chromium with D-Bus](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/components/system_media_controls/linux/README.md)
publish MPRIS controls. Start playback first. The browser and the site's
[Media Session handlers](https://developer.mozilla.org/en-US/docs/Web/API/Media_Session_API)
determine which actions work. Try Music for SoundCloud, Pandora, Apple
Music and YouTube Music, or Video for Twitch, Crunchyroll and Hulu. These
are conditional browser mappings. No individual service, subscription or
live stream was tested. Microsoft documents [Edge for Linux](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems)
and its [browser commands](https://learn.microsoft.com/en-us/deployedge/edge-learnmore-configurable-edge-commands).

**Local tools.** For approved command remotes, `ractl remotes` and
`remotes.list` report missing executable names. A present tool may still
need hardware, a running service or a supported session. Start Steam first.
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
the example light, switch and imported Hue scene IDs before import. Keep
credentials and webhook secrets out of TOML: it is a plain file that people
share. Clients never get the actions. Without the appropriate relay, leave these files
unimported. See the [REST API](https://developers.home-assistant.io/docs/api/rest/),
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
- **Planned** (12) needs a feature that is not finished, either a phone
  client or [work tracked in #3](https://github.com/jusbenny0/remoteanything/issues/3).
  Protocol definitions alone do not provide it. Check `auth.ok.features`.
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
| Custom IR (Offline) | IR sent by the phone itself, without a computer. This needs a phone client and hardware, not a Linux target. | — | Phone only |
| Custom Keys | Two-key example showing how to send a shortcut. | [Slide clicker](../remotes/slides.toml) | Covered by |
| Custom Run | Example starting desktop applications by ID. | [KDE launcher](../remotes/kde-launcher.toml) | Covered by |
| Custom Scripts | The Desk example demonstrates scripts outside the catalogue. | [Desk](../examples/remotes/desk.toml) | Covered by |
| Custom USB-UIRT | Adapt the LIRC template if lircd can send through your USB-UIRT model. Hardware untested. | [Infrared volume](../remotes/ir-volume.toml) | Covered by |
| Disney+ | Web video including intro skip | [Netflix and Disney+](../remotes/netflix-disney.toml) | Remote |
| DVBViewer EN | Navigate live TV. No native Linux DVBViewer controls verified. | — | No Linux target |
| Edge | Edge for Linux. Shared history, search, address and tab actions. | [Browser](../remotes/browser.toml) | Remote |
| EyeTV | Watch TV in the Mac client. No Linux EyeTV target verified. | — | No Linux target |
| File Manager | Focused file manager today. Phone-side browsing and transfers are planned under #3. | [Files](../remotes/files.toml) | Covered by |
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
| Keyboard | Planned with the phone client. It will use text.type for characters supported by the host layout. | [Client keyboard](PROTOCOL.md#requests) | Planned |
| Keyboard (Arabic) | Planned phone keyboard for a matching enabled host layout. | [Client keyboard](PROTOCOL.md#requests) | Planned |
| Keyboard (Dvorak) | Planned text entry through the client. Named physical keys remain separate. | [Client keyboard](PROTOCOL.md#requests) | Planned |
| Keyboard (Function) | Send F1 through F12 | [Function keys](../remotes/function-keys.toml) | Remote |
| Keyboard (German) | Planned German phone keyboard for a matching host layout. | [Client keyboard](PROTOCOL.md#requests) | Planned |
| Keyboard (Russian) | Planned Russian phone keyboard for a matching host layout. | [Client keyboard](PROTOCOL.md#requests) | Planned |
| Keyboard (Swedish) | Planned Swedish phone keyboard for a matching host layout. | [Client keyboard](PROTOCOL.md#requests) | Planned |
| Keynote | Control the web presentation with the pointer and keyboard. No native Keynote presenter interface. | [Touchpad](../remotes/touchpad.toml) | Covered by |
| KMPlayer | Watch in KMPlayer. No native Linux controls verified. | — | No Linux target |
| KMPlayer X64 | Control the 64-bit KMPlayer variant. No Linux bindings verified. | — | No Linux target |
| Kodi (Keyboard) | Navigate menus, queue items and control playback. | [Kodi](../remotes/kodi.toml), [Navigation](../remotes/navigation.toml) | Remote |
| Kodi (Keyboard) Dpad | Move and select in Kodi menus | [Kodi](../remotes/kodi.toml), [Navigation](../remotes/navigation.toml) | Remote |
| Kodi Advanced | On-screen playlists and playback. No remote Kodi library API. | [Kodi](../remotes/kodi.toml), [Navigation](../remotes/navigation.toml) | Covered by |
| Kodi for video | Seek, control volume, adjust audio delay and change subtitles. | [Kodi](../remotes/kodi.toml) | Remote |
| Launcher | Launch a fixed pair of apps. Discovery and icons need #3. | [KDE launcher](../remotes/kde-launcher.toml) | Covered by |
| Mac OS X | Control the macOS desktop. This agent targets Linux. | — | No Linux target |
| Magnifier | GNOME magnification and zoom on the Linux desktop. | [GNOME magnifier](../remotes/magnifier.toml) | Remote |
| Media | Transport, seek, track information and system volume through the active MPRIS session. | [Music](../remotes/music.toml) | Remote |
| Media Monkey | Play a MediaMonkey library. No native Linux control path verified. | — | No Linux target |
| Media Portal | Operate MediaPortal. No verified Linux frontend. | — | No Linux target |
| Minecraft | Movement, inventory and held keys in Minecraft. No automation macros. | [Minecraft movement](../remotes/minecraft.toml) | Remote |
| Monitor | X11 display power and laptop backlight. Session-independent screen power needs #3. | [X11 display](../remotes/monitor.toml), [Backlight](../remotes/brightness.toml) | Remote |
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
| Power | Lock, suspend or hibernate. Direct power requests also support reboot and shutdown. Wake and scheduling need #3. | [Power](../remotes/power.toml) | Remote |
| PowerPoint Advanced | PowerPoint web navigation or present an imported deck in Impress. No presenter preview. | [Slide clicker](../remotes/slides.toml), [LibreOffice Impress](../remotes/impress.toml) | Covered by |
| PowerPoint Basic | Previous and next in a running PowerPoint web show. | [Slide clicker](../remotes/slides.toml) | Remote |
| Pyxel Edit-H | Use pointer and keyboard for the horizontal Pyxel Edit workspace. No verified tool palette. | [Touchpad](../remotes/touchpad.toml) | Covered by |
| Pyxel Edit-V | Use pointer and keyboard for the vertical Pyxel Edit workspace. No verified tool palette. | [Touchpad](../remotes/touchpad.toml) | Covered by |
| QuickTime Player | Control QuickTime Player. No Linux QuickTime client verified. | — | No Linux target |
| Safari | Browse Safari. No current native Linux target. | — | No Linux target |
| Screen | Planned in #3. Monitor selection, streaming and absolute input require client support. | [Screen · #3](https://github.com/jusbenny0/remoteanything/issues/3) | Planned |
| Scroll Wheel | Planned client wheel gestures using pointer.scroll for both axes. | [Client scroll](PROTOCOL.md#requests) | Planned |
| Send Text | Planned client text entry using text.type with the active host layout. | [Client text input](PROTOCOL.md#requests) | Planned |
| Server Manager | Manage the agent locally with ractl. No control of a Unified Remote server. | [Local CLI](SETUP.md) | Covered by |
| Skype (Legacy) | Use Teams web meeting controls for a current calling workflow. The Skype integration is retired. | [Teams web](../remotes/teams.toml) | Covered by |
| Slide Show | Advance an already running slide show. | [Slide clicker](../remotes/slides.toml) | Remote |
| SoundCloud | SoundCloud playback through browser MPRIS. Queue controls depend on the site. | [Music](../remotes/music.toml) | Covered by |
| Spotify | MPRIS transport and system volume. More opens library and queue views in the focused app. | [Spotify](../remotes/spotify.toml) | Remote |
| Spotify Advanced (Legacy) | Open playlists, filter and browse the queue on the computer. No phone-side library. | [Spotify](../remotes/spotify.toml) | Covered by |
| Spy Mouse | Planned. Pointer location needs a visible cursor in screen frames, tracked in #3. | [Screen · #3](https://github.com/jusbenny0/remoteanything/issues/3) | Planned |
| Start | Start a fixed app or open GNOME’s application overview. | [KDE launcher](../remotes/kde-launcher.toml), [GNOME windows](../remotes/windows.toml) | Covered by |
| Stremio | Playback, audio and subtitle menus, speed and volume. | [Stremio Web](../remotes/stremio.toml) | Remote |
| Task Manager | Planned in #3. Listing and ending processes require explicit permission. | [Processes · #3](https://github.com/jusbenny0/remoteanything/issues/3) | Planned |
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
