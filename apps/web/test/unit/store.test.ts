import assert from "node:assert/strict";
import { test } from "node:test";
import { ticket } from "../../src/link/ticket.ts";
import { DeviceKey } from "../../src/protocol/handshake.ts";
import { createKey, isUndecided } from "../../src/link/store.ts";

test("only addresses that the computer gave out are used", () => {
  Object.assign(globalThis, { location: new URL("https://desk.example:9797/#media") });
  assert.equal(ticket("/t/abc"), "/t/abc");
  assert.equal(ticket("https://desk.example:9797/t/abc?after=1"), "/t/abc?after=1");
  for (const other of [null, "", "/other", "/t/../other", "//elsewhere.example/t/a", "https://elsewhere.example/t/a", "data:image/png,x"]) {
    assert.equal(ticket(other), null, String(other));
  }
});

test("a browser that cannot store the key at once still gets one", { timeout: 2_000 }, async () => {
  const database = {
    close() {},
    transaction: () => ({
      objectStore: () => ({
        put() {
          throw new DOMException("no", "DataCloneError");
        },
      }),
    }),
  };
  Object.assign(globalThis, {
    indexedDB: {
      open() {
        const opening = { result: database, onsuccess: () => {} };
        queueMicrotask(() => opening.onsuccess());
        return opening;
      },
    },
  });
  const key = await createKey();
  assert.equal(key.isGuarded, false);
  const computer = { name: "a", serverId: "b", fingerprint: new Uint8Array(32), key };
  assert.equal(isUndecided(computer), true);
  assert.equal(isUndecided({ ...computer, keep: false }), false);
  assert.equal(isUndecided({ ...computer, key: await DeviceKey.create() }), false);
});
