# Remote catalogue

Pick the task you want on your phone. The installer copies 67 files to
`share/remoteanything/catalogue` under the installation prefix. Each remote
stays out of the phone's list until you import it. For example, to control
slides from a default installation, run

```sh
ractl import "$HOME/.local/share/remoteanything/catalogue/slides.toml"
```

From a checkout, use `ractl import remotes/slides.toml`. Check
`ractl remotes` first. Importing replaces any file with the same ID, even
before approval. Read the actions before approving. The phone needs the same permissions. See
[how approval works](REMOTES.md#approval). The separate
[examples](../examples/remotes) demonstrate the file format.

## Choose a remote

| Task | Files |
| --- | --- |
| Pointer and keys | [Touchpad](../remotes/touchpad.toml), [Navigation](../remotes/navigation.toml), [Digits](../remotes/digits.toml), [Function keys](../remotes/function-keys.toml) |
| Desktop and displays | [Plasma windows](../remotes/plasma-windows.toml), [Plasma desktops](../remotes/plasma-desktops.toml), [GNOME windows](../remotes/windows.toml), [GNOME workspaces](../remotes/workspaces.toml), [Sway workspaces](../remotes/sway.toml), [Projector](../remotes/projector.toml), [GNOME magnifier](../remotes/magnifier.toml), [X11 display](../remotes/monitor.toml), [Backlight](../remotes/brightness.toml) |
| Computer | [Power](../remotes/power.toml), [System load](../remotes/performance.toml), [Disc tray](../remotes/disc.toml), [KDE launcher](../remotes/kde-launcher.toml), [Files](../remotes/files.toml), [GNOME Terminal](../remotes/terminal.toml), [Konsole](../remotes/konsole.toml), [Steam](../remotes/steam.toml) |
| Presentations | [Slide clicker](../remotes/slides.toml), [LibreOffice Impress](../remotes/impress.toml), [Google Slides](../remotes/google-slides.toml), [Okular presentation](../remotes/okular.toml) |
| Browser | [Browser](../remotes/browser.toml), [Browser tabs](../remotes/tabs.toml), [Web reading](../remotes/reading.toml) |
| Reading and study | [Okular reading](../remotes/okular-read.toml), [Evince](../remotes/evince.toml), [Calibre reader](../remotes/calibre.toml), [Zathura](../remotes/zathura.toml), [LibreOffice Writer](../remotes/writer.toml), [Anki review](../remotes/anki.toml) |
| Photos and artwork | [Gwenview](../remotes/gwenview.toml), [feh slideshow](../remotes/feh.toml), [GIMP](../remotes/gimp.toml), [Krita](../remotes/krita.toml) |
| Production and code | [Blender timeline](../remotes/blender.toml), [Kdenlive](../remotes/kdenlive.toml), [OBS recording](../remotes/obs.toml), [VS Code](../remotes/vscode.toml) |
| Meetings and chat | [Zoom meeting](../remotes/zoom.toml), [Teams web](../remotes/teams.toml), [Discord voice](../remotes/discord.toml), [Telegram Desktop](../remotes/telegram.toml) |
| Sound and music | [Volume](../remotes/volume.toml), [Music](../remotes/music.toml), [Spotify](../remotes/spotify.toml), [MPD](../remotes/mpd.toml), [cmus](../remotes/cmus.toml), [Rhythmbox](../remotes/rhythmbox.toml), [Audacious](../remotes/audacious.toml), [JRiver Media Center](../remotes/jriver.toml) |
| Video | [Video](../remotes/video.toml), [VLC](../remotes/vlc.toml), [mpv](../remotes/mpv.toml), [Navigation](../remotes/navigation.toml), [Kodi video](../remotes/kodi.toml), [Plex Media Player](../remotes/plex.toml), [Jellyfin Web](../remotes/jellyfin.toml), [Stremio Web](../remotes/stremio.toml) |
| Streaming | [YouTube](../remotes/youtube.toml), [Netflix and Disney+](../remotes/netflix-disney.toml), [Prime Video](../remotes/prime-video.toml), [Vimeo review](../remotes/vimeo.toml) |
| Home (templates) | [Home Assistant light](../remotes/home-assistant.toml), [Hue scenes](../remotes/hue.toml) |

### Before pressing a button

- **Keys go to the focused window.** Open the intended app first. For a web
  player, focus the video and leave search or chat fields. Shortcuts assume
  the documented keymap. Number and punctuation keys depend on the layout.
  For Discord, set both keybinds as described in the file before use.
- **Music** uses the agent's media permission. **Video**, **VLC** and
  **Spotify** use `playerctl` via the broader command permission. Video uses
  the first available MPRIS player. VLC and Spotify select their player by
  name. Check availability with `playerctl --list-all`. Seeking requires
  a seekable stream. The other command remotes need their named utilities
  on the agent's PATH. Start the intended player or Steam first.
- **OBS** uses `obs-cmd` with an authenticated OBS WebSocket v5 connection.
  Supply its configuration in the agent environment. **System load** returns
  text in the run result and needs a client that displays command output.
  **Power** can put the computer to sleep and disconnect the phone.
- **Home Assistant and Hue** are two setup templates. The agent returns the
  full remote definition to clients through `remotes.get`. Keep credentials,
  including webhook secrets, out of the file. The examples expect a
  separately configured loopback relay on port 8124 that adds the Home
  Assistant bearer token upstream. Restrict it to POST, the listed service
  paths and specific entity IDs. Only use it where local callers are trusted.
  Replace the example light and imported Hue scene IDs in a personal copy
  before importing. If no such relay is configured, leave both unimported.
  See the [REST API](https://developers.home-assistant.io/docs/api/rest/)
  and [Hue scenes](https://www.home-assistant.io/integrations/hue/#scenes).

### Verification

Checked on 2026-12-30. Each TOML names the documentation or source used and
separately records live checks. Only the two procps-ng commands were run
directly. The app shortcuts, desktop launches, media targets, hardware,
network services and phone-to-agent operation still need live testing.
Run `cargo test --locked -p remoteanything-protocol --test catalogue` to
validate the shipped files without executing any of their actions.

## Unified Remote comparison

The [public catalogue](https://www.unifiedremote.com/remotes) reports 125.
[Browse All](https://www.unifiedremote.com/remotes/all) lists
[Launcher](https://www.unifiedremote.com/remotes/launcher) twice at the same
URL. The table counts it once and covers **124 distinct listings**. We used
the public names and purposes only. Where a detail page was unavailable,
the purpose is limited to what the listing identifies.

- **Task** (28) means we implement the task described here. Individual
  buttons, platforms and advanced features can differ.
- **Partial** (17) identifies a narrower workflow, a template or an example.
- **Omitted** (79) gives the reason for leaving the entry out. A dash in the
  counterpart column means we could not substantiate a usable mapping for that app.
  See [agent capabilities in #3](https://github.com/jusbenny0/remoteanything/issues/3)
  for work that needs more than a static remote.

Several entries share one file. Linux additions such as Kdenlive or Sway
appear in the task index above. The file count and comparison count measure
different things.

| Unified Remote | Task or limitation | Counterpart | Status |
| --- | --- | --- | --- |
| Amazon Prime Video | Web video with captions and seeking | [Prime Video](../remotes/prime-video.toml) | Task |
| Anki | Reveal and grade flashcards | [Anki review](../remotes/anki.toml) | Task |
| Basic Input | Mouse input only. Text entry belongs to the client keyboard. | [Touchpad](../remotes/touchpad.toml) | Partial |
| Beamer | Stream to Apple TV. The reference targets a Mac sender. | — | Omitted |
| Blender Numpad | Blender view shortcuts require distinct keypad events. The timeline remote has another purpose. | — | Omitted |
| Blender Numpad Advanced | Advanced Blender view controls need the same missing keypad codes. | — | Omitted |
| Boxee (Keyboard) (Legacy) | Navigate the legacy Boxee client. No maintained target keymap verified. | — | Omitted |
| Boxee Advanced (Legacy) | Control Boxee over the network. No verified current API. | — | Omitted |
| BSPlayer | Play video and navigate DVDs. No native Linux BSPlayer bindings verified. | — | Omitted |
| CD/DVD Tray | Eject or close the optical tray | [Disc tray](../remotes/disc.toml) | Task |
| Chrome | Browse history and switch Chrome tabs | [Browser](../remotes/browser.toml), [Browser tabs](../remotes/tabs.toml) | Task |
| Command | Fixed diagnostic commands only. No arbitrary shell input. | [System load](../remotes/performance.toml) | Partial |
| Crunchyroll (Web) | Watch anime. No verified complete playback key set for the web player. | — | Omitted |
| Custom HTTP | HTTP examples for lights and scenes require a local relay. | [Home Assistant light](../remotes/home-assistant.toml), [Hue scenes](../remotes/hue.toml) | Partial |
| Custom IR | Teach infrared commands. No infrared action in format 1. | — | Omitted |
| Custom IR (Offline) | Send IR offline. These remotes run through an agent. | — | Omitted |
| Custom Keys | A minimal example using two key actions | [Slide clicker](../remotes/slides.toml) | Task |
| Custom Run | Example starting desktop applications | [KDE launcher](../remotes/kde-launcher.toml) | Task |
| Custom Scripts | Script example in the existing Desk file, outside the catalogue | [Desk](../examples/remotes/desk.toml) | Partial |
| Custom USB-UIRT | Demonstrate USB-UIRT commands. No transceiver integration. | — | Omitted |
| Disney+ | Web video including intro skip | [Netflix and Disney+](../remotes/netflix-disney.toml) | Task |
| DVBViewer EN | Navigate live TV. No native Linux DVBViewer controls verified. | — | Omitted |
| Edge | Browse in Edge. Microsoft’s shortcut table covers Windows and macOS. | — | Omitted |
| EyeTV | Watch TV in the Mac client. No Linux EyeTV target verified. | — | Omitted |
| File Manager | Navigate folders on the computer. Listing and transferring files on the phone requires #3. | [Files](../remotes/files.toml) | Partial |
| Firefox | Browse Firefox history, switch tabs and read long pages | [Browser](../remotes/browser.toml), [Browser tabs](../remotes/tabs.toml), [Web reading](../remotes/reading.toml) | Task |
| foobar2000 | Play music in foobar2000. No native Linux command interface verified. | — | Omitted |
| GOM Player | Watch videos in GOM Player. No native Linux bindings verified. | — | Omitted |
| Google Music | Play Google Music. No current service target verified. | — | Omitted |
| Google Presentation | Present slides and point to content | [Google Slides](../remotes/google-slides.toml) | Task |
| Groove | Play music in the Windows Groove app. No Linux target. | — | Omitted |
| HBO GO | Watch HBO GO. No verified bindings for the named player. | — | Omitted |
| Hulu (Desktop) | Watch in the Hulu desktop client. No Linux client bindings verified. | — | Omitted |
| Hulu (Web) | Watch Hulu online. No authoritative key mapping verified. | — | Omitted |
| Internet Explorer | Browse in Internet Explorer. No Linux target. | — | Omitted |
| iPhoto | Browse an iPhoto library. The reference targets a Mac app. | — | Omitted |
| IrfanView'er | View images in IrfanView. No native Linux keymap verified. | — | Omitted |
| iTunes | Browse and play an iTunes library. No Linux iTunes client verified. | — | Omitted |
| J River | Skip tracks and pause in JRiver Media Center | [JRiver Media Center](../remotes/jriver.toml) | Task |
| Keyboard | Type on an English keyboard. Full keyboard entry is a client feature. | — | Omitted |
| Keyboard (Arabic) | Arabic text input requires a matching layout and client text entry. | — | Omitted |
| Keyboard (Dvorak) | Dvorak text entry needs client layout handling. | — | Omitted |
| Keyboard (Function) | Send F1 through F12 | [Function keys](../remotes/function-keys.toml) | Task |
| Keyboard (German) | German text entry needs client layout handling. | — | Omitted |
| Keyboard (Russian) | Russian text entry needs client layout handling. | — | Omitted |
| Keyboard (Swedish) | Swedish text entry needs client layout handling. | — | Omitted |
| Keynote | Present in Keynote. No verified Linux web slideshow bindings. | — | Omitted |
| KMPlayer | Watch in KMPlayer. No native Linux controls verified. | — | Omitted |
| KMPlayer X64 | Control the 64-bit KMPlayer variant. No Linux bindings verified. | — | Omitted |
| Kodi (Keyboard) | Navigate Kodi and control playback | [Navigation](../remotes/navigation.toml), [Kodi video](../remotes/kodi.toml) | Task |
| Kodi (Keyboard) Dpad | Move and select in Kodi menus | [Navigation](../remotes/navigation.toml) | Task |
| Kodi Advanced | Playback only. No Kodi web library, artwork or status. | [Kodi video](../remotes/kodi.toml) | Partial |
| Kodi for video | Seek, pause and toggle subtitles during a movie | [Kodi video](../remotes/kodi.toml) | Task |
| Launcher | Fixed KDE applications only. Installed-app discovery needs #3. | [KDE launcher](../remotes/kde-launcher.toml) | Partial |
| Mac OS X | Control the macOS desktop. This agent targets Linux. | — | Omitted |
| Magnifier | GNOME zoom in place of Windows Magnifier | [GNOME magnifier](../remotes/magnifier.toml) | Partial |
| Media | Standard transport for the active MPRIS player | [Music](../remotes/music.toml) | Task |
| Media Monkey | Play a MediaMonkey library. No native Linux control path verified. | — | Omitted |
| Media Portal | Operate MediaPortal. No verified Linux frontend. | — | Omitted |
| Minecraft | Automate Minecraft tasks. No verified cross-version actions or hold controls. | — | Omitted |
| Monitor | Turn a DPMS display off and on under X11 | [X11 display](../remotes/monitor.toml) | Task |
| Movies & TV | Watch in the Windows Movies & TV app. No Linux target. | — | Omitted |
| MPC-BE | Control Media Player Classic Black Edition. No native Linux target verified. | — | Omitted |
| MPC-HC | Control Media Player Classic Home Cinema. No native Linux target verified. | — | Omitted |
| MPlayerX | Play video in MPlayerX. This entry targets the Mac app. | — | Omitted |
| Music | Control Apple Music. No Linux web bindings verified. | — | Omitted |
| MusicBee | Play a MusicBee library. No native Linux control path verified. | — | Omitted |
| Napster | Control Napster web playback. No official shortcuts verified. | — | Omitted |
| Navigation | Navigate a menu using directions and confirm | [Navigation](../remotes/navigation.toml) | Task |
| Netflix (App W10) | Netflix Windows 10 client. Web playback has a separate entry. | — | Omitted |
| Netflix (App) | Netflix Windows 8 client. Web playback has a separate entry. | — | Omitted |
| Netflix (Web) | Watch Netflix and skip intros | [Netflix and Disney+](../remotes/netflix-disney.toml) | Task |
| Numpad | Enter numbers on the US number row. No keypad-specific events. | [Digits](../remotes/digits.toml) | Partial |
| Opera | Navigate Opera history and reload | [Browser](../remotes/browser.toml) | Task |
| Pandora | Listen to Pandora. No verified Linux web bindings. | — | Omitted |
| Performance | On-demand memory and load snapshots only. No continuous graphs. | [System load](../remotes/performance.toml) | Partial |
| Photos | Browse Apple Photos. No matching Linux library interface. | — | Omitted |
| Picasa (Legacy) | View pictures in legacy Picasa. No current official controls verified. | — | Omitted |
| Pixel Color | Read the pixel under the pointer. Requires a screen sampling capability. | — | Omitted |
| Plex (Home Theater) (Legacy) | Operate legacy Plex Home Theater. The Media Player map is client-specific. | — | Omitted |
| Plex (Win 10) | Operate Plex for Windows 10. No matching Linux client. | — | Omitted |
| Plex Media Player | Control video in the classic Plex Media Player TV interface | [Plex Media Player](../remotes/plex.toml) | Task |
| Popcorn Time | Control Popcorn Time. No authoritative current client keymap verified. | — | Omitted |
| Porthole | Route Mac audio to AirPlay speakers. No Porthole Linux target. | — | Omitted |
| PotPlayer | Control PotPlayer. No native Linux keymap verified. | — | Omitted |
| Powder Player | Control Powder Player. No verified playback command set. | — | Omitted |
| Power | Lock and suspend only. Wake, login and shutdown scheduling are outside this remote. | [Power](../remotes/power.toml) | Partial |
| PowerPoint Advanced | Advance PowerPoint web slides. No presenter preview or slide list. | [Slide clicker](../remotes/slides.toml) | Partial |
| PowerPoint Basic | Move through a running PowerPoint web show | [Slide clicker](../remotes/slides.toml) | Task |
| Pyxel Edit-H | Horizontal Pyxel Edit tool layout. No authoritative Linux shortcuts verified. | — | Omitted |
| Pyxel Edit-V | Vertical Pyxel Edit tool layout. Same missing shortcut reference. | — | Omitted |
| QuickTime Player | Control QuickTime Player. No Linux QuickTime client verified. | — | Omitted |
| Safari | Browse Safari. No current native Linux target. | — | Omitted |
| Screen | View and tap the desktop. Screen streaming needs #3. | — | Omitted |
| Scroll Wheel | Send scroll-wheel motion. Protocol supports scrolling but format 1 has no wheel control. | — | Omitted |
| Send Text | Send arbitrary text. A text field requires #3. Fixed strings would not do this job. | — | Omitted |
| Server Manager | Administer the Unified Remote server. This project uses its own local CLI. | — | Omitted |
| Skype (Legacy) | Start Skype calls or chat. No maintained Linux target verified. | — | Omitted |
| Slide Show | Advance an already running slide show | [Slide clicker](../remotes/slides.toml) | Task |
| SoundCloud | Play SoundCloud tracks. No authoritative complete web transport bindings verified. | — | Omitted |
| Spotify | Control the Spotify desktop player by name | [Spotify](../remotes/spotify.toml) | Task |
| Spotify Advanced (Legacy) | Transport only. Playlist browsing and search need dynamic data. | [Spotify](../remotes/spotify.toml) | Partial |
| Spy Mouse | Locate the pointer on screen. No coordinate or image feedback. | — | Omitted |
| Start | Start a fixed pair of applications only. | [KDE launcher](../remotes/kde-launcher.toml) | Partial |
| Stremio | Pause, seek and mute in the Stremio web player | [Stremio Web](../remotes/stremio.toml) | Task |
| Task Manager | Inspect and end processes. Requires scoped process access and lists in #3. | — | Omitted |
| TellStick | Switch TellStick devices. No verified local adapter commands. | — | Omitted |
| TellStick Live | Control TellStick Live devices. No supported account or credential handling. | — | Omitted |
| Twitch (Web) | Control a Twitch stream. No authoritative player shortcut set verified. | — | Omitted |
| USB-UIRT | Operate infrared equipment. No USB-UIRT transport. | — | Omitted |
| VLC | Seek and pause in VLC over MPRIS | [VLC](../remotes/vlc.toml) | Task |
| VLC Advanced | Basic playback only. No web interface, library or status. | [VLC](../remotes/vlc.toml) | Partial |
| Volume | Set system volume and mute | [Volume](../remotes/volume.toml) | Task |
| Winamp | Control Winamp. No verified native Linux interface for this client. | — | Omitted |
| Windows | Switch and resize windows on Plasma. Windows shell commands omitted. | [Plasma windows](../remotes/plasma-windows.toml) | Partial |
| Windows 8 | Navigate Windows 8. Its shell is specific to Windows. | — | Omitted |
| Windows Media Center | Control Windows Media Center. No Linux target. | — | Omitted |
| Windows Media Player | Control Windows Media Player. No Linux target. | — | Omitted |
| Windows Photo Viewer | Browse photos in Windows Photo Viewer. No Linux target. | — | Omitted |
| Windows Photos | Browse images in Windows Photos. No Linux target. | — | Omitted |
| XBMC (Keyboard) (Legacy) | Use current Kodi controls. Legacy XBMC keys unverified. | [Navigation](../remotes/navigation.toml), [Kodi video](../remotes/kodi.toml) | Partial |
| XBMC Advanced (Legacy) | Control XBMC through its legacy web API. No compatible endpoint verified. | — | Omitted |
| YouTube (Web) | Seek, toggle captions and pause in YouTube | [YouTube](../remotes/youtube.toml) | Task |
| Zoom | Control meeting microphone, video and raised hand | [Zoom meeting](../remotes/zoom.toml) | Task |
