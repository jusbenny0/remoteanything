import { useEffect, useReducer } from "preact/hooks";
import type { Connection } from "../link/connection.ts";
import type { Permission, ReplyOf, Request, Topic } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import { session as currentSession } from "./link.ts";

export interface FeedSession {
  readonly connection: Connection | null;
  allows(permission: Permission): boolean;
  has(feature: string): boolean;
  subscribe(listener: () => void): () => void;
}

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
export class Feed {
  readonly #session: () => FeedSession;
  readonly #wanted = new Map<Topic, Set<() => void>>();
  readonly #data = new Map<Topic, { value: unknown; at: number; order: number }>();
  #remote: string | null = null;
  #connection: Connection | null = null;
  #timer: ReturnType<typeof setInterval> | undefined;
  readonly #reported = new Set<Topic>();
  readonly #missing = new Map<Topic, ReturnType<typeof setTimeout>>();
  #planned = false;
  /** What this agent turned out not to report. */
  readonly #unreported = new Set<Topic>();
  #turn = 0;
  #order = 0;

  constructor(getSession: () => FeedSession = () => currentSession) {
    this.#session = getSession;
  }

  get<T extends Topic>(topic: T): { value: Data[T]; at: number } | null {
    return (this.#data.get(topic) as { value: Data[T]; at: number } | undefined) ?? null;
  }

  /** Shows a change at once that the computer will confirm. The result takes it back. */
  expect<T extends Topic>(topic: T, value: Data[T]): () => void {
    const before = this.#data.get(topic);
    this.#take(topic, value);
    return () => {
      // Not if the computer has told something newer.
      if (this.#data.get(topic)?.value !== value) return;
      if (before) this.#data.set(topic, before);
      else this.#data.delete(topic);
      this.#tell(topic);
    };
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
    const sync = () => {
      const session = this.#session();
      if (session.connection === this.#connection) return;
      this.#connection = session.connection;
      this.#unreported.clear();
      this.#reported.clear();
      this.#clearMissing();
      if (!this.#connection) this.#forgetTickets();
      this.#connection?.onEvent((data) => {
        for (const topic of Object.keys(SOURCES) as Topic[]) {
          const value = data[SOURCES[topic].key];
          if (value !== undefined) {
            this.#clearMissing(topic);
            this.#take(topic, value);
          }
        }
      });
      this.#watch();
    };
    this.#session().subscribe(sync);
    sync();
  }

  #watch(): void {
    clearInterval(this.#timer);
    const session = this.#session();
    const connection = this.#connection;
    if (!connection) return;
    const topics = [...this.#wanted.keys()].filter((topic) => {
      const { permission, feature, always } = SOURCES[topic];
      return (!permission || session.allows(permission)) && (always || session.has(feature));
    });
    const reported = topics.filter((topic) => session.has("watch") && session.has(SOURCES[topic].feature) && !this.#unreported.has(topic));
    const asked = topics.filter((topic) => !reported.includes(topic));

    for (const topic of [...this.#reported]) {
      if (!reported.includes(topic)) {
        this.#reported.delete(topic);
        this.#clearMissing(topic);
      }
    }
    for (const topic of reported) {
      if (this.#reported.has(topic)) continue;
      this.#reported.add(topic);
      const { ask, key } = SOURCES[topic];
      if (!ask) continue;
      this.#missing.set(
        topic,
        setTimeout(() => {
          this.#missing.delete(topic);
          if (connection !== this.#connection || !this.#reported.has(topic)) return;
          this.#askOnce(connection, topic, ask, key);
        }, ASK_EVERY),
      );
    }

    if (session.has("watch")) {
      const remote = reported.includes("state") ? { remote: this.#remote ?? undefined } : {};
      const turn = ++this.#turn;
      connection.do({ type: "watch", topics: reported, ...remote }).catch((error) => {
        if (error instanceof Refused && turn === this.#turn) void this.#sort(connection, reported, turn);
      });
    }
    const ask = () => {
      for (const topic of asked) {
        const { ask, key } = SOURCES[topic];
        if (ask) this.#askOnce(connection, topic, ask, key);
      }
    };
    if (asked.length === 0) return;
    ask();
    this.#timer = setInterval(ask, ASK_EVERY);
  }

  #askOnce(connection: Connection, topic: Topic, ask: Request, key: string): void {
    const order = ++this.#order;
    connection.askAny(ask).then(
      (data) => {
        if (connection === this.#connection && data[key] !== undefined) {
          this.#take(topic, data[key], order);
        }
      },
      () => {},
    );
  }

  #clearMissing(topic?: Topic): void {
    if (topic) {
      clearTimeout(this.#missing.get(topic));
      this.#missing.delete(topic);
      return;
    }
    for (const timer of this.#missing.values()) clearTimeout(timer);
    this.#missing.clear();
  }

  /** The agent refuses the list as a whole, so this finds out which of them it means. */
  async #sort(connection: Connection, topics: Topic[], turn: number): Promise<void> {
    let found = false;
    for (const topic of topics) {
      const remote = topic === "state" ? { remote: this.#remote ?? undefined } : {};
      try {
        await connection.do({ type: "watch", topics: [topic], ...remote });
      } catch (error) {
        if (!(error instanceof Refused)) return;
        this.#unreported.add(topic);
        found = true;
      }
      if (turn !== this.#turn) return;
    }
    if (!found) for (const topic of topics) this.#unreported.add(topic);
    this.#watch();
  }

  /** Addresses of pictures end with the connection that got them. */
  #forgetTickets(): void {
    const players = this.get("players")?.value;
    if (players) this.#keep("players", players.map((player) => ({ ...player, art_url: undefined })));
    const known = this.get("windows")?.value;
    if (known) this.#keep("windows", { ...known, windows: known.windows.map((window) => ({ ...window, icon_url: undefined })) });
  }

  #keep<T extends Topic>(topic: T, value: Data[T]): void {
    const current = this.#data.get(topic)!;
    this.#data.set(topic, { value, at: current.at, order: current.order });
    this.#tell(topic);
  }

  #take(topic: Topic, value: unknown, order = ++this.#order): void {
    if (topic === "state" && (value as Data["state"]).remote !== this.#remote) return;
    const current = this.#data.get(topic);
    if (current && order < current.order) return;
    this.#data.set(topic, { value, at: performance.now(), order });
    this.#tell(topic);
  }

  #tell(topic: Topic): void {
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
