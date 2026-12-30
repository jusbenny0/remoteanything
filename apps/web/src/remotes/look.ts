import type { IconName } from "../ui/icon.tsx";
import { iconFor } from "./icons.ts";

/** The disc in front of a remote. White on each of these can be told apart easily. */
const COLOURS = {
  graphite: "#54585f",
  blue: "#2f6db3",
  teal: "#1b7f86",
  green: "#3b8146",
  olive: "#77771f",
  amber: "#a8690f",
  orange: "#c2561a",
  red: "#bd3f35",
  pink: "#ad4478",
  violet: "#7455a6",
} as const;
type Colour = keyof typeof COLOURS;

const LOOKS: [IconName, Colour, string][] = [
  ["pointer", "graphite", "own:mouse touchpad"],
  ["keyboard", "green", "own:keyboard function-keys"],
  ["media", "blue", "own:media music audacious cmus mpd rhythmbox"],
  ["app", "violet", "own:apps kde-launcher"],
  ["browsers", "teal", "own:windows windows plasma-windows"],
  ["computer", "blue", "own:screen monitor"],
  ["tasks", "graphite", "own:tasks"],
  ["folder", "amber", "own:files files"],
  ["clipboard", "olive", "own:clipboard"],
  ["sound", "pink", "own:sound volume ir-volume"],
  ["light", "amber", "own:lights"],
  ["power", "red", "own:power power home-switch"],
  ["media", "green", "spotify"],
  ["film", "violet", "video mpv jellyfin stremio kodi jriver plex plex-desktop prime-video vimeo kdenlive"],
  ["film", "orange", "vlc"],
  ["film", "red", "youtube netflix-disney"],
  ["slides", "orange", "slides impress google-slides okular projector"],
  ["book", "teal", "anki calibre evince okular-read zathura reading writer"],
  ["globe", "blue", "browser tabs"],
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

const known = new Map(LOOKS.flatMap(([icon, colour, ids]) => ids.split(" ").map((id) => [id, { icon, colour: COLOURS[colour] }] as const)));

/** Its colour stays the same everywhere, also for a remote that somebody wrote. */
export function lookOf(id: string, icon?: string | null): { icon: IconName; colour: string } {
  const look = known.get(id);
  if (look) return { ...look, icon: iconFor(icon) ?? look.icon };
  const colours = Object.values(COLOURS);
  let sum = 0;
  for (const letter of id) sum = (sum * 31 + letter.charCodeAt(0)) % 9973;
  return { icon: iconFor(icon) ?? "remotes", colour: colours[sum % colours.length]! };
}
