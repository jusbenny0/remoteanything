import { CATALOGUE } from "./remotes.ts";
import type { Update, Active, Face, Player, Remote, RemoteState, Reply, Request, Topic, View, Volume } from "../../src/protocol/messages.ts";
import { Failure } from "./agent.ts";
import { Computer } from "./computer.ts";

/** The pretended computer behind the stand-in agent. */
export class World {
  name = "studio";
  readonly computer = new Computer();
  /** Like an agent that lets a device use and change what it wrote, if that does no more than the device may do itself. */
  trusts = false;
  /** What a text field in the focused window would contain. */
  typed = "";
  /** Characters that no keyboard layout has. */
  unwritable: RegExp | null = null;
  pointer = { x: 0, y: 0 };
  /** Keys and buttons that were still down when a connection ended. */
  heldAtEnd: string[] = [];
  update: Update = { version: "0.2.0", possible: true };
  volume: Volume = { level: 0.4, muted: false };
  players: Player[] = [
    {
      id: "one",
      name: "Player",
      status: "playing",
      title: "Slow Train North",
      artists: ["The Quiet Post"],
      length_ms: 214_000,
      position_ms: 81_000,
      art_url: "/t/picture.svg",
      shuffle: false,
      repeat: "off",
      can_seek: true,
    },
  ];
  active: Active = { remotes: [] };
  remotes: View[];
  /** Remotes that nobody approved. */
  unapproved = ["later"];
  states: Record<string, RemoteState["values"]> = {
    lamp: { warmth: "21.5 °C", level: 60, scene: "work", power: true },
  };
  output = "";

  constructor(remotes: View[]) {
    this.remotes = remotes;
  }

  /** What an event about a topic would say now. */
  report(topic: Topic, remote: string): Reply | null {
    switch (topic) {
      case "players":
        return { players: this.players };
      case "volume":
        return { volume: this.volume };
      case "windows":
        return { windows: this.computer.windows };
      case "audio":
        return { audio: this.computer.audio };
      case "power":
        return { power_state: this.computer.power };
      case "active":
        return { active: this.active };
      case "state":
        return { state: { remote, values: this.states[remote] ?? {} } };
      default:
        return null;
    }
  }

  readonly catalogue = CATALOGUE.map((entry) => ({ ...entry }));
  /** Programs that this computer does not have. */
  missing: Record<string, string[]> = { disk: ["df"] };
  /** Generic remotes that are kept aside. */
  extra: string[] = [];

  /** Written by a device. */
  readonly saved = new Map<string, Remote>();

