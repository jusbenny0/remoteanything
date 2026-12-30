import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";

const about = (value: number, wanted: number) => assert.ok(Math.abs(value - wanted) < 0.02, `${value} is not ${wanted}`);

for (const engine of ["chromium", "firefox"] as const) {
  describe(`screen in ${engine}`, () => {
    let browser: Browser;
    let phone: Phone;
    before(async () => {
      browser = await launch(engine);
    });
    after(() => browser.close());
    beforeEach(async () => {
      phone = await Phone.open(browser);
    });
    afterEach(async () => {
      await phone.close();
      assert.deepEqual(phone.problems.filter((text) => !text.includes("404")), []);
    });
    const button = (name: string) => phone.page.getByRole("button", { name, exact: true });
    const computer = () => phone.agent.world.computer;
    const canvas = () => phone.page.locator(".screen-view canvas");
    /** A place of the picture on the page. */
    const on = async (x: number, y: number): Promise<[number, number]> => {
      const box = (await canvas().boundingBox())!;
      return [box.x + x * box.width, box.y + y * box.height];
    };
    const did = () =>
      phone.agent.log.flatMap((r) =>
        r.type === "pointer.button" ? [`${r.button} ${r.action}`] : r.type === "pointer.move_to" ? ["to"] : [],
      );

    test("it is shown, changed to another monitor and ended", async () => {
      await phone.pair("#own/screen");
      await canvas().waitFor();
      assert.equal(computer().screen?.monitor, "m1");
      await button("Laptop").click();
      await phone.asked(() => computer().screen?.monitor === "m2", "the other one");
      await button("Back").click();
      await phone.asked(() => computer().screen === null, "the end");
    });

    test("a quick change does not stop the picture that was chosen last", async () => {
      await phone.pair("#own/screen");
      await canvas().waitFor();
      phone.agent.delay = 150;
      await button("Laptop").click();
      await button("Desk").click();
      await button("Laptop").click();
      await phone.page.waitForTimeout(1_500);
      assert.equal(computer().screen?.monitor, "m2");
      assert.equal(await phone.page.getByText("The picture was stopped").count(), 0);
    });

    test("stopped on the computer it says so, after an interruption it goes on", async () => {
      await phone.pair("#own/screen");
      await canvas().waitFor();
      computer().screen = null;
      await button("Start again").click();
      await phone.asked(() => computer().screen !== null, "a new picture");
      await phone.page.getByText("The picture was stopped").waitFor({ state: "detached" });
      phone.agent.disconnect();
      await phone.asked((log) => log.filter((r) => r.type === "screen.start").length === 3, "one more");
      await canvas().waitFor();
      assert.equal(await phone.page.getByText("The picture was stopped").count(), 0);
    });

    test("a real mouse does there what it does here", async () => {
      await phone.pair("#own/screen");
      await canvas().waitFor();
      const [x, y] = await on(0.25, 0.75);
      await phone.page.mouse.move(x, y);
      await phone.page.mouse.click(x, y, { button: "right" });
      await phone.asked(() => did().at(-1) === "right up", "the click");
      about(computer().pointer.x, 0.25);
      about(computer().pointer.y, 0.75);
    });

    test("writing goes on with the screen in sight", async () => {
      await phone.pair("#own/screen");
      await canvas().waitFor();
      await phone.page.locator(".tool-foot").getByRole("button", { name: "Keyboard" }).click();
      await phone.page.keyboard.type("ahoj");
      await phone.asked(() => phone.agent.world.typed === "ahoj", "the text");
      assert.ok(await canvas().isVisible());
      await button("Close").click();
      await button("Laptop").waitFor();
      assert.equal(phone.agent.log.filter((r) => r.type === "screen.start").length, 1);
    });

    test("help that is gone does not take the next touch", async () => {
      await phone.pair("#own/screen");
      await canvas().waitFor();
      await button("Help").click();
      await phone.page.locator(".help").waitFor();
      const isOpen = await phone.page.evaluate(
        () =>
          new Promise<boolean>((resolve) => {
            // Tells right after the page changed, before anything else can happen.
            new MutationObserver((_, watching) => {
              if (document.querySelector(".help")) return;
              watching.disconnect();
              resolve(document.querySelector("dialog[open]") !== null);
            }).observe(document.body, { childList: true, subtree: true });
            history.back();
          }),
      );
      assert.equal(isOpen, false);
    });

    test("a moving picture goes on while the keyboard opens and closes", async () => {
      await phone.pair("#own/screen");
      await canvas().waitFor();
      const moving = setInterval(() => computer().frame++, 15);
      for (let time = 0; time < 12; time++) {
        await phone.page.locator(".tool-foot").getByRole("button", { name: "Keyboard" }).click();
        await button("Close").click();
      }
      clearInterval(moving);
      await canvas().waitFor();
      assert.equal(phone.agent.log.filter((r) => r.type === "screen.start").length, 1);
    });

    if (engine === "firefox") return;

    test("fingers click, drag, scroll and bring closer", async () => {
      await phone.pair("#own/screen");
      await canvas().waitFor();
      const spot = await on(0.2, 0.3);
      await phone.touch("touchStart", spot);
      await phone.touch("touchEnd");
      await phone.asked(() => did().join() === "to,left click", "the tap");
      about(computer().pointer.x, 0.2);
      about(computer().pointer.y, 0.3);

      phone.agent.log.length = 0;
      await phone.touch("touchStart", spot);
      await phone.page.waitForTimeout(450);
      await phone.touch("touchMove", await on(0.6, 0.6));
      await phone.touch("touchEnd");
      await phone.asked(() => did().join() === "to,left down,to,left up", "the drag");
      about(computer().pointer.x, 0.6);

      phone.agent.log.length = 0;
      const [x, y] = spot;
      await phone.touch("touchStart", spot);
      for (let way = 10; way <= 60; way += 10) await phone.touch("touchMove", [x, y - way]);
      await phone.touch("touchEnd");
      await phone.asked((log) => log.some((r) => r.type === "pointer.scroll" && r.dy! > 0), "the page");
      assert.deepEqual(did(), ["to"]);

      phone.agent.log.length = 0;
      const before = (await canvas().boundingBox())!.width;
      const [mx, my] = await on(0.5, 0.5);
      const help = async (line: string) => {
        await button("Help").click();
        await phone.page.locator(".help li", { hasText: line }).waitFor();
        await phone.page.goBack();
        await phone.page.locator(".help").waitFor({ state: "detached" });
      };
      await help("Drag Scroll");
      await phone.touch("touchStart", [mx - 20, my], [mx + 20, my]);
      for (let way = 30; way <= 100; way += 10) await phone.touch("touchMove", [mx - way, my], [mx + way, my]);
      await phone.touch("touchEnd");
      assert.ok((await canvas().boundingBox())!.width > before * 2);
      await help("Drag Move the picture");
      await help("Drag two fingers Scroll");
      await phone.touch("touchStart", [mx, my]);
      await phone.touch("touchEnd");
      await phone.asked(() => did().join() === "to,left click", "a tap on the closer picture");
      about(computer().pointer.x, 0.5);
    });

    test("without exact places it is a touchpad", async () => {
      phone.agent.features = phone.agent.features.filter((name) => name !== "point");
      await phone.pair("#own/screen");
      await canvas().waitFor();
      const [x, y] = await on(0.5, 0.5);
      await phone.touch("touchStart", [x, y]);
      await phone.touch("touchMove", [x + 40, y]);
      await phone.touch("touchEnd");
      await phone.asked((log) => log.some((r) => r.type === "pointer.move" && r.dx! > 0), "a movement");
      assert.deepEqual(did(), []);
    });
  });
}
