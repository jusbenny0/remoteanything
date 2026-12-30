import type { IconName } from "../ui/icon.tsx";
import { icons } from "../ui/icon.tsx";

/** Names that remotes may use, as in `docs/REMOTES.md`. */
const NAMES: Record<string, IconName> = {
  back: "back",
  backspace: "backspace",
  close: "close",
  down: "down",
  edit: "edit",
  enter: "enter",
  folder: "folder",
  forward: "forward",
  fullscreen: "fullscreen",
  home: "home",
  keyboard: "keyboard",
  left: "left",
  light: "light",
  lock: "lock",
  menu: "list",
  mouse: "mouse",
  mute: "muted",
  next: "next",
  pause: "pause",
  play: "play",
  "play-pause": "playPause",
  power: "power",
  previous: "previous",
  record: "record",
  reload: "reload",
  repeat: "repeat",
  rewind: "rewind",
  right: "right",
  search: "search",
  shuffle: "shuffle",
  stop: "stop",
  subtitles: "subtitles",
  up: "up",
  "volume-down": "volumeLow",
  "volume-up": "volumeHigh",
  "zoom-in": "zoomIn",
  "zoom-out": "zoomOut",
};

export const iconNames = Object.keys(NAMES);

export const iconFor = (name: string | null | undefined): IconName | null =>
  name && Object.hasOwn(NAMES, name) && NAMES[name]! in icons ? NAMES[name]! : null;
