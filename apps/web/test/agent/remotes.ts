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
  rows: [{ controls, more: true }, ...to.rows],
});

/** What the remotes of the catalogue say in Czech. Those that people wrote have nothing like that. */
const CZECH: Record<string, Record<string, string>> = {
  slides: { Slides: "Prezentace", End: "Ukončit", Black: "Černá", Start: "Spustit", Previous: "Předchozí", Next: "Další" },
  video: {
    "Video player": "Přehrávač videa",
    Subtitles: "Titulky",
    "Full screen": "Celá obrazovka",
    "Back 10 s": "Zpět o 10 s",
    Play: "Přehrát",
    "Ahead 10 s": "Vpřed o 10 s",
  },
  browser: {
    Browser: "Prohlížeč",
    Back: "Zpět",
    Reload: "Načíst znovu",
    Forward: "Vpřed",
    "Search the web": "Hledat na webu",
    "Close tab": "Zavřít kartu",
    "New tab": "Nová karta",
  },
  game: { "Racing game": "Závody", Left: "Vlevo", Right: "Vpravo" },
  disk: { "Free space": "Volné místo", Show: "Ukázat" },
  magnifier: { Magnifier: "Lupa", Closer: "Přiblížit", Farther: "Oddálit" },
};

/** Remotes with every kind of control, and enough of them for a search. */
export const REMOTES: View[] = [
  {
    ...remote(
      "slides",
      "Slides",
      [press("end", "End"), press("black", "Black"), press("start", "Start")],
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
    [press("close", "Close tab"), { type: "keyboard" }, press("new", "New tab")],
  ),
  remote("game", "Racing game", [press("left", "Left", { hold: "left" }), press("right", "Right", { hold: "right" })]),
  remote("disk", "Free space", [press("show", "Show")]),
  remote("magnifier", "Magnifier", [press("in", "Closer"), press("out", "Farther")]),
  withExtra(remote("reading", "Čtečka", [press("up", "Up"), press("down", "Down")]), [
    press("smaller", "Smaller"),
    press("larger", "Larger"),
  ]),
  remote("later", "Recording", [press("record", "Record")]),
].map((remote) => (CZECH[remote.id] ? { ...remote, translations: { cs: CZECH[remote.id]! } } : remote));

const ready = (id: string, name: string, czech?: string, ...missing_programs: string[]) => ({
  id,
  name,
  ...(czech && { translations: { cs: { [name]: czech } } }),
  ...(missing_programs.length > 0 && { missing_programs }),
});

/** What comes with the agent. Those that are also above are switched on. */
export const CATALOGUE = [
  ready("anki", "Anki review", "Anki: opakování", "anki"),
  ready("browser", "Browser", "Prohlížeč"),
  ready("tabs", "Browser tabs", "Karty prohlížeče"),
  ready("digits", "Digits", "Číslice"),
  ready("files", "Files", "Správce souborů"),
  ready("function-keys", "Function keys", "Funkční klávesy"),
  ready("gwenview", "Gwenview"),
  ready("kodi", "Kodi", undefined, "kodi"),
  ready("impress", "LibreOffice Impress"),
  ready("magnifier", "Magnifier", "Lupa"),
  ready("minecraft", "Minecraft movement", "Minecraft: pohyb", "minecraft-launcher"),
  ready("music", "Music", "Hudba"),
  ready("obs", "OBS recording", "OBS: nahrávání", "obs-cmd"),
  ready("performance", "System load", "Vytížení počítače"),
  ready("slides", "Slides", "Prezentace"),
  ready("steam", "Steam", undefined, "steam"),
  ready("video", "Video player", "Přehrávač videa"),
  ready("vlc", "VLC"),
  ready("youtube", "YouTube"),
];
