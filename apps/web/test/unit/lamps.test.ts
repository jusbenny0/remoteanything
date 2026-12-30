import assert from "node:assert/strict";
import { test } from "node:test";
import { merged } from "../../src/tools/lamps.ts";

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
