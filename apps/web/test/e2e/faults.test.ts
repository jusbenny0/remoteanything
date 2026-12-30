import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";

/** An agent that can do only a part, refuses, or goes away in the middle of a word. */
for (const engine of ["chromium", "firefox"] as const) {
  describe(engine, () => {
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
      assert.deepEqual(phone.problems, []);
    });
    const button = (name: string | RegExp) => phone.page.getByRole("button", { name, exact: true });
    const heading = (name: string) => phone.page.getByRole("heading", { name });

    test("topics that are not reported are asked for", async () => {
      phone.agent.unreported = new Set(["players", "volume"]);
      await phone.pair("#media");
      await heading("Slow Train North").waitFor();
      await phone.page.getByRole("slider", { name: "Volume" }).waitFor();
      phone.agent.world.players[0]!.title = "Something Else";
      await heading("Something Else").waitFor();
    });

    test("without the newer requests for players there is nothing to press in vain", async () => {
      phone.agent.features = ["watch", "windows"];
      await phone.pair("#media");
      await heading("Slow Train North").waitFor();
      assert.equal(await button("Shuffle").count(), 0);
      assert.equal(await phone.page.getByRole("slider", { name: "Position" }).count(), 0);
    });

    test("a refused change is taken back", async () => {
      for (const type of ["media.set", "volume.set", "media.control"] as const) phone.agent.refuses.set(type, "failed");
      await phone.pair("#media");
      const { page } = phone;
      await button("Shuffle").click();
      await page.getByText("It did not work.").waitFor();
      await button("Shuffle").and(page.locator("[aria-pressed=false]")).waitFor();
      await button("Mute, Volume").click();
      await button("Mute, Volume").and(page.locator("[aria-pressed=false]")).waitFor();
      await button("Pause").click();
      await button("Pause").waitFor();
      const volume = page.getByRole("slider", { name: "Volume" });
      await volume.fill("0.9");
      await page.waitForTimeout(1_200);
      assert.equal(await volume.inputValue(), "0.4");
    });

    test("what is written without a connection waits for a decision", async () => {
      await phone.pair("#keyboard");
      const { page, agent } = phone;
      const port = Number(new URL(phone.address).port);
      await page.keyboard.type("pr");
      await phone.asked(() => agent.world.typed === "pr", "the beginning");
      await agent.stop();
      await page.waitForTimeout(100);
      await page.keyboard.type("il");
      await page.getByText("Did not arrive: il").waitFor();
      await agent.listen(port);
      await page.getByRole("button", { name: "Send", exact: true }).and(page.locator(":enabled")).waitFor();
      await page.keyboard.type("is");
      await page.waitForTimeout(300);
      assert.equal(agent.world.typed, "pr");
      await button("Send").click();
      await phone.asked(() => agent.world.typed === "prilis", "the rest");
      await page.keyboard.type("!");
      await phone.asked(() => agent.world.typed === "prilis!", "more");
    });

    test("text that did not arrive waits while the person is elsewhere", async () => {
      await phone.pair("#keyboard");
      const { page, agent } = phone;
      const port = Number(new URL(phone.address).port);
      await agent.stop();
      await page.waitForTimeout(100);
      await page.keyboard.type("ahoj");
      await page.getByText("Did not arrive: ahoj").waitFor();
      await button("Back").click();
      await phone.row("Media").click();
      await button("Back").click();
      await phone.row("Keyboard").click();
      await page.getByText("Did not arrive: ahoj").waitFor();
      await agent.listen(port);
      await page.getByRole("button", { name: "Send", exact: true }).and(page.locator(":enabled")).click();
      await phone.asked(() => agent.world.typed === "ahoj", "the text, once");
      await page.getByText("Did not arrive").waitFor({ state: "detached" });
    });

    test("text without an answer comes back though the pointer was touched meanwhile", async () => {
      await phone.pair("#keyboard");
      const { page, agent } = phone;
      agent.ignores.add("text.type");
      await page.keyboard.type("ahoj");
      await page.locator(".writing-pad").dispatchEvent("pointerdown");
      await agent.stop();
      await page.getByText("May not have arrived: ahoj").waitFor();
      await page.locator(".writing-pad").dispatchEvent("pointerdown");
      await page.waitForTimeout(100);
      await page.getByText("May not have arrived: ahoj").waitFor();
      assert.equal(agent.world.typed, "");
      await button("Discard").click();
      await page.getByText("May not have arrived").waitFor({ state: "detached" });
    });

    test("a key that the browser cannot guard is stored only if the person wants", async () => {
      const { page } = phone;
      await page.addInitScript(() => {
        Object.assign(crypto.subtle, { generateKey: () => Promise.reject(new Error("no")) });
      });
      const pair = () => page.goto(`${phone.address}/?${Math.random()}${phone.agent.invite()}`);
      await pair();
      await button("Only until I close the page").click();
      await page.locator(".stage").waitFor();
      await page.reload();
      await page.getByText("Connect this device").waitFor();
      await pair();
      await button("Remember").click();
      await page.locator(".stage").waitFor();
      await page.waitForTimeout(200);
      await page.reload();
      await page.locator(".stage").waitFor();
    });

    test("a real keyboard can leave the whole keyboard", async () => {
      await phone.pair("#keyboard");
      const { page } = phone;
      await button("Whole keyboard").click();
      await button("Esc").waitFor();
      assert.equal(await button("Ctrl").getAttribute("aria-pressed"), "false");
      await button("Back").focus();
      await page.keyboard.press("Tab");
      assert.notEqual(await page.evaluate(() => document.activeElement?.getAttribute("aria-label")), "Back");
      await page.keyboard.press("Shift+Tab");
      assert.equal(await page.evaluate(() => document.activeElement?.getAttribute("aria-label")), "Back");
      await page.keyboard.press("Enter");
      await page.getByRole("searchbox").waitFor();
      assert.ok(!phone.agent.log.some((r) => r.type === "key.event" || r.type === "key.combo"));
    });
  });
}
