import assert from "node:assert/strict";
import { test } from "node:test";
import type { Connection } from "../../src/link/connection.ts";
import type { Permission, Request, Topic } from "../../src/protocol/messages.ts";
import type { FeedSession } from "../../src/state/feed.ts";
import { Feed } from "../../src/state/feed.ts";

class FakeConnection {
  readonly asks: Request[] = [];
  readonly watches: Topic[][] = [];
  onEventListener: (data: Record<string, unknown>) => void = () => {};
  askHandler: (request: Request) => Promise<Record<string, unknown>> = async () => ({});

  onEvent(listener: (data: Record<string, unknown>) => void): void {
    this.onEventListener = listener;
  }

  async do(request: Request): Promise<void> {
    if (request.type === "watch") this.watches.push(request.topics);
  }

  async askAny(request: Request): Promise<Record<string, unknown>> {
    this.asks.push(request);
    return this.askHandler(request);
  }
}

function makeSession(connection: FakeConnection): FeedSession {
  const listeners = new Set<() => void>();
  return {
    connection: connection as unknown as Connection,
    allows: (_permission: Permission) => true,
    has: (_feature: string) => true,
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

test("asks once after ~1 s for any watched topic with ask when no event arrives, and stops if unwanted", async () => {
  const connection = new FakeConnection();
  connection.askHandler = async (request) => {
    switch (request.type) {
      case "windows.active":
        return { active: { remotes: [], window: null } };
      case "windows.list":
        return { windows: { windows: [], desktops: [] } };
      case "media.players":
        return { players: [] };
      case "volume.get":
        return { volume: { level: 0.5, muted: false } };
      case "audio.list":
        return { audio: { outputs: [], programs: [] } };
      case "power.get":
        return { power_state: { actions: ["lock"] } };
      default:
        return {};
    }
  };
  const feed = new Feed(() => makeSession(connection));
  feed.start();

  const topics: Topic[] = ["active", "windows", "players", "volume", "audio", "power", "state"];
  const stops = topics.map((topic) => feed.want(topic, () => {}, "r1"));
  // Wait long enough for the 1s fallback, plus extra time to verify it only asks once.
  await wait(1_350);
  assert.deepEqual(
    connection.asks.map((r) => r.type).sort(),
    ["audio.list", "media.players", "power.get", "volume.get", "windows.active", "windows.list"],
  );
  for (const topic of ["active", "windows", "players", "volume", "audio", "power"] as const) {
    assert.ok(feed.get(topic) !== null, `${topic} should be populated by fallback ask`);
  }
  assert.equal(feed.get("state"), null);

  await wait(1_100);
  assert.equal(connection.asks.length, 6);
  for (const stop of stops) stop();

  // If the screen stops wanting the topic before 1 s, it does not ask at all.
  connection.asks.length = 0;
  const stopEarly = feed.want("power", () => {}, null);
  await wait(200);
  stopEarly();
  await wait(1_000);
  assert.equal(connection.asks.length, 0);
});

test("an older ask reply never overwrites a newer event", async () => {
  const connection = new FakeConnection();
  let resolveAsk!: (data: Record<string, unknown>) => void;
  connection.askHandler = () =>
    new Promise((resolve) => {
      resolveAsk = resolve;
    });
  const feed = new Feed(() => makeSession(connection));
  feed.start();

  const stop = feed.want("power", () => {}, null);
  await wait(1_150);
  assert.equal(connection.asks.length, 1);

  // Newer event arrives while power.get is still in flight.
  connection.onEventListener({ power_state: { actions: ["lock", "screen_off"], brightness: 0.9 } });
  assert.equal(feed.get("power")?.value.brightness, 0.9);

  // Stale power.get answer arrives afterwards and must be ignored.
  resolveAsk({ power_state: { actions: ["lock"], brightness: 0.2 } });
  await wait(20);
  assert.deepEqual(feed.get("power")?.value, { actions: ["lock", "screen_off"], brightness: 0.9 });
  stop();
});
