import assert from "node:assert/strict";
import { test } from "node:test";
import { clock, pick } from "../../src/media/players.ts";
import type { Player } from "../../src/protocol/messages.ts";
import { matches, sort } from "../../src/remotes/catalogue.ts";
import { isOn } from "../../src/remotes/value.ts";

test("a search finds beginnings of words, whatever the case and accents", () => {
  assert.ok(matches("cte", "Čtečka"));
  assert.ok(matches("vid pl", "Video player"));
  assert.ok(matches("", "Anything"));
  assert.ok(!matches("layer", "Video player"));
  assert.ok(!matches("video x", "Video player"));
});

test("favourites come first in their own order", () => {
  const entries = ["Zoom", "Anki", "Films", "Music"].map((name) => ({ id: name, name }));
  assert.deepEqual(sort(entries, ["Music", "Films"]).map((e) => e.id), ["Music", "Films", "Anki", "Zoom"]);
});

test("the player that plays is offered, unless another one was chosen", () => {
  const players = [
    { id: "a", status: "stopped" },
    { id: "b", status: "paused" },
    { id: "c", status: "playing" },
  ] as Player[];
  assert.equal(pick(players, null)?.id, "c");
  assert.equal(pick(players, "a")?.id, "a");
  assert.equal(pick(players.slice(0, 2), "gone")?.id, "b");
  assert.equal(pick([], null), null);
});

test("times read like on a player", () => {
  assert.deepEqual([0, 61_000, 3_725_000].map(clock), ["0:00", "1:01", "1:02:05"]);
});

test("a switch understands what programs print", () => {
  assert.deepEqual(["on\n", "Yes", "1", true, "off", 0].map((v) => isOn(v)), [true, true, true, true, false, false]);
  assert.equal(isOn("playing", "playing"), true);
  assert.equal(isOn(undefined), null);
});
