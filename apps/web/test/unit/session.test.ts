import assert from "node:assert/strict";
import { afterEach, beforeEach, test } from "node:test";
import * as handshake from "../../src/protocol/handshake.ts";
import { parseInvitation } from "../../src/link/login.ts";
import type { State } from "../../src/link/session.ts";
import { Session } from "../../src/link/session.ts";
import type { Computer } from "../../src/link/store.ts";
import { Refused } from "../../src/protocol/messages.ts";
import { Agent } from "../agent/agent.ts";

let agent: Agent;
let session: Session;
let port: number;
let saved: Computer | null = null;

beforeEach(async () => {
  agent = new Agent();
  port = Number(new URL(await agent.listen()).port);
  session = create(null);
});

afterEach(async () => {
  session.stop();
  await agent.stop();
});

function create(computer: Computer | null): Session {
  saved = computer;
  return new Session({
    url: `ws://127.0.0.1:${port}/`,
    deviceName: "Phone",
    computer,
    createKey: handshake.DeviceKey.create,
    save: (c) => (saved = c),
  });
}

const invitation = () => parseInvitation(agent.invite())!;

function until<S extends State["is"]>(is: S): Promise<Extract<State, { is: S }>> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`waited for ${is}, still ${session.state.is}`)), 5_000);
    const check = () => {
      if (session.state.is !== is) return;
      clearTimeout(timer);
      stop();
      resolve(session.state as Extract<State, { is: S }>);
    };
    const stop = session.subscribe(check);
    check();
  });
}

test("both sides show the same digits for a QR code", async () => {
  const shown = new Promise<string>((resolve) => {
    agent.accept = async (_, code) => {
      resolve(code);
      await new Promise((later) => setTimeout(later, 100));
      return true;
    };
  });
  void session.pair(invitation());
  const code = await shown;
  await new Promise((later) => setTimeout(later, 30));
  assert.deepEqual(session.state, { is: "pairing", code, compare: true });
  await until("ready");
});

test("pairs, stays connected and is remembered", async () => {
  const states: string[] = [];
  session.subscribe(() => states.push(session.state.is));
  void session.pair(invitation());
  await until("ready");
  assert.deepEqual(states, ["pairing", "pairing", "connecting", "ready"]);
  assert.equal(saved?.name, "studio");

  session.stop();
  session = create(saved);
  session.start();
  const { connection } = await until("ready");
  assert.deepEqual(await connection.ask({ type: "volume.get" }, "volume"), { level: 0.4, muted: false });
});

test("pairs by the code that the person types on the computer", async () => {
  for (const honest of [false, true]) {
    let type!: (code: string) => void;
    agent.inviteByCode(new Promise((resolve) => (type = resolve)));
    const pairing = session.pair(null);
    await new Promise<void>((resolve) => {
      const stop = session.subscribe(() => {
        if (session.state.is !== "pairing" || !session.state.code) return;
        assert.match(session.state.code, /^\d{6}$/);
        type(honest ? session.state.code : "wrong");
        stop();
        resolve();
      });
    });
    if (honest) await until("ready");
    else await pairing;
    if (!honest) assert.equal(session.state.is, "pairing-failed");
  }
});

test("an address that now belongs to another computer gets no signature", async () => {
  void session.pair(invitation());
  await until("ready");
  agent.serverId = "somebody else";
  agent.disconnect();
  assert.equal((await until("replaced")).name, "studio");
});

test("only a complete invitation counts", () => {
  const good = agent.invite();
  assert.ok(parseInvitation(good));
  for (const bad of ["", "#", "#mouse", good.replace("v=1", "v=2"), good.slice(0, -1), good.replace("fp=", "x=")]) {
    assert.equal(parseInvitation(bad), null, bad);
  }
});

test("a person who refuses, a closed window and a wrong secret store nothing", async () => {
  const invited = invitation();
  agent.accept = async () => false;
  await session.pair(invited);
  assert.deepEqual(session.state, { is: "pairing-failed", reason: "rejected" });
  await session.pair(invited);
  assert.deepEqual(session.state, { is: "pairing-failed", reason: "closed" });
  agent.accept = async () => true;
  await session.pair({ ...invitation(), secret: handshake.random(16) });
  assert.deepEqual(session.state, { is: "pairing-failed", reason: "rejected" });
  assert.equal(saved, null);
  assert.equal(agent.devices.size, 0);
});

