import assert from "node:assert/strict";
import { test } from "node:test";
import { addressOf, macOf } from "../../src/state/computers.ts";

test("an address may be written in any usual way", () => {
  assert.equal(addressOf("192.168.1.5"), "192.168.1.5:9797");
  assert.equal(addressOf(" https://studio.example.ts.net:9797/#mouse "), "studio.example.ts.net:9797");
  assert.equal(addressOf("studio:443"), "studio:443");
  assert.equal(addressOf("[fd00::1]"), "[fd00::1]:9797");
  for (const wrong of ["", "a b", "user@studio", "studio:99999", "javascript:alert(1)"]) assert.equal(addressOf(wrong), null, wrong);
});

test("so may a hardware address", () => {
  for (const written of ["02:00:00:AA:00:01", "02-00-00-aa-00-01", "0200.00aa.0001", "020000aa0001"]) {
    assert.equal(macOf(written), "02:00:00:aa:00:01");
  }
  assert.equal(macOf("02:00:00:aa:00"), null);
});
