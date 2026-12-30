import assert from "node:assert/strict";
import test from "node:test";
import { percent, sizeOf, span } from "../../src/tools/units.ts";

test("sizes are short", () => {
  assert.deepEqual([0, 999, 1_000, 1_830_000, 48_120_000, 6.2e9].map(sizeOf), ["0\u00a0B", "999\u00a0B", "1\u00a0kB", "1.8\u00a0MB", "48\u00a0MB", "6.2\u00a0GB"]);
});

test("spans never say nothing", () => {
  assert.deepEqual([0, 61, 3_600, 5_400].map(span), ["1\u00a0min", "1\u00a0min", "1\u00a0h", "1\u00a0h 30\u00a0min"]);
  assert.equal(percent(0.226), "23\u00a0%");
});
