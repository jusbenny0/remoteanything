import assert from "node:assert/strict";
import test from "node:test";
import { percent, sizeOf, span } from "../../src/tools/units.ts";

test("sizes are short", () => {
  assert.deepEqual([0, 999, 1_000, 1_830_000, 48_120_000, 6.2e9].map(sizeOf), ["0 B", "999 B", "1 kB", "1.8 MB", "48 MB", "6.2 GB"]);
});

test("spans never say nothing", () => {
  assert.deepEqual([0, 61, 3_600, 5_400].map(span), ["1 min", "1 min", "1 h", "1 h 30 min"]);
  assert.equal(percent(0.226), "23 %");
});
