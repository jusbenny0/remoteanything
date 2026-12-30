import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import type { Step } from "../../src/keyboard/typist.ts";
import { GUARD } from "../../src/keyboard/typist.ts";
import type { Outcome } from "../../src/keyboard/writer.ts";
import { Writer } from "../../src/keyboard/writer.ts";

let sent: Step[][];
let answers: ((outcome: Outcome) => void)[];
let writer: Writer;

beforeEach(() => {
  sent = [];
  answers = [];
  writer = new Writer(
    (steps) => {
      sent.push(steps);
      return new Promise((resolve) => answers.push(resolve));
    },
    () => {},
  );
});

const g = (text: string) => GUARD + text;
const answer = async (outcome: Outcome) => {
  answers.shift()!(outcome);
  await Promise.resolve();
  await Promise.resolve();
};

test("what was confirmed is not offered again", async () => {
  writer.input(g("pr"));
  await answer("done");
  writer.input(g("pril"));
  await answer("unsent");
  assert.deepEqual(writer.stranded, { sure: true, text: "il" });
  writer.input(g("prilis"));
  assert.equal(sent.length, 2);
  writer.send();
  assert.deepEqual(sent.at(-1), [{ type: "ilis" }]);
  assert.equal(writer.stranded, null);
});

test("what was on its way is uncertain, together with everything after it", async () => {
  writer.input(g("a"));
  await answer("done");
  writer.input(g("ab"));
  writer.input(g("abc"));
  await answer("lost");
  await answer("lost");
  assert.deepEqual(writer.stranded, { sure: false, text: "bc" });
  assert.equal(writer.field, g("abc"));
});

test("lines that left the field come back to it", async () => {
  writer.input(g("one\n"));
  writer.input(g("two"));
  await answer("lost");
  assert.deepEqual(writer.stranded, { sure: false, text: "one\ntwo" });
  writer.send();
  assert.deepEqual(sent.at(-1), [{ type: "one" }, { key: "enter", times: 1 }, { type: "two" }]);
});

test("when the cursor moves, only the rest is left to send", async () => {
  writer.input(g("pr"));
  await answer("done");
  writer.input(g("prilis"));
  await answer("unsent");
  writer.leave();
  assert.equal(writer.field, g("ilis"));
  writer.send();
  assert.deepEqual(sent.at(-1), [{ type: "ilis" }]);
});

test("a refused character empties the field", async () => {
  writer.input(g("a😀"));
  await answer("refused");
  assert.equal(writer.field, GUARD);
  assert.equal(writer.stranded, null);
});