test("comes back by itself after the agent restarts", async () => {
  void session.pair(invitation());
  await until("ready");
  await agent.stop();
  await until("connecting");
  await new Promise((resolve) => setTimeout(resolve, 300));
  await agent.listen(port);
  await until("ready");
});

test("a removed device stops trying", async () => {
  void session.pair(invitation());
  await until("ready");
  agent.devices.clear();
  agent.disconnect();
  await until("revoked");
});

test("a hidden page lets go of everything and disconnects", async () => {
  void session.pair(invitation());
  const { connection } = await until("ready");
  connection.buttonDown("left");
  connection.keyDown("alt");
  session.setVisible(false);
  assert.equal(connection.isOpen, false);
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.deepEqual(agent.world.heldAtEnd, []);
  assert.deepEqual(agent.log.slice(-2), [
    { type: "pointer.button", button: "left", action: "up" },
    { type: "key.event", key: "alt", action: "up" },
  ]);
  assert.equal(session.state.is, "connecting");
  session.setVisible(true);
  await until("ready");
});

test("movements arrive before the click that follows them", async () => {
  void session.pair(invitation());
  const { connection } = await until("ready");
  connection.move(1.234, 2);
  connection.move(1, 1);
  await connection.do({ type: "pointer.button", button: "left", action: "click" });
  const moved = agent.log.filter((r) => r.type === "pointer.move").reduce((sum, r) => sum + r.dx, 0);
  assert.equal(Math.round(moved * 100), 223);
  assert.equal(agent.log.at(-1)?.type, "pointer.button");
});

test("errors reach the caller, and so does the end of the connection", async () => {
  void session.pair(invitation());
  const { connection } = await until("ready");
  await assert.rejects(connection.ask({ type: "remotes.get", remote: "x" }, "remote"), (e) => {
    return e instanceof Refused && e.code === "not_found";
  });
  agent.delay = 200;
  const waiting = connection.do({ type: "ping" });
  agent.disconnect();
  await assert.rejects(waiting, { name: "Disconnected" });
});

test("a computer that stops answering while signing in does not hold up the next try", async () => {
  void session.pair(invitation());
  await until("ready");
  agent.ignores.add("auth");
  agent.disconnect();
  await new Promise((resolve) => setTimeout(resolve, 1_800));
  agent.ignores.clear();
  session.retryNow();
  await until("ready");
});

test("pairing fails when the computer stops answering in the middle", { timeout: 9_000 }, async () => {
  agent.ignores.add("pair.request");
  await session.pair(invitation());
  assert.equal(session.state.is, "pairing-failed");
});

test("a network change interrupts a stale sign-in after the retry delay", async () => {
  void session.pair(invitation());
  await until("ready");
  agent.ignores.add("auth");
  agent.disconnect();
  await until("connecting");
  await new Promise((resolve) => setTimeout(resolve, 1_800));
  agent.ignores.clear();
  session.retryNow();
  await new Promise((resolve) => setTimeout(resolve, 1_000));
  assert.equal(session.state.is, "ready");
});

test("an online event cannot wake a hidden page", async () => {
  void session.pair(invitation());
  await until("ready");
  session.setVisible(false);
  await until("connecting");
  const attempts = session.state;
  agent.devices.clear();
  session.retryNow();
  await new Promise((resolve) => setTimeout(resolve, 250));
  assert.equal(session.state, attempts);
  session.setVisible(true);
  await until("revoked");
});

test("late presses on a disconnected socket do not start a heartbeat", async (t) => {
  void session.pair(invitation());
  const { connection } = await until("ready");
  session.stop();
  const timers = t.mock.method(globalThis, "setInterval");
  try {
    connection.keyDown("shift");
    connection.buttonDown("left");
    assert.equal(timers.mock.callCount(), 0);
  } finally {
    connection.release();
  }
});
