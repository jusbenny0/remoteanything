import type { Face, View } from "../../src/protocol/messages.ts";

type Loose<T = Face> = T extends Face ? Omit<T, "width"> & { width?: number } : never;

const press = (id: string, label: string, more: Partial<Extract<Face, { type: "button" }>> = {}): Face => ({
  type: "button",
  id,
  label,
  width: 1,
  ...more,
});
const remote = (id: string, name: string, ...rows: Loose[][]): View => ({
  id,
  name,
  permissions: ["input"],
  rows: rows.map((controls) => ({ controls: controls.map((control) => ({ width: 1, ...control }) as Face) })),
});

/** Adds a row at the top that is shown only when it is asked for. */
const withExtra = (to: View, controls: Face[]): View => ({
  ...to,
  rows: [Object.assign({ controls }, { more: true }), ...to.rows],
});

/** Remotes with every kind of control, and enough of them for a search. */
export const REMOTES: View[] = [
  {
    ...remote(
      "slides",
      "Slides",
      [press("start", "Start"), press("black", "Black"), press("end", "End")],
      [press("previous", "Previous"), press("next", "Next", { width: 3 })],
    ),
    apps: ["org.libreoffice.impress"],
  },
  remote(
    "video",
    "Video player",
    [{ type: "now_playing" }],
    [press("subtitles", "Subtitles", { icon: "subtitles" }), press("full", "Full screen", { icon: "fullscreen" })],
    [
      press("rewind", "Back 10 s", { icon: "rewind", repeat: true }),
      press("play", "Play", { icon: "play-pause", width: 2 }),
      press("forward", "Ahead 10 s", { icon: "forward", repeat: true }),
    ],
    [{ type: "volume" }],
  ),
  remote(
    "lamp",
    "Study lamp",
    [{ type: "value", id: "warmth", label: "Room" }],
    [{ type: "slider", id: "level", label: "Brightness", min: 0, max: 100, step: 1 }],
    [
      {
        type: "list",
        id: "scene",
        label: "Scene",
        items: [
          { value: "work", label: "Work" },
          { value: "film", label: "Film" },
          { value: "night", label: "Night" },
        ],
      },
    ],
    [{ type: "toggle", id: "power", label: "Lamp" }],
  ),
  remote(
    "browser",
    "Browser",
    [{ type: "touchpad" }],
    [press("back", "Back"), press("reload", "Reload"), press("forward", "Forward")],
    [{ type: "field", id: "search", label: "Search the web" }],
    [press("close", "Close tab"), press("new", "New tab"), { type: "keyboard" }],
  ),
  remote("game", "Racing game", [press("left", "Left", { hold: "left" }), press("right", "Right", { hold: "right" })]),
  remote("disk", "Free space", [press("show", "Show")]),
  remote("magnifier", "Magnifier", [press("in", "Closer"), press("out", "Farther")]),
  withExtra(remote("reading", "Čtečka", [press("up", "Up"), press("down", "Down")]), [
    press("smaller", "Smaller"),
    press("larger", "Larger"),
  ]),
  remote("later", "Recording", [press("record", "Record")]),
];
