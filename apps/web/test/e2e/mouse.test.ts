import assert from "node:assert/strict";
import { after, afterEach, before, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import type { Engine } from "./phone.ts";
import { launch, Phone } from "./phone.ts";

/** Ways in which a page loses sight of the fingers. They run in the page. */
const LEAVING = {
  hidden: () => {
    Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
  },
  "not in front": () => void window.dispatchEvent(new Event("blur")),
};

for (const engine of ["chromium", "firefox"] satisfies Engine[]) {
  describe(engine, () => {
    let browser: Browser;
    let phone: Phone;

    before(async () => {
      browser = await launch(engine);
    });
    after(() => browser.close());
    afterEach(async () => {
      await phone.close();
      assert.deepEqual(phone.problems, []);
    });

    test("pairs from the code, forgets the secret, and is connected after a reload", async () => {
      phone = await Phone.open(browser);
      await phone.pair();
      assert.equal(new URL(phone.page.url()).hash, "#remotes");
      await phone.row("Mouse").click();
      assert.equal(new URL(phone.page.url()).hash, "#mouse");
      await phone.page.reload();
      await phone.page.getByRole("application", { name: "Touchpad" }).tap();
      await phone.asked((log) => log.some((r) => r.type === "pointer.button"), "a click");
    });

    test("a code opened in a page that is already here pairs, and its secret leaves the address", async () => {
      phone = await Phone.open(browser);
      await phone.pair();
      const before = phone.agent.devices.size;
      const invitation = phone.agent.invite();
      await phone.page.evaluate((to) => void (location.hash = to), invitation);
      for (let i = 0; i < 100 && phone.agent.devices.size === before; i++) await phone.page.waitForTimeout(30);
      assert.equal(phone.agent.devices.size, before + 1);
      await phone.page.locator(".stage").waitFor();
      assert.equal(new URL(phone.page.url()).hash, "#remotes");
    });

    test("says what went wrong and pairs by digits", async () => {
      phone = await Phone.open(browser);
      await phone.page.goto(phone.address);
      await phone.page.getByRole("button", { name: "Continue with digits" }).click();
      await phone.page.getByRole("alert").getByText("The computer is not waiting for a phone.").waitFor();
      let type!: (digits: string) => void;
      phone.agent.inviteByCode(new Promise((resolve) => (type = resolve)));
      await phone.page.getByRole("button", { name: "Continue with digits" }).click();
      type((await phone.page.locator(".pair-code").innerText()).replace(" ", ""));
      await phone.page.locator(".stage").waitFor();
    });

    test("the menu opens, leads to the settings, and Back returns", async () => {
      phone = await Phone.open(browser);
      await phone.pair();
      const { page } = phone;
      await page.getByRole("button", { name: "Menu" }).click();
      await page.getByRole("button", { name: "Settings" }).click();
      await page.locator("dialog[open]").waitFor({ state: "detached" });
      await page.getByRole("heading", { name: "Settings" }).waitFor();
      await page.getByRole("radio", { name: "Čeština" }).check();
      await page.getByRole("heading", { name: "Nastavení" }).waitFor();
      await page.goBack();
      await page.getByRole("heading", { name: "Ovladače" }).waitFor();
      await page.getByRole("button", { name: "Nabídka" }).click();
      await page.locator(".menu-drawer[open]").waitFor();
      await page.goBack();
      await page.locator("dialog[open]").waitFor({ state: "detached" });
      await page.getByRole("heading", { name: "Ovladače" }).waitFor();
    });

    test("buttons of a mouse and a row for media are there for those who want them", async () => {
      phone = await Phone.open(browser);
      await phone.pair("#mouse");
      const { page, agent } = phone;
      const button = (name: string) => page.getByRole("button", { name, exact: true });
      await button("Next").click();
      await phone.asked((log) => log.some((r) => r.type === "media.control" && r.command === "next"), "the next song");
      await button("Volume up").click();
      await phone.asked(() => agent.world.volume.level > 0.41, "the volume");
      await button("Media").click();
      await button("Next").waitFor({ state: "detached" });
      assert.equal(await button("Left").count(), 0);
      await page.goto(`${phone.address}/#settings`);
      await page.getByRole("switch", { name: "Mouse buttons" }).check();
      await page.goto(`${phone.address}/#mouse`);
      await button("Right").click();
      await phone.asked((log) => log.some((r) => r.type === "pointer.button" && r.button === "right"), "the click");
      await page.reload();
      await button("Left").waitFor();
      assert.equal(await button("Next").count(), 0);
    });

    test("what the fingers can do is told once, and again behind the question mark", async () => {
      phone = await Phone.open(browser);
      const { page } = phone;
      await page.addInitScript(() => {
        if (sessionStorage.getItem("began")) return;
        sessionStorage.setItem("began", "true");
        localStorage.removeItem("knowsGestures");
      });
      await phone.pair("#mouse");
      const help = page.getByRole("dialog", { name: "Help" });
      await help.getByText("Tap with two fingers").waitFor();
      assert.equal(await help.locator("li").count(), 6);
      await page.goBack();
      await help.waitFor({ state: "detached" });
      await page.getByRole("application", { name: "Touchpad" }).tap();
      await phone.asked((log) => log.some((r) => r.type === "pointer.button"), "a click");
      await page.reload();
      await page.getByRole("application", { name: "Touchpad" }).waitFor();
      await page.waitForTimeout(300);
      assert.equal(await help.count(), 0);
      await page.getByRole("button", { name: "Help" }).click();
      await help.getByText("Right button").waitFor();
      await help.getByRole("button", { name: "Close" }).click();
      await help.waitFor({ state: "detached" });
    });

    test("only screens with something hidden have a question mark", async () => {
      phone = await Phone.open(browser);
      await phone.pair();
      const { page } = phone;
      for (const [place, title, lines] of [
        ["keyboard", "Keyboard", 4],
        ["own/screen", "Screen", 5],
        ["actions", "Quick actions", 3],
        ["edit", "Editing", 2],
        ["media", "Media", 0],
        ["settings", "Settings", 0],
        ["own/sound", "Sound", 0],
      ] as const) {
        await page.goto(`${phone.address}/#${place}`);
        await page.locator(".bar-title", { hasText: title }).waitFor();
        const button = page.getByRole("button", { name: "Help" });
        assert.equal(await button.count(), lines ? 1 : 0, place);
        if (!lines) continue;
        await button.click();
        await page.locator(".help li").nth(lines - 1).waitFor();
        assert.equal(await page.locator(".help li").count(), lines, place);
        await page.keyboard.press("Escape");
        await page.locator(".help").waitFor({ state: "detached" });
        if (place === "keyboard") await page.locator(".writing textarea:focus").waitFor();
      }
    });

    test("comes back when the computer does", async () => {
      phone = await Phone.open(browser);
      await phone.pair("#mouse");
      const port = Number(new URL(phone.address).port);
      await phone.agent.stop();
      await phone.page.getByText("studio does not answer").waitFor();
      await phone.agent.listen(port);
      await phone.page.getByText("studio does not answer").waitFor({ state: "detached" });
      await phone.page.getByRole("application").tap();
      await phone.asked((log) => log.some((r) => r.type === "pointer.button"), "a click");
    });

    if (engine === "chromium") {
      test("fingers move, click, scroll and drag", async () => {
        phone = await Phone.open(browser);
        await phone.pair("#mouse");
        const { agent } = phone;
        await phone.touch("touchStart", [100, 300]);
        for (let i = 1; i <= 10; i++) await phone.touch("touchMove", [100 + i * 10, 300]);
        await phone.touch("touchEnd");
        await phone.asked(() => agent.world.pointer.x > 100, "movement");
        assert.ok(Math.abs(agent.world.pointer.y) < 1);

        agent.log.length = 0;
        await phone.touch("touchStart", [100, 300], [180, 300]);
        await phone.touch("touchEnd");
        await phone.asked((log) => log.length === 1, "one click");
        assert.deepEqual(agent.log, [{ type: "pointer.button", button: "right", action: "click" }]);

        agent.log.length = 0;
        await phone.touch("touchStart", [100, 400], [180, 400]);
        for (let i = 1; i <= 10; i++) await phone.touch("touchMove", [100, 400 - i * 12], [180, 400 - i * 12]);
        await phone.touch("touchEnd");
        await phone.asked((log) => log.length > 3, "scrolling");
        assert.ok(agent.log.every((r) => r.type === "pointer.scroll" && (r.dy ?? 0) > 0));
      });

      test("the left button held by one finger drags with another", async () => {
        phone = await Phone.open(browser);
        await phone.prefer({ clickButtons: true });
        await phone.pair("#mouse");
        const button = (await phone.page.getByRole("button", { name: "Left" }).boundingBox())!;
        const left: [number, number] = [button.x + 40, button.y + 40];
        await phone.touch("touchStart", left);
        await phone.touch("touchStart", left, [200, 300]);
        for (let i = 1; i <= 5; i++) await phone.touch("touchMove", left, [200, 300 + i * 10]);
        await phone.touch("touchEnd");
        await phone.asked((log) => log.at(-1)?.type === "pointer.button", "the release");
        const kinds = phone.agent.log.map((r) => (r.type === "pointer.button" ? r.action : r.type));
        assert.equal(kinds[0], "down");
        assert.equal(kinds.at(-1), "up");
        assert.ok(kinds.slice(1, -1).every((kind) => kind === "pointer.move") && kinds.length > 4);
      });

      for (const [how, leave] of Object.entries(LEAVING)) {
        test(`everything held is let go when the page is ${how}`, async () => {
          phone = await Phone.open(browser);
          await phone.pair("#mouse");
          await phone.touch("touchStart", [100, 300]);
          await phone.asked((log) => log.some((r) => "action" in r && r.action === "down"), "a hold");
          await phone.page.evaluate(leave);
          await phone.asked((log) => JSON.stringify(log.at(-1)).includes('"up"'), "a release");
          await phone.touch("touchMove", [150, 300]);
          await phone.page.waitForTimeout(100);
          assert.equal(phone.agent.log.at(-1)?.type, "pointer.button");
          assert.deepEqual(phone.agent.world.heldAtEnd, []);
        });
      }
    }
  });
}
