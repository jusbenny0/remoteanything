import assert from "node:assert/strict";
import { test } from "node:test";
import { blank, draft, finish, freshId, move, setDraft, unfinished } from "../../src/editor/draft.ts";
import { join, split } from "../../src/editor/words.ts";
import type { Control, Remote } from "../../src/protocol/messages.ts";

const label = (text: string): Control => ({ type: "label", text });
const remote = (...rows: Control[][]): Remote => ({ ...blank(), name: "Světla v dílně", rows: rows.map((controls) => ({ controls })) });
const shown = () => draft.get()!.rows.map(({ controls }) => controls.map((c) => (c.type === "label" ? c.text : "")).join(""));

test("a command comes apart and together again", () => {
  assert.deepEqual(split(`notify-send "two words" it\\'s '\\' ""`), ["notify-send", "two words", "it's", "\\", ""]);
  for (const words of [["a", "b c", ""], ['say "hi"', "\\n", "'"]]) assert.deepEqual(split(join(words)), words);
  assert.deepEqual(split("  "), []);
});

test("everything that the controls need is declared", () => {
  const whole = finish(
    remote(
      [{ type: "touchpad" }, { type: "volume" }],
      [
        {
          type: "toggle",
          id: "a",
          label: "Lamp",
          on: [{ do: "http", method: "POST", url: "http://lamp.local:8080/{value}" }],
          off: [{ do: "command", argv: ["lamp", "off"] }],
          state: { from: "brightness" },
        },
      ],
    ),
    ["svetla-v-dilne"],
  );
  assert.equal(whole.id, "svetla-v-dilne-2");
  assert.deepEqual([...whole.permissions!].sort(), ["audio", "command", "http", "input", "power"]);
  assert.deepEqual(whole.http_hosts, ["lamp.local"]);
});

test("bringing a window to the front does not count as starting programs", () => {
  const button: Control = { type: "button", id: "a", label: "Player", actions: [{ do: "focus", app: "vlc" }, { do: "keys", keys: "space" }] };
  assert.deepEqual(finish(remote([button]), []).permissions, ["windows", "input"]);
});

test("controls move within a row and between rows", () => {
  setDraft(remote([label("a"), label("b")], [label("c")], [label("d")]));
  assert.deepEqual(move(0, 0, "right"), [0, 1]);
  assert.deepEqual(shown(), ["ba", "c", "d"]);
  assert.deepEqual(move(1, 0, "up"), [0, 0]);
  assert.deepEqual(shown(), ["cba", "d"]);
  assert.deepEqual(move(0, 2, "down"), [1, 1]);
  assert.deepEqual(shown(), ["cb", "da"]);
  setDraft(remote([label("a")], [label("b")]));
  assert.deepEqual(move(0, 0, "down"), [0, 0]);
  assert.deepEqual(shown(), ["ab"]);
  assert.deepEqual(move(0, 1, "right"), [0, 1]);
  assert.deepEqual(shown(), ["ab"]);
  // Out of a shared row at the edge it gets a row of its own.
  assert.deepEqual(move(0, 1, "up"), [0, 0]);
  assert.deepEqual(shown(), ["b", "a"]);
  assert.deepEqual(move(0, 0, "up"), [0, 0]);
  assert.deepEqual(shown(), ["b", "a"]);
  assert.deepEqual(move(0, 0, "down"), [0, 0]);
  assert.deepEqual(move(0, 1, "down"), [1, 0]);
  assert.deepEqual(shown(), ["b", "a"]);
});

test("what is not finished is found", () => {
  const button = (keys: string): Control => ({ type: "button", id: "c1", label: "Go", actions: [{ do: "keys", keys }] });
  assert.equal(unfinished(remote([button("f5")], [{ type: "touchpad" }])), null);
  assert.deepEqual(unfinished(remote([button("f5")], [label("x"), button("")])), { row: 1, column: 1, lack: "keys" });
  assert.equal(freshId(remote([button("f5")])), "c2");
});

test("a row that is shown only on demand stays one", () => {
  setDraft({ ...blank(), rows: [{ more: true, controls: [label("a"), label("b")] }, { controls: [label("c")] }] });
  move(0, 0, "right");
  move(0, 0, "up");
  assert.deepEqual(draft.get()!.rows.map(({ more }) => more), [true, true, undefined]);
  assert.deepEqual(shown(), ["b", "a", "c"]);
  const more = { more: true, controls: [label("a")] };
  assert.deepEqual(finish({ ...blank(), rows: [more, { controls: [label("b")] }] }, []).rows[0], more);
  // The agent refuses a remote that shows nothing.
  assert.deepEqual(finish({ ...blank(), rows: [more] }, []).rows, [{ controls: [label("a")] }]);
});
