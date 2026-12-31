import type { Colour } from "../state/colours.ts";
import { COLOURS } from "../state/colours.ts";
import type { Place } from "../state/route.ts";
import type { IconName } from "../ui/icon.tsx";

/** Signs and colours of remotes that are known. */
const LOOKS: [IconName, Colour, string][] = [
  ["pointer", "blue", "own:mouse touchpad"],
  ["keyboard", "green", "own:keyboard function-keys"],
  ["media", "pink", "own:media music audacious cmus mpd rhythmbox"],
  ["app", "violet", "own:apps kde-launcher"],
  ["browsers", "teal", "own:windows windows plasma-windows"],
  ["computer", "blue", "own:screen monitor"],
  ["tasks", "graphite", "own:tasks"],
  ["folder", "amber", "own:files files"],
  ["clipboard", "olive", "own:clipboard"],
  ["sound", "orange", "own:sound volume ir-volume"],
  ["light", "amber", "own:lights"],
  ["power", "red", "own:power power"],
  ["power", "green", "home-switch"],
  ["media", "green", "spotify"],
  ["film", "violet", "video mpv jellyfin stremio kodi jriver plex plex-desktop prime-video vimeo kdenlive"],
  ["film", "orange", "vlc"],
  ["film", "red", "youtube netflix-disney"],
  ["slides", "orange", "slides impress google-slides okular projector"],
  ["book", "teal", "anki calibre evince okular-read zathura reading writer"],
  ["globe", "violet", "browser tabs"],
  ["image", "pink", "gimp krita gwenview feh blender blender-views"],
  ["terminal", "graphite", "konsole terminal"],
  ["code", "blue", "vscode"],
  ["chat", "violet", "telegram discord teams zoom"],
  ["light", "amber", "home-assistant hue brightness lamp"],
  ["game", "green", "minecraft steam game"],
  ["disc", "graphite", "disc"],
  ["numbers", "olive", "digits"],
  ["remotes", "teal", "sway workspaces plasma-desktops"],
  ["search", "olive", "magnifier"],
  ["pulse", "green", "performance"],
  ["record", "red", "obs"],
];

export const known = new Map(LOOKS.flatMap(([icon, colour, ids]) => ids.split(" ").map((id) => [id, { icon, colour }] as const)));

/** It stays the same everywhere, also for a remote that somebody wrote. */
export function colourFor(id: string): Colour {
  const look = known.get(id);
  if (look) return look.colour;
  const colours = Object.keys(COLOURS) as Colour[];
  let sum = 0;
  for (const letter of id) sum = (sum * 31 + letter.charCodeAt(0)) % 9973;
  return colours[sum % colours.length]!;
}

/** What a place is painted with, if it is a remote. */
export function colourOf(place: Place): Colour | null {
  if (place === "mouse" || place === "keyboard" || place === "media") return colourFor(`own:${place}`);
  const [, kind, id] = /^(remote|own)\/([a-z0-9-]+)/.exec(place) ?? [];
  if (!id) return null;
  return colourFor(kind === "own" ? `own:${id}` : id);
}
