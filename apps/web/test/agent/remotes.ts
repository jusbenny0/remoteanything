import type { Control, Remote } from "../../src/protocol/messages.ts";

const press = (id: string, label: string, more: Partial<Extract<Control, { type: "button" }>> = {}): Control => ({
  type: "button",
  id,
  label,
  actions: [{ do: "keys", keys: "a" }],
  ...more,
});
const remote = (id: string, name: string, ...rows: Control[][]): Remote => ({
  format: 1,
  id,
  name,
  permissions: ["input"],
  rows: rows.map((controls) => ({ controls })),
});

/** Adds a row at the top that is shown only when it is asked for. */
const withExtra = (to: Remote, controls: Control[]): Remote => ({
  ...to,
  rows: [Object.assign({ controls }, { more: true }), ...to.rows],
});

/** Remotes with every kind of control, and enough of them for a search. */
export const REMOTES: Remote[] = [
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
    [{ type: "value", id: "warmth", label: "Room", state: { from: "command", argv: ["x"] } }],
    [{ type: "slider", id: "level", label: "Brightness", min: 0, max: 100, actions: [] }],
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
        actions: [],
      },
    ],
    [{ type: "toggle", id: "power", label: "Lamp", on: [], off: [] }],
  ),
  remote(
    "browser",
    "Browser",
    [{ type: "touchpad" }],
    [press("back", "Back"), press("reload", "Reload"), press("forward", "Forward")],
    [{ type: "field", id: "search", label: "Search the web", actions: [] }],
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
