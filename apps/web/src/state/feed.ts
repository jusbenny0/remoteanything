import { useEffect, useReducer } from "preact/hooks";
import type { Connection } from "../link/connection.ts";
import type { Permission, ReplyOf, Request, Topic } from "../protocol/messages.ts";
import { session } from "./link.ts";

/** The part of an answer or event that carries each topic. */
interface Data {
  active: ReplyOf<"active">;
  windows: ReplyOf<"windows">;
  players: ReplyOf<"players">;
  volume: ReplyOf<"volume">;
  audio: ReplyOf<"audio">;
  power: ReplyOf<"power_state">;
  state: ReplyOf<"state">;
}

interface Source {
  key: string;
  permission: Permission | null;
  /** Group in `features` that reports it. */
  feature: string;
  /** How to ask an agent that does not report changes. */
  ask: Request | null;
  /** Whether it can be asked without that group too. */
  always?: true;
}

const SOURCES: Record<Topic, Source> = {
  active: { key: "active", permission: "windows", feature: "windows", ask: { type: "windows.active" } },
  windows: { key: "windows", permission: "windows", feature: "windows", ask: { type: "windows.list" } },
  players: { key: "players", permission: "media", feature: "player", always: true, ask: { type: "media.players" } },
  volume: { key: "volume", permission: "audio", feature: "audio", always: true, ask: { type: "volume.get" } },
  audio: { key: "audio", permission: "audio", feature: "audio", ask: { type: "audio.list" } },
  power: { key: "power_state", permission: "power", feature: "power", ask: { type: "power.get" } },
  state: { key: "state", permission: null, feature: "controls", ask: null },
};
const ASK_EVERY = 1_000;

/**
 * What the computer reports by itself. Components say what they show, and only
 * that is watched; with an agent that cannot report, it is asked every second.
 */
class Feed {
  readonly #wanted = new Map<Topic, Set<() => void>>();
  readonly #data = new Map<Topic, { value: unknown; at: number }>();
  #remote: string | null = null;
  #connection: Connection | null = null;
  #timer: ReturnType<typeof setInterval> | undefined;
  #planned = false;

  get<T extends Topic>(topic: T): { value: Data[T]; at: number } | null {
    return (this.#data.get(topic) as { value: Data[T]; at: number } | undefined) ?? null;
  }

  /** Shows a change at once that the computer will confirm. */
  expect<T extends Topic>(topic: T, value: Data[T]): void {
    this.#take(topic, value);
  }

  want(topic: Topic, listener: () => void, remote: string | null): () => void {
    const listeners = this.#wanted.get(topic) ?? new Set();
    this.#wanted.set(topic, listeners.add(listener));
    if (topic === "state" && this.#remote !== remote) {
      this.#remote = remote;
      this.#data.delete("state");
    }
    this.#plan();
    return () => {
      listeners.delete(listener);
      if (listeners.size === 0) this.#wanted.delete(topic);
      this.#plan();
    };
  }

  /** Once per round of rendering, however many components come and go in it. */
  #plan(): void {
    if (this.#planned) return;
    this.#planned = true;
    queueMicrotask(() => {
      this.#planned = false;
      this.#watch();
    });
  }

  start(): void {
    session.subscribe(() => {
      if (session.connection === this.#connection) return;
      this.#connection = session.connection;
      this.#connection?.onEvent((data) => {
        for (const topic of Object.keys(SOURCES) as Topic[]) {
          const value = data[SOURCES[topic].key];
          if (value !== undefined) this.#take(topic, value);
        }
      });
      this.#watch();
    });
  }

  #watch(): void {
    clearInterval(this.#timer);
    const connection = this.#connection;
    if (!connection) return;
    const topics = [...this.#wanted.keys()].filter((topic) => {
      const { permission, feature, always } = SOURCES[topic];
      return (!permission || session.allows(permission)) && (always || session.has(feature));
    });
    const reported = topics.filter((topic) => session.has("watch") && session.has(SOURCES[topic].feature));
    const asked = topics.filter((topic) => !reported.includes(topic));
    if (session.has("watch")) {
      const remote = reported.includes("state") ? { remote: this.#remote } : {};
      connection.do({ type: "watch", topics: reported, ...remote }).catch(() => {});
    }
    const ask = () => {
      for (const topic of asked) {
        const { ask, key } = SOURCES[topic];
        if (!ask) continue;
        connection.askAny(ask).then(
          (data) => this.#take(topic, data[key]),
          () => {},
        );
      }
    };
    if (asked.length === 0) return;
    ask();
    this.#timer = setInterval(ask, ASK_EVERY);
  }

  #take(topic: Topic, value: unknown): void {
    if (topic === "state" && (value as Data["state"]).remote !== this.#remote) return;
    this.#data.set(topic, { value, at: performance.now() });
    for (const listener of this.#wanted.get(topic) ?? []) listener();
  }
}

export const feed = new Feed();

/** Follows a topic while the component is shown. `null` until something is known. */
export function useTopic<T extends Topic>(topic: T, remote: string | null = null): Data[T] | null {
  const [, render] = useReducer((count: number) => count + 1, 0);
  useEffect(() => feed.want(topic, () => render(null), remote), [topic, remote]);
  // What was known before the connection was lost is still the best guess.
  return feed.get(topic)?.value ?? null;
}

