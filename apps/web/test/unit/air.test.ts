import assert from "node:assert/strict";
import { test } from "node:test";

// The module looks at the browser when it is loaded.
Object.assign(globalThis, { matchMedia: () => ({ matches: false }) });
const { pointing } = await import("../../src/pointer/air.ts");

const near = (found: [number, number], wanted: [number, number]) =>
  assert.ok(Math.hypot(found[0] - wanted[0], found[1] - wanted[1]) < 1e-6, `${found} is not ${wanted}`);

test("a flat phone points with its upper edge", () => {
  const flat = { gravity: [0, 0, 9.8], angle: 0 } as const;
  // Turned to the left, against the clock seen from above.
  near(pointing({ ...flat, rate: [0, 0, 30] }), [-30, 0]);
  near(pointing({ ...flat, rate: [30, 0, 0] }), [0, -30]);
});

test("an upright phone turns around its long side", () => {
  near(pointing({ gravity: [0, 9.8, 0], angle: 0, rate: [0, -20, 0] }), [20, 0]);
});

test("on its side the page is turned as well", () => {
  // The top of the phone points to the left, its bottom is what was right.
  near(pointing({ gravity: [0, 0, 9.8], angle: 90, rate: [0, -15, 0] }), [0, -15]);
});

test("a hand that trembles moves nothing", () => {
  near(pointing({ gravity: [0, 0, 9.8], angle: 0, rate: [0.4, 0, -0.5] }), [0, 0]);
  near(pointing({ gravity: [0, 0, 0], angle: 0, rate: [40, 40, 40] }), [0, 0]);
});
