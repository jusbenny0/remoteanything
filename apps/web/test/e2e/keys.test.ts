import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";

interface FakeApp {
  heard: string[];
  onmessage: ((event: { data: string }) => void) | null;
}

/** The Android app is imitated: it hears what the page wants and passes the buttons on. */
describe("the volume buttons of the phone", () => {
  let browser: Browser;
  let phone: Phone;
  before(async () => {
    browser = await launch("chromium");
  });
  after(() => browser.close());
  beforeEach(async () => {
    phone = await Phone.open(browser, { isMobile: true });
  });
  afterEach(async () => {
    await phone.close();
    assert.deepEqual(phone.problems, []);
  });

  const inApp = () =>
    phone.page.addInitScript(() => {
      const heard: string[] = [];
      const app = { heard, onmessage: null, postMessage: (message: string) => void heard.push(message) };
      Object.assign(globalThis, { remoteAnythingApp: app, remoteAnythingAppHas: ["volume-keys"] });
    });
  const wanted = (wanted: boolean) =>
    phone.page.waitForFunction((wanted) => {
      const { heard } = (globalThis as unknown as { remoteAnythingApp: FakeApp }).remoteAnythingApp;
      return heard.length > 0 && JSON.parse(heard.at(-1)!).wanted === wanted;
    }, wanted);
  const press = (way: number, held = false) =>
    phone.page.evaluate((data) => {
      (globalThis as unknown as { remoteAnythingApp: FakeApp }).remoteAnythingApp.onmessage?.({ data });
    }, JSON.stringify({ type: "volume-key", way, held }));
  const near = (level: number) => () => Math.abs(phone.agent.world.volume.level - level) < 0.001;

  test("change the volume of the computer and show it for a moment", async () => {
    await inApp();
    await phone.pair();
    await wanted(true);
    await press(1);
    await phone.asked(near(0.45), "louder");
    const shown = phone.page.getByRole("status", { name: /^Volume: 45\s%$/ });
    await shown.waitFor();
    await shown.waitFor({ state: "detached" });
    await press(-1);
    await phone.asked(near(0.4), "quieter");
  });

  test("belong to the phone when they are switched off or the computer is away", async () => {
    await inApp();
    await phone.pair("#settings");
    await wanted(true);
    const box = phone.page.getByRole("switch", { name: "Volume buttons control the computer" });
    await box.click();
    await wanted(false);
    await box.click();
    await wanted(true);
    await phone.agent.stop();
    await wanted(false);
  });

  test("belong to the phone when this device may not change the volume", async () => {
    phone.agent.permissions = phone.agent.permissions.filter((name) => name !== "audio");
    await inApp();
    await phone.pair();
    await phone.row("Mouse").waitFor();
    await wanted(false);
  });

  test("are not offered in a browser", async () => {
    await phone.pair("#settings");
    await phone.page.getByRole("switch", { name: "Vibration" }).waitFor();
    assert.equal(await phone.page.getByRole("switch", { name: /Volume buttons/ }).count(), 0);
  });
});
