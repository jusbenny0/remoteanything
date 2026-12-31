import assert from "node:assert/strict";
import { test } from "node:test";
import { comboOf, keyOf } from "../../src/keyboard/keys.ts";
import type { Step } from "../../src/keyboard/typist.ts";
import { GUARD, Typist } from "../../src/keyboard/typist.ts";

/** Follows the values of a field and says what the computer ends up with. */
function follow(...values: string[]): { screen: string; steps: Step[][]; field: string } {
  const typist = new Typist();
  let screen = "before ";
  let field = GUARD;
  const all: Step[][] = [];
  for (const value of values) {
    const { steps, replace } = typist.follow(value);
    all.push(steps);
    field = replace ?? value;
    for (const step of steps) {
      if ("type" in step) screen += step.type;
      else if (step.key === "enter") screen += "\n";
      else screen = [...screen].slice(0, -step.times).join("");
    }
  }
  return { screen, steps: all, field };
}

const g = (text: string) => GUARD + text;

test("letters go out as they come", () => {
  const { steps, screen } = follow(g("p"), g("př"), g("pří"));
  assert.deepEqual(steps, [[{ type: "p" }], [{ type: "ř" }], [{ type: "í" }]]);
  assert.equal(screen, "before pří");
});

test("a correction replaces only what is different", () => {
  const { steps, screen } = follow(g("prilis"), g("příliš "));
  assert.deepEqual(steps[1], [{ key: "backspace", times: 5 }, { type: "říliš " }]);
  assert.equal(screen, "before příliš ");
});

test("a word swiped or dictated comes in one piece, and can be taken back", () => {
  assert.equal(follow(g("Dobrý den"), g("Dobrý den, jak se máte")).screen, "before Dobrý den, jak se máte");
  assert.equal(follow(g("Dobrý den"), g("")).screen, "before ");
});

test("an edit in the middle ends right", () => {
  assert.equal(follow(g("jedna tři"), g("jedna dva tři")).screen, "before jedna dva tři");
});

test("Backspace in an empty field reaches the computer, again and again", () => {
  const { screen, field } = follow("", "", "");
  assert.equal(screen, "befo");
  assert.equal(field, GUARD);
});

test("Backspace at the beginning of a line keeps the text behind it", () => {
  const { steps, field } = follow(g("ab"), "ab");
  assert.deepEqual(steps[1], [{ key: "backspace", times: 1 }]);
  assert.equal(field, g("ab"));
});

test("selecting everything and writing over it is not a Backspace", () => {
  assert.equal(follow(g("staré"), "n", "no", "nové").screen, "before nové");
});

test("a field emptied after everything was replaced can still delete", () => {
  const { screen, field } = follow(g("abc"), "ř", "");
  assert.equal(screen, "before ");
  assert.equal(field, GUARD);
});

test("Enter ends the line, also in the middle of pasted text", () => {
  const { screen, field } = follow(g("a"), g("a\n"), g("b\r\nc"));
  assert.equal(screen, "before a\nb\nc");
  assert.equal(field, g("c"));
});

test("a character of two code units is one key", () => {
  assert.deepEqual(follow(g("a😀"), g("a")).steps[1], [{ key: "backspace", times: 1 }]);
});

test("shortcuts name the key of a character", () => {
  assert.deepEqual(["C", "c", "5", "+", " ", "ř", "😀"].map(keyOf), ["c", "c", "5", "plus", "space", null, null]);
});

test("a real keyboard sends shortcuts and named keys, but not text", () => {
  const event = (key: string, held: Partial<KeyboardEvent> = {}, altGraph = false) =>
    comboOf({ key, getModifierState: () => altGraph, ...held } as unknown as KeyboardEvent);
  assert.equal(event("a"), null);
  assert.equal(event("Backspace"), null);
  assert.equal(event("Unidentified"), null);
  assert.equal(event("ArrowLeft", { shiftKey: true }), "shift+left");
  assert.equal(event("C", { ctrlKey: true, shiftKey: true }), "ctrl+shift+c");
  assert.equal(event("Backspace", { ctrlKey: true }), "ctrl+backspace");
  assert.equal(event("F5"), "f5");
  assert.equal(event("@", { ctrlKey: true, altKey: true }, true), null);
});

test("removing the guard during composition waits for the committed word", () => {
  const typist = new Typist();
  assert.deepEqual(typist.follow("", true), { steps: [], replace: null });
  assert.deepEqual(typist.follow("ř"), { steps: [{ type: "ř" }], replace: g("ř") });
});
