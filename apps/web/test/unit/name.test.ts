import assert from "node:assert/strict";
import test from "node:test";
import { deviceName } from "../../src/link/name.ts";

const ANDROID = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";
const model = (model: string) => ({ getHighEntropyValues: async () => ({ model }) });

test("a phone is called by its model when the browser tells it", async () => {
  assert.equal(await deviceName({ userAgent: ANDROID, userAgentData: model("Pixel 8") }), "Pixel 8, Chrome");
  assert.ok((await deviceName({ userAgent: ANDROID, userAgentData: model("x".repeat(200)) })).length <= 64);
});

test("a phone with Android is not called Linux", async () => {
  assert.equal(await deviceName({ userAgent: ANDROID }), "Android, Chrome");
  assert.equal(await deviceName({ userAgent: ANDROID, userAgentData: model("") }), "Android, Chrome");
  const refuses = { getHighEntropyValues: () => Promise.reject(new Error("NotAllowedError")) };
  assert.equal(await deviceName({ userAgent: ANDROID, userAgentData: refuses }), "Android, Chrome");
  assert.equal(await deviceName({ userAgent: "Mozilla/5.0 (Android 15; Mobile; rv:145.0) Gecko/145.0 Firefox/145.0" }), "Android, Firefox");
});

test("a browser that never answers does not hold up connecting", { timeout: 2_000 }, async () => {
  const silent = { getHighEntropyValues: () => new Promise<never>(() => {}) };
  assert.equal(await deviceName({ userAgent: ANDROID, userAgentData: silent }), "Android, Chrome");
});

test("other devices keep their names", async () => {
  assert.equal(await deviceName({ userAgent: LINUX, userAgentData: model("") }), "Linux, Chrome");
  assert.equal(
    await deviceName({ userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 Version/18.1 Mobile/15E148 Safari/604.1" }),
    "iPhone, Safari",
  );
});
