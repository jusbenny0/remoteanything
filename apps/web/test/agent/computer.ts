import type { PowerAction, Reply, ReplyOf, Request } from "../../src/protocol/messages.ts";
import { Failure } from "./agent.ts";

type Entry = ReplyOf<"folder">["entries"][number];

const window = (id: string, title: string, app: string, icon: string, more: Partial<ReplyOf<"windows">["windows"][number]> = {}) => ({
  id,
  title,
  app_name: app,
  icon_url: `/t/icon/${icon}`,
  desktops: ["d1"],
  active: false,
  minimized: false,
  maximized: false,
  fullscreen: false,
  ...more,
});
const process = (id: string, name: string, cpu: number, memory: number, can_end = true) => ({
  id,
  pid: Number(id),
  name,
  cpu,
  memory,
  can_end,
});
const day = (d: number) => Date.UTC(2026, 10, d, 12) / 1000;

/** Applications, windows, files and the rest of the pretended computer. */
export class Computer {
  started: string[] = [];
  opened: string[] = [];
  ended: { process: string; force: boolean }[] = [];
  apps: ReplyOf<"apps"> = [
    { id: "org.kde.kate", name: "Kate", description: "Text editor", icon_url: "/t/icon/kate" },
    { id: "firefox", name: "Firefox", description: "Web browser", icon_url: "/t/icon/firefox" },
    { id: "org.kde.dolphin", name: "Dolphin", description: "Files", icon_url: "/t/icon/system-file-manager" },
    { id: "org.kde.kcalc", name: "Kalkulačka" },
  ];
  windows: ReplyOf<"windows"> = {
    windows: [
      window("w1", "Plan for the garden.odt", "Writer", "libreoffice-writer", { active: true }),
      window("w2", "Timetable – Firefox", "Firefox", "firefox"),
      window("w3", "Notes", "Kate", "kate", { minimized: true }),
      window("w4", "Holiday 2026", "Gwenview", "gwenview", { desktops: ["d2"] }),
    ],
    desktops: [
      { id: "d1", name: "Desktop 1", active: true },
      { id: "d2", name: "Desktop 2", active: false },
    ],
  };
  processes: ReplyOf<"processes"> = {
    found: 4,
    cpu: 0.23,
    memory_used: 6.2e9,
    memory_total: 16.4e9,
    processes: [
      process("11", "firefox", 0.12, 1.4e9),
      process("12", "kwin_wayland", 0.04, 3.1e8, false),
      process("13", "kate", 0.01, 1.2e8),
      process("14", "soffice.bin", 0.005, 2.1e9),
    ],
  };
  folders: Record<string, Entry[]> = {
    "": [
      { name: "Documents", kind: "folder", size: 0, modified: day(3) },
      { name: "Downloads", kind: "folder", size: 0, modified: day(9) },
    ],
    Documents: [],
    Downloads: [
      { name: "Trip to the lake", kind: "folder", size: 0, modified: day(1) },
      { name: "timetable.pdf", kind: "file", size: 248_300, modified: day(8) },
      { name: "a recording from the rehearsal, second attempt.flac", kind: "file", size: 48_120_000, modified: day(9) },
    ],
    "Downloads/Trip to the lake": [{ name: "map 1.png", kind: "file", size: 1_830_000, modified: day(1) }],
  };
  contents: Record<string, string> = { "Downloads/timetable.pdf": "%PDF" };
  /** Entries in one answer. */
  page = 500;
  clipboard: ReplyOf<"clipboard"> = { text: "Meet at the station at 8:05" };
  audio: ReplyOf<"audio"> = {
    outputs: [
      { id: "o1", name: "Speakers", level: 0.4, muted: false, active: true },
      { id: "o2", name: "Headphones", level: 0.7, muted: false, active: false },
    ],
    programs: [
      { id: "p1", name: "Firefox", level: 1, muted: false },
      { id: "p2", name: "Calls", level: 0.6, muted: true },
    ],
  };
  power: ReplyOf<"power_state"> = {
    actions: ["lock", "suspend", "hibernate", "reboot", "power_off", "log_out", "screen_off"],
    brightness: 0.7,
  };
  wake: ReplyOf<"wake"> = {
    own: ["02:00:00:00:00:01"],
    machines: [{ id: "w1", name: "Workshop", mac: "02:00:00:00:00:02" }],
  };
  lights: ReplyOf<"lights"> = [
    { id: "l1", name: "Desk lamp", available: true, on: true, level: 0.6, temperature: 0.3, has_level: true, has_temperature: true, has_color: true },
    { id: "l2", name: "Hall", available: true, on: false },
    { id: "l3", name: "Bedroom", available: false, on: false, has_level: true },
  ];
  woken: string[] = [];
  links: ReplyOf<"links"> = [];
  /** Names of the links that were pressed. */
  pressed: string[] = [];
  done: PowerAction[] = [];
  /** The picture that is being sent. */
  screen: { monitor: string; width: number; quality: number; key: string } | null = null;
  frame = 1;
  pointer = { x: 0.5, y: 0.5 };

