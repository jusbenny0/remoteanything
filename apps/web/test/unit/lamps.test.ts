import assert from "node:assert/strict";
import { test } from "node:test";
import type { Light } from "../../src/protocol/messages.ts";
import { isSame, kept, merged, together } from "../../src/tools/lamps.ts";
import { colourAt, hexOf, inkOn, nameOfHue, placeOf, whiteOf } from "../../src/tools/shades.ts";

test("changes that wait become one", () => {
  const color = { hue: 120, saturation: 1 };
  assert.deepEqual(merged(undefined, { level: 0.5 }), { level: 0.5 });
  assert.deepEqual(merged({ level: 0.5 }, { color }), { level: 0.5, color });
  assert.deepEqual(merged({ level: 0.5, color }, { temperature: 1 }), { level: 0.5, temperature: 1 });
  assert.deepEqual(merged({ temperature: 1 }, { color }), { color });
  assert.deepEqual(merged({ level: 0.5, color }, { on: false }), { on: false });
});

test("a light that was to go off goes on with the next change", () => {
  assert.deepEqual(merged({ on: false }, { on: true }), { on: true });
  assert.deepEqual(merged({ on: false }, { level: 1 }), { level: 1 });
  assert.deepEqual(merged({ on: true }, { level: 1 }), { level: 1, on: true });
});

const lamp = (more: Partial<Light>): Light => ({ id: "a", name: "Lamp", available: true, on: true, ...more });

test("a light that is off keeps how it shone", () => {
  const known = lamp({ level: 0.4, color: { hue: 10, saturation: 1 } });
  assert.deepEqual(kept(lamp({ on: false }), known), { ...known, on: false, temperature: undefined });
  const told = lamp({ on: false, level: 0.9, temperature: 1 });
  assert.deepEqual(kept(told, known), told);
  assert.deepEqual(kept(lamp({}), known), lamp({}));
});

test("the same state is the same, however it was told", () => {
  const color = { hue: 10, saturation: 1 };
  assert.ok(isSame(lamp({ level: 0.4, color }), { ...lamp({ level: 0.4, color: { ...color } }), temperature: null } as unknown as Light));
  assert.ok(!isSame(lamp({ color }), lamp({ color: { ...color, hue: 11 } })));
  assert.ok(!isSame(lamp({ color }), lamp({ temperature: 0 })));
  assert.ok(!isSame(lamp({ on: false }), lamp({})));
});

test("several lights look like those that are on", () => {
  const all = [
    lamp({ level: 0.2, has_level: true, temperature: 1 }),
    lamp({ level: 0.6, has_level: true }),
    lamp({ on: false, level: 1, has_level: true, has_color: true }),
    lamp({ available: false, on: true, has_temperature: true }),
  ];
  const one = together(all, "All");
  assert.equal(one.level, 0.4);
  assert.equal(one.temperature, 1);
  assert.deepEqual([one.on, one.available, one.has_level, one.has_color, one.has_temperature], [true, true, true, true, false]);
  assert.equal(together(all.slice(3), "All").available, false);
});

test("the wheel has red on the right, yellow below and white in the middle", () => {
  assert.deepEqual(colourAt(1, 0), { hue: 0, saturation: 1 });
  assert.deepEqual(colourAt(0, 0.5), { hue: 49, saturation: 0.25 });
  assert.deepEqual(colourAt(-3, 0), { hue: 143, saturation: 1 });
  assert.equal(colourAt(0, 0).saturation, 0);
  assert.equal(colourAt(1, -0.001).hue, 0);
  for (const colour of [{ hue: 0, saturation: 1 }, { hue: 225, saturation: 0.8 }, { hue: 359, saturation: 0.1 }]) {
    const { right, down } = placeOf(colour);
    assert.deepEqual(colourAt(right, down), colour);
  }
});

test("shades can be told apart and read", () => {
  assert.equal(hexOf({ hue: 200, saturation: 0 }), "#ffffff");
  assert.equal(hexOf({ hue: 0, saturation: 1 }), "#ff2626");
  assert.notEqual(whiteOf(0), whiteOf(1));
  assert.equal(whiteOf(2), whiteOf(1));
  assert.equal(inkOn("#ffffff"), "#101114");
  assert.equal(inkOn("#2626ff"), "#ffffff");
  assert.equal(nameOfHue(359, ["red", "orange", "yellow", "green", "cyan", "blue", "violet", "pink"]), "red");
});
