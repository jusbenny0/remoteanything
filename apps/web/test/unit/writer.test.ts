import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import type { Step } from "../../src/keyboard/typist.ts";
import { GUARD } from "../../src/keyboard/typist.ts";
import type { Outcome } from "../../src/keyboard/writer.ts";
import { Writer } from "../../src/keyboard/writer.ts";

let sent: Step[];
let answers: ((outcome: Outcome) => void)[];
let writer: Writer;

beforeEach(() => {
  sent = [];
  answers = [];
  writer = new Writer(
    (step) => {
      sent.push(step);
      return new Promise((resolve) => answers.push(resolve));
    },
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
  assert.deepEqual(sent.at(-1), { type: "ilis" });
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
  assert.deepEqual(sent.slice(-3), [{ type: "one" }, { key: "enter", times: 1 }, { type: "two" }]);
});

test("when the cursor moves, only the rest is left to send", async () => {
  writer.input(g("pr"));
  await answer("done");
  writer.input(g("prilis"));
  await answer("unsent");
  writer.leave();
  assert.equal(writer.field, g("ilis"));
  writer.send();
  assert.deepEqual(sent.at(-1), { type: "ilis" });
});

test("a refused text comes back, and nothing that arrived beside it", async () => {
  writer.input(g("a"));
  writer.input(g("a😀"));
  writer.input(g("a😀b"));
  await answer("done");
  await answer("refused");
  await answer("done");
  assert.deepEqual(writer.stranded, { sure: true, text: "😀" });
  assert.equal(writer.field, g("😀"));
  writer.input(g(""));
  assert.equal(writer.stranded, null);
  writer.input(g("c"));
  assert.deepEqual(sent.at(-1), { type: "c" });
});

test("what follows a refused text and is lost comes back behind it", async () => {
  writer.input(g("😀"));
  writer.input(g("😀b"));
  await answer("refused");
  writer.input(g("😀 c"));
  await answer("lost");
  assert.deepEqual(writer.stranded, { sure: false, text: "😀b c" });
});

test("text that left the field before its answer comes back if it did not arrive", async () => {
  writer.input(g("helo"));
  writer.input(g("hello"));
  writer.leave();
  assert.equal(writer.field, GUARD);
  writer.input(g(" you"));
  await answer("lost");
  await answer("lost");
  await answer("lost");
  await answer("lost");
  assert.deepEqual(writer.stranded, { sure: false, text: "hello you" });
  writer.leave();
  assert.equal(writer.stranded!.text, "hello you");
  writer.send();
  assert.deepEqual(sent.at(-1), { type: "hello you" });
  assert.equal(sent.length, 5);
});

test("text that left the field and arrived is gone", async () => {
  writer.input(g("one"));
  writer.leave();
  writer.input(g("two"));
  await answer("done");
  await answer("done");
  assert.equal(writer.stranded, null);
  assert.equal(writer.field, g("two"));
});

test("what was thrown away does not come back", async () => {
  writer.input(g("one"));
  writer.reset();
  await answer("lost");
  assert.equal(writer.stranded, null);
});

test("a confirmed part is not offered again though the rest is still on its way", async () => {
  writer.input(g("a"));
  writer.input(g("ab"));
  await answer("done");
  await answer("lost");
  assert.deepEqual(writer.stranded, { sure: false, text: "b" });
});

test("of a long text only the parts without an answer are offered again", async () => {
  const text = "0123456789".repeat(150);
  writer.input(g(text));
  assert.equal(sent.length, 5);
  await answer("done");
  await answer("done");
  await answer("lost");
  assert.deepEqual(writer.stranded, { sure: false, text: text.slice(600) });
  sent = [];
  writer.send();
  assert.equal(sent.map((step) => ("type" in step ? step.type : "")).join(""), text.slice(600));
});

test("lines that arrived are not offered again though they were typed with the rest", async () => {
  writer.input(g("one\ntwo\nthree"));
  for (let i = 0; i < 3; i++) await answer("done");
  await answer("lost");
  assert.deepEqual(writer.stranded, { sure: false, text: "\nthree" });
});

test("what was stopped behind a refused text comes back in order", async () => {
  writer.input(g("p"));
  writer.input(g("př"));
  writer.input(g("přes"));
  writer.input(g("přes\n"));
  writer.input(g("a"));
  await answer("done");
  for (let i = 0; i < 4; i++) await answer("refused");
  assert.deepEqual(writer.stranded, { sure: true, text: "řes\na" });
});
