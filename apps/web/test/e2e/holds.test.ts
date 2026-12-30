import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";

/** Whatever goes on under a finger ends with the finger, the screen and the connection. */
describe("what is held ends", () => {
  let browser: Browser;
  let phone: Phone;
  before(async () => {
    browser = await launch("chromium");
  });
  after(() => browser.close());
  beforeEach(async () => {
    phone = await Phone.open(browser);
    await phone.prefer({ clickButtons: true });
  });
  afterEach(async () => {
    await phone.close();
    assert.deepEqual(phone.problems, []);
  });

  const at = async (name: string): Promise<[number, number]> => {
    const box = (await phone.page.getByRole("button", { name, exact: true }).boundingBox())!;
    return [box.x + box.width / 2, box.y + box.height / 2];
  };
  const show = (route: string) =>
    phone.page.evaluate((to) => {
      history.replaceState(null, "", `#${to}`);
      dispatchEvent(new PopStateEvent("popstate"));
    }, route);
  const wait = (ms: number) => phone.page.waitForTimeout(ms);
  const events = () =>
    phone.agent.log.map((r) => ("action" in r ? `${"key" in r ? r.key : "button" in r ? r.button : ""} ${r.action}` : r.type));
  /** Nothing more comes for a while. */
  const quiet = async () => {
    await wait(100);
    const before = phone.agent.log.length;
    await wait(500);
    assert.equal(phone.agent.log.length, before, events().slice(-6).join(", "));
  };
  const reconnect = async () => {
    phone.agent.disconnect();
    await wait(1_200);
  };

  test("two fingers on a repeating key", async () => {
    await phone.pair("#keyboard");
    const [x, y] = await at("Del");
    await phone.touch("touchStart", [x - 8, y]);
    await phone.touch("touchStart", [x - 8, y], [x + 8, y]);
    await wait(80);
    await phone.touch("touchEnd");
    await quiet();
    assert.deepEqual(events(), ["delete click"]);
  });

  test("a button held for long stays held", async () => {
    phone.agent.patience = 2_000;
    await phone.pair("#mouse");
    await phone.touch("touchStart", await at("Left"));
    await wait(3_500);
    assert.deepEqual(events(), ["left down"]);
    await phone.touch("touchEnd");
    await wait(100);
    assert.deepEqual(events(), ["left down", "left up"]);
    await quiet();
  });

  test("a cancelled touch does not count as a tap on Ctrl", async () => {
    await phone.pair("#keyboard");
    await phone.touch("touchStart", await at("Ctrl"));
    await phone.touch("touchCancel");
    await phone.page.keyboard.type("w");
    await phone.asked(() => phone.agent.world.typed === "w", "a letter");
    assert.ok(!phone.agent.log.some((r) => r.type === "key.combo"));
  });

  for (const [place, name, what] of [
    ["mouse", "Left", "left"],
    ["keyboard", "Esc", "esc"],
    ["remote/game", "Left", "left"],
  ] as const) {
    test(`${name} on ${place}, when the screen goes away`, async () => {
      await phone.pair(`#${place}`);
      await phone.page.getByRole("button", { name, exact: true }).waitFor();
      await phone.touch("touchStart", await at(name));
      await phone.asked(() => events().includes(`${what} down`), "down");
      await show("media");
      await phone.asked(() => events().includes(`${what} up`), "up");
      await quiet();
      assert.deepEqual(events().filter((event) => event.startsWith(what)), [`${what} down`, `${what} up`]);
    });
  }

  test("a repeating key, when the connection is lost", async () => {
    await phone.pair("#keyboard");
    await phone.touch("touchStart", await at("Del"));
    await wait(600);
    await reconnect();
    phone.agent.log.length = 0;
    await quiet();
    assert.deepEqual(events(), []);
  });

  test("a repeating button of a remote, when the connection is lost", async () => {
    await phone.pair("#remote/video");
    await phone.page.getByRole("button", { name: "Back 10 s" }).waitFor();
    await phone.touch("touchStart", await at("Back 10 s"));
    await wait(600);
    await reconnect();
    phone.agent.log.length = 0;
    await quiet();
    assert.ok(!events().includes("remotes.run"));
  });

  test("a finger that has not become a drag yet, when the connection is lost", async () => {
    await phone.pair("#mouse");
    await phone.touch("touchStart", [150, 300]);
    await wait(50);
    await reconnect();
    await quiet();
    assert.deepEqual(events(), []);
  });

  test("quick taps on a repeating button are as many commands", async () => {
    await phone.pair("#remote/video");
    await phone.page.getByRole("button", { name: "Back 10 s" }).waitFor();
    const point = await at("Back 10 s");
    for (let i = 0; i < 3; i++) {
      await phone.touch("touchStart", point);
      await phone.touch("touchEnd");
    }
    await phone.touch("touchStart", point);
    await wait(700);
    await phone.touch("touchEnd");
    await quiet();
    const count = events().filter((event) => event === "remotes.run").length;
    assert.ok(count >= 5 && count <= 7, String(count));
  });

  test("a button takes the first touch after a movement", async () => {
    await phone.pair("#mouse");
    await phone.touch("touchStart", [150, 300]);
    for (let i = 1; i <= 8; i++) await phone.touch("touchMove", [150 + i * 8, 300]);
    await phone.touch("touchEnd");
    await phone.touch("touchStart", await at("Keyboard"));
    await phone.touch("touchEnd");
    await phone.page.getByRole("textbox").waitFor({ timeout: 1_000 });
  });
});
