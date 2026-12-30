import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";

/** What the page does with the abilities of the phone, which are imitated. */
describe("the phone itself", () => {
  let browser: Browser;
  let phone: Phone;
  before(async () => {
    browser = await launch("chromium");
  });
  after(() => browser.close());
  beforeEach(async () => {
    phone = await Phone.open(browser, { isMobile: true, permissions: ["accelerometer", "gyroscope"] });
  });
  afterEach(async () => {
    await phone.close();
    assert.deepEqual(phone.problems, []);
  });
  const button = (name: string) => phone.page.getByRole("button", { name, exact: true });
  const turnOn = async (name: string) => {
    await button("Menu").click();
    await button("Settings").click();
    await phone.page.getByRole("switch", { name }).click();
    await phone.page.goBack();
    await phone.page.getByRole("heading", { name: "Remotes" }).waitFor();
  };

  test("the pointer goes where the phone points, only while it is held", async () => {
    await phone.pair();
    await turnOn("Point with the phone");
    await phone.row("Mouse").click();
    const { page, agent } = phone;
    const turn = () =>
      page.evaluate(async () => {
        for (let i = 0; i < 5; i++) {
          const about = { rotationRate: { alpha: -60, beta: 0, gamma: 0 }, accelerationIncludingGravity: { x: 0, y: 0, z: 9.8 } };
          dispatchEvent(new DeviceMotionEvent("devicemotion", about));
          await new Promise((resolve) => setTimeout(resolve, 16));
        }
      });
    await turn();
    assert.equal(agent.world.pointer.x, 0);
    const box = (await button("Hold and point").boundingBox())!;
    await phone.touch("touchStart", [box.x + 20, box.y + 20]);
    await turn();
    await phone.touch("touchEnd");
    await phone.asked(() => agent.world.pointer.x > 20, "to the right");
    const { x, y } = agent.world.pointer;
    assert.equal(y, 0);
    await turn();
    await page.waitForTimeout(100);
    assert.equal(agent.world.pointer.x, x);
  });

  test("spoken words are written behind the others", async () => {
    await phone.page.addInitScript(() => {
      class Fake {
        onresult = (_: unknown) => {};
        onend = () => {};
        start() {
          Object.assign(globalThis, {
            speak: (transcript: string) => this.onresult({ resultIndex: 0, results: [Object.assign([{ transcript }], { isFinal: true })] }),
            silence: () => this.onend(),
          });
        }
        abort() {}
      }
      Object.assign(globalThis, { SpeechRecognition: Fake, webkitSpeechRecognition: Fake });
    });
    await phone.pair("#keyboard");
    const { page, agent } = phone;
    await page.keyboard.type("Hello");
    await button("Speak").click();
    await page.evaluate("speak(' good morning')");
    await phone.asked(() => agent.world.typed === "Hello good morning", "the words");
    await page.evaluate("silence()");
    await page.locator(".voice[aria-pressed=false]").waitFor();
    await page.keyboard.type("!");
    await phone.asked(() => agent.world.typed === "Hello good morning!", "what follows");
  });

  test("what no key can write goes through the clipboard, which stays as it was", async () => {
    await phone.pair("#keyboard");
    const { page, agent } = phone;
    agent.world.unwritable = /[^\u0000-\u024f]/u;
    const { text } = agent.world.computer.clipboard;
    await page.keyboard.insertText("ok 👍🏽");
    await page.keyboard.type(" a");
    await phone.asked(() => agent.world.typed === "ok 👍🏽 a", "a picture");
    await page.keyboard.insertText("Ж");
    await page.waitForTimeout(700);
    await page.keyboard.insertText("Жук");
    await page.keyboard.type("!");
    await phone.asked(() => agent.world.typed === "ok 👍🏽 aЖЖук!", "another alphabet");
    await page.waitForTimeout(500);
    assert.equal(agent.world.computer.clipboard.text, text);
  });

  test("the screen stays on while it is wanted", async () => {
    await phone.page.addInitScript(() => {
      const locks: string[] = [];
      Object.assign(globalThis, { locks });
      navigator.wakeLock.request = async () => {
        locks.push("on");
        return { released: false, release: async () => void locks.push("off") } as unknown as WakeLockSentinel;
      };
    });
    await phone.pair();
    await turnOn("Keep this screen on");
    assert.deepEqual(await phone.page.evaluate("locks"), ["on"]);
    await turnOn("Keep this screen on");
    assert.deepEqual(await phone.page.evaluate("locks"), ["on", "off"]);
  });

  test("it can be put on the home screen", async () => {
    await phone.pair();
    const session = await phone.page.context().newCDPSession(phone.page);
    const { errors, url } = await session.send("Page.getAppManifest");
    assert.match(url, /app\.webmanifest$/);
    assert.deepEqual(errors, []);
    const { installabilityErrors } = await session.send("Page.getInstallabilityErrors");
    assert.deepEqual(installabilityErrors.filter(({ errorId }) => errorId !== "in-incognito"), []);
  });
});