  /** `undefined` if the request is not about any of this. */
  perform(request: Request): Reply | null | undefined {
    switch (request.type) {
      case "apps.list":
        return { apps: this.apps };
      case "apps.start":
        this.started.push(request.app);
        return null;
      case "windows.list":
        return { windows: this.windows };
      case "windows.control": {
        const { windows } = this.windows;
        const target = windows.find(({ id }) => id === request.window);
        if (!target) throw new Failure("not_found");
        if (request.action === "focus") {
          for (const each of windows) each.active = each === target;
          target.minimized = false;
        }
        if (request.action === "close") windows.splice(windows.indexOf(target), 1);
        if (request.action === "minimize") Object.assign(target, { minimized: true, active: false });
        if (request.action === "maximize") target.maximized = !target.maximized;
        if (request.action === "fullscreen") target.fullscreen = !target.fullscreen;
        return null;
      }
      case "desktops.switch":
        for (const desktop of this.windows.desktops) desktop.active = desktop.id === request.desktop;
        return null;
      case "processes.list":
        return {
          processes: {
            ...this.processes,
            processes: this.processes.processes.filter(({ name }) => name.includes(request.search ?? "")),
          },
        };
      case "processes.end":
        this.ended.push({ process: request.process, force: request.force ?? false });
        this.processes.processes = this.processes.processes.filter(({ id }) => id !== request.process);
        return null;
      case "files.list": {
        const path = request.path ?? "";
        const entries = this.folders[path];
        if (!entries) throw new Failure("not_found");
        const secret: Entry[] = request.hidden ? [{ name: ".hidden", kind: "file", size: 1, modified: day(1) }] : [];
        const all = [...entries, ...secret];
        const from = request.after ? all.findIndex(({ name }) => name === request.after) + 1 : 0;
        const page = all.slice(from, from + this.page);
        return { folder: { path, entries: page, next: from + this.page < all.length ? page.at(-1)!.name : undefined } };
      }
      case "files.open":
        this.opened.push(request.path);
        return null;
      case "files.download": {
        const name = request.path.split("/").at(-1)!;
        return { transfer: { url: `/t/down/${encodeURIComponent(request.path)}`, name, size: 4 } };
      }
      case "files.upload": {
        const path = `${request.folder}/${request.name}`;
        if (this.contents[path] !== undefined) throw new Failure("failed", "It exists already.");
        return { transfer: { url: `/t/up/${encodeURIComponent(path)}`, name: request.name, size: request.size } };
      }
      case "clipboard.get":
        return { clipboard: this.clipboard };
      case "clipboard.set":
        this.clipboard = { text: request.text };
        return null;
      case "audio.list":
        return { audio: this.audio };
      case "audio.set": {
        const sound = [...this.audio.outputs, ...this.audio.programs].find(({ id }) => id === request.sound);
        if (!sound) throw new Failure("not_found");
        if (request.level != null) sound.level = request.level;
        if (request.mute) sound.muted = request.mute === "toggle" ? !sound.muted : request.mute === "on";
        return { audio: this.audio };
      }
      case "audio.output":
        for (const output of this.audio.outputs) output.active = output.id === request.sound;
        return { audio: this.audio };
      case "power.get":
        return { power_state: this.power };
      case "power":
        this.done.push(request.action);
        return { power: { action: request.action, allowed: "yes", performed: true } };
      case "power.schedule":
        this.power = { ...this.power, scheduled: { action: request.action, in_s: request.after_s } };
        return { power_state: this.power };
      case "power.cancel":
        this.power = { ...this.power, scheduled: undefined };
        return null;
      case "brightness.set":
        this.power = { ...this.power, brightness: request.level ?? 0 };
        return { power_state: this.power };
      case "wake.list":
        return { wake: this.wake };
      case "wake.add":
        this.wake.machines.push({ id: request.mac, name: request.name, mac: request.mac });
        return { wake: this.wake };
      case "wake.remove":
        this.wake.machines = this.wake.machines.filter(({ id }) => id !== request.machine);
        return { wake: this.wake };
      case "wake.send":
        this.woken.push(request.machine);
        return null;
      case "lights.list":
        return { lights: this.lights };
      case "lights.set": {
        const at = this.lights.findIndex(({ id }) => id === request.light);
        if (at < 0) throw new Failure("not_found");
        const { on, level, temperature, color } = request;
        const given = Object.entries({ on, level, temperature, color }).filter(([, value]) => value != null);
        const change: Partial<typeof request> = Object.fromEntries(given);
        let light = this.lights[at]!;
        if (light.available) light = { ...light, on: true, ...change, id: light.id } as typeof light;
        if (change.color) light = { ...light, temperature: undefined };
        if (change.temperature != null) light = { ...light, color: undefined };
        this.lights = this.lights.with(at, light);
        return { light };
      }
      case "links.list":
        return { links: this.links.map(({ url: _, ...link }) => link) };
      case "links.create": {
        const { name, remote, control, valid_s } = request;
        const created = Math.round(Date.now() / 1000);
        const id = `l${this.links.length + 1}`;
        const secret = `${id}-QWxsIHlvdXIgYmFzZSBhcmU`;
        const given = { id, name, remote, control, created, valid_until: created + valid_s, url: `/#run?s=${secret}` };
        this.links.push(given);
        return { link: given };
      }
      case "links.remove":
        this.links = this.links.filter(({ id }) => id !== request.link);
        return null;
      case "screen.monitors":
        return {
          monitors: [
            { id: "m1", name: "Desk", width: 1920, height: 1080, x: 0, y: 0 },
            { id: "m2", name: "Laptop", width: 1920, height: 1080, x: 1920, y: 0 },
          ],
        };
      case "screen.start": {
        const width = Math.min(1920, request.max_width);
        this.screen = { monitor: request.monitor, width, quality: request.quality, key: `key${++this.frame}` };
        return { screen: { url: "/t/screen", key: this.screen.key, width, height: Math.round((width * 9) / 16) } };
      }
      case "screen.stop":
        this.screen = null;
        return null;
      case "pointer.move_to":
        this.pointer = { x: request.x, y: request.y };
        this.frame++;
        return null;
      default:
        return undefined;
    }
  }

  /** A finished upload. */
  store(path: string, content: Buffer): void {
    this.contents[path] = content.toString();
    const cut = path.lastIndexOf("/");
    const entry: Entry = { name: path.slice(cut + 1), kind: "file", size: content.length, modified: day(10) };
    this.folders[path.slice(0, cut)]!.push(entry);
  }
}