  perform(request: Request): Reply | null {
    const answer = this.computer.perform(request);
    if (answer !== undefined) return answer;
    switch (request.type) {
      case "update.get":
        return { update: this.update };
      case "update.install":
        if (this.update.installing || !this.update.possible) throw new Failure("unavailable");
        this.update = { ...this.update, installing: true };
        delete this.update.failed;
        return { update: this.update };
      case "pointer.move":
        this.pointer.x += request.dx;
        this.pointer.y += request.dy;
        return null;
      case "text.type":
        if (this.unwritable?.test(request.text)) throw new Failure("unsupported_text");
        this.typed += request.text;
        return null;
      case "key.event":
        if (request.action !== "up") this.#key(request.key);
        return null;
      case "key.combo":
        if (request.keys === "ctrl+v") {
          this.typed += this.computer.clipboard.text ?? "";
          return null;
        }
        this.#key(request.keys);
        return null;
      case "media.players":
        return { players: this.players };
      case "media.control": {
        const player = this.#player(request.player);
        if (request.command === "play_pause") player.status = player.status === "playing" ? "paused" : "playing";
        if (request.command === "play") player.status = "playing";
        if (request.command === "pause") player.status = "paused";
        if (request.command === "next") Object.assign(player, { title: "Over the Hills and Back", position_ms: 0 });
        return null;
      }
      case "media.set": {
        const { type: _, id: __, player, ...changes } = request as typeof request & { id?: number };
        Object.assign(this.#player(player), changes);
        return null;
      }
      case "volume.get":
        return { volume: this.volume };
      case "volume.set": {
        const level = request.level ?? this.volume.level + (request.delta ?? 0);
        const muted =
          request.mute === "toggle" ? !this.volume.muted : request.mute ? request.mute === "on" : this.volume.muted;
        this.volume = { level: Math.min(1, Math.max(0, level)), muted };
        return { volume: this.volume };
      }
      case "catalogue.list":
        return { catalogue: this.catalogue.map((entry) => ({ ...entry, on: this.remotes.some(({ id }) => id === entry.id) })) };
      case "catalogue.enable": {
        const entry = this.catalogue.find(({ id }) => id === request.remote);
        if (!entry) throw new Failure("not_found");
        if (this.unapproved.includes(entry.id)) throw new Failure("not_approved");
        const { missing_programs: _, ...rest } = entry;
        this.remotes = [...this.remotes, { ...rest, permissions: [], rows: [] }];
        return null;
      }
      case "catalogue.disable":
        this.remotes = this.remotes.filter(({ id }) => id !== request.remote);
        return null;
      case "remotes.list":
        return {
          remotes: this.remotes.map(({ id, name, description, permissions, apps, translations }) => ({
            id,
            name,
            ...(description && { description }),
            ...(apps && { apps }),
            permissions: permissions ?? [],
            approved: !this.unapproved.includes(id),
            ...(this.trusts && this.saved.has(id) && { own: true, ...(!this.unapproved.includes(id) && { unreviewed: true }) }),
            ...(this.missing[id] && { missing_programs: this.missing[id] }),
            ...(translations && { translations }),
            ...(this.extra.includes(id) && { extra: true }),
          })),
        };
      case "remotes.save": {
        const { rows, ...rest } = request.remote;
        this.saved.set(request.remote.id, request.remote);
        const view = { ...rest, rows: rows.map((row) => ({ ...row, controls: row.controls as unknown as Face[] })) } as View;
        this.remotes = [...this.remotes.filter(({ id }) => id !== view.id), view];
        const { permissions = [] } = request.remote;
        const isHarmless = this.trusts && permissions.every((name) => /^(input|media|audio)$/.test(name));
        this.unapproved = this.unapproved.filter((id) => id !== view.id);
        if (!isHarmless) this.unapproved.push(view.id);
        return null;
      }
      case "remotes.draft": {
        const saved = this.saved.get(request.remote);
        if (!saved || !(this.trusts || this.unapproved.includes(saved.id))) throw new Failure("not_found");
        return { draft: saved };
      }
      case "remotes.remove":
        this.saved.delete(request.remote);
        this.remotes = this.remotes.filter(({ id }) => id !== request.remote);
        return null;
      case "remotes.get":
        if (this.unapproved.includes(request.remote)) throw new Failure("not_approved");
        return { remote: this.#remote(request.remote) };
      case "remotes.run": {
        const { id } = this.#remote(request.remote);
        if (this.unapproved.includes(id)) throw new Failure("not_approved");
        const values = (this.states[id] ??= {});
        if (request.value != null) values[request.control] = request.value;
        return { run: { steps: 1, output: this.output } };
      }
      default:
        return null;
    }
  }

  #remote(id: string): View {
    const remote = this.remotes.find((remote) => remote.id === id);
    if (!remote) throw new Failure("not_found");
    return remote;
  }

  #player(id: string | null | undefined): Player {
    const player = this.players.find((player) => player.id === id) ?? this.players[0];
    if (!player) throw new Failure("not_found");
    return player;
  }

  #key(key: string): void {
    if (key === "backspace") this.typed = [...this.typed].slice(0, -1).join("");
    if (key === "enter") this.typed += "\n";
    if (key === "space") this.typed += " ";
  }
}
