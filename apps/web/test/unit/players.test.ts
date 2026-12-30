import assert from "node:assert/strict";
import { test } from "node:test";
import { namesOf } from "../../src/media/players.ts";
import type { Player } from "../../src/protocol/messages.ts";

const names = (...players: [name: string, title?: string][]) =>
  namesOf(players.map(([name, title], i) => ({ id: `${i}`, name, title, status: "playing" }) as Player));

test("only players with the same name are told apart by what they play", () => {
  assert.deepEqual(names(["VLC", "Song"], ["Browser", "News"]), ["VLC", "Browser"]);
  assert.deepEqual(names(["Browser", "News"], ["VLC", "Song"], ["Browser", "Weather"]), ["News", "VLC", "Weather"]);
});

test("without a title, or with the same one, they get numbers", () => {
  assert.deepEqual(names(["Browser"], ["Browser"]), ["Browser 1", "Browser 2"]);
  assert.deepEqual(names(["Browser", "Live"], ["Browser", "Live"]), ["Live 1", "Live 2"]);
  assert.deepEqual(names(["Browser"], ["Browser", "News"]), ["Browser", "News"]);
});
