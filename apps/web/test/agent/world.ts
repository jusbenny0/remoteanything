import type { Player, Remote, Reply, Request, Volume } from "../../src/protocol/messages.ts";
import { Failure } from "./agent.ts";

/** The pretended computer behind the stand-in agent. */
export class World {
  name = "studio";
  /** What a text field in the focused window would contain. */
  typed = "";
  /** Characters that no keyboard layout has. */
  unwritable: RegExp | null = null;
  pointer = { x: 0, y: 0 };
  /** Keys and buttons that were still down when a connection ended. */
  heldAtEnd: string[] = [];
  volume: Volume = { level: 0.4, muted: false };
  players: Player[] = [
    {
      id: "one",
      name: "Player",
      status: "playing",
      title: "Slow Train North",
      artists: ["The Quiet Post"],
      length_ms: 214_000,
    },
  ];
  remotes: Remote[];

  constructor(remotes: Remote[]) {
    this.remotes = remotes;
  }

  perform(request: Request): Reply | null {
    switch (request.type) {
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
        this.#key(request.keys);
        return null;
      case "media.players":
        return { players: this.players };
      case "media.control": {
        const player = this.players.find((p) => p.id === request.player) ?? this.players[0];
        if (!player) throw new Failure("not_found");
        if (request.command === "play_pause") player.status = player.status === "playing" ? "paused" : "playing";
        if (request.command === "play") player.status = "playing";
        if (request.command === "pause") player.status = "paused";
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
      case "power":
        return { power: { action: request.action, allowed: "yes", performed: true } };
      case "remotes.list":
        return {
          remotes: this.remotes.map(({ id, name, description, permissions }) => ({
            id,
            name,
            ...(description && { description }),
            permissions: permissions ?? [],
            approved: true,
          })),
        };
      case "remotes.get": {
        const remote = this.remotes.find((r) => r.id === request.remote);
        if (!remote) throw new Failure("not_found");
        return { remote };
      }
      case "remotes.run":
        return { run: { steps: 1 } };
      default:
        return null;
    }
  }

  #key(key: string): void {
    if (key === "backspace") this.typed = [...this.typed].slice(0, -1).join("");
    if (key === "enter") this.typed += "\n";
    if (key === "space") this.typed += " ";
  }
}
