import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import type { Update } from "../../src/protocol/messages.ts";
import { launch, Phone } from "./phone.ts";

const OLD = "0.2.0";
const NEW = "0.3.0";

for (const engine of ["chromium", "firefox"] as const) {
  describe(`updating the computer in ${engine}`, { concurrency: 1 }, () => {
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
    const say = (more: Partial<Update>) => {
      phone.agent.world.update = { version: OLD, possible: true, ...more };
    };
    const offer = { available: { version: NEW } };
    const button = (name: string) => phone.page.getByRole("button", { name, exact: true });
    const shown = (text: string | RegExp) => phone.page.getByText(text, { exact: true }).first().waitFor();
    const count = (text: string | RegExp) => phone.page.getByText(text).count();
    /** The computer is away until the function that this returns is called. */
    const restart = async () => {
      await phone.agent.stop();
      return () => phone.agent.listen(Number(new URL(phone.address).port));
    };
    const installs = () => phone.agent.log.filter(({ type }) => type === "update.install").length;
    /** Is gone as soon as the page is loaded again. */
    const mark = () => phone.page.evaluate(() => void Object.assign(globalThis, { before: true }));
    const isMarked = () => phone.page.evaluate(() => "before" in globalThis);

    test("nothing is said without a newer version, only which one runs", async () => {
      say({});
      await phone.pair("#remotes");
      await phone.row("Mouse").waitFor();
      await phone.page.waitForTimeout(200);
      assert.equal(await count(/version/i), 0);
      await phone.page.goto(`${phone.address}/#settings`);
      await shown(OLD);
      assert.equal(await button("Update").count(), 0);
      // It stands after what can be set.
      assert.ok(await phone.page.locator(".group").last().evaluate((group) => group.matches(".version")));
    });

    test("an agent that does not look for versions gets no word about them", async () => {
      phone.agent.features = phone.agent.features.filter((feature) => feature !== "update");
      say(offer);
      await phone.pair("#remotes");
      await phone.row("Mouse").waitFor();
      await phone.page.goto(`${phone.address}/#settings`);
      await shown("Pointer speed");
      await phone.page.waitForTimeout(200);
      assert.equal(await count(/version/i), 0);
    });

    test("one press updates the computer, which comes back with a new page", async () => {
      say(offer);
      await phone.pair("#remotes");
      const { page, agent } = phone;
      await button(`New version ${NEW}`).click();
      await mark();
      await button("Update").click();
      await shown("Downloading…");
      assert.equal(await button("Update").count(), 0);
      const comeBack = await restart();
      await shown("Installing…");
      // Long enough that the computer would be called unreachable.
      await page.locator(".bar-status").getByText("Updating…").waitFor();
      assert.equal(await count(/does not answer/), 0);
      await page.goto(`${phone.address}/#remotes`);
      await page.locator(".home-computer").getByText("Updating…").waitFor();
      assert.equal(await count("Not connected"), 0);
      await page.goto(`${phone.address}/#settings`);
      assert.ok(await isMarked());
      say({ version: NEW });
      agent.addition = ";globalThis.served='new'";
      await comeBack();
      await page.waitForFunction(() => "served" in globalThis, null, { timeout: 15_000 });
      assert.equal(await isMarked(), false);
      await shown(`Updated to ${NEW}`);
      await shown(NEW);
      assert.equal(await button("Update").count(), 0);
      assert.equal(installs(), 1);
    });

    test("somebody else updates it, and what is being written stays", async () => {
      say(offer);
      await phone.pair("#keyboard");
      const { page } = phone;
      await page.locator(".writing textarea").fill("half a sen");
      await mark();
      const comeBack = await restart();
      say({ version: NEW });
      await comeBack();
      await page.waitForFunction(() => document.querySelector(".writing textarea") !== null);
      await phone.asked(() => phone.agent.world.update.version === NEW, "the new one");
      await page.waitForTimeout(3_000);
      assert.ok(await isMarked());
      await button("Back").click();
      await page.waitForFunction(() => !("before" in globalThis));
      await phone.row("Mouse").waitFor();
    });

    for (const [where, field, open] of [
      ["the search", ".home-search input", async () => {}],
      ["a computer that is being added", ".fields input", () => button("Add").click()],
    ] as const) {
      test(`the page waits for ${where}`, async () => {
        say(offer);
        await phone.pair(where === "the search" ? "#remotes" : "#computers");
        await open();
        const { page } = phone;
        const input = page.locator(field).first();
        await input.fill("half a na");
        await mark();
        say({ version: NEW });
        phone.agent.disconnect();
        await page.waitForTimeout(1_500);
        assert.ok(await isMarked());
        // The text is there without the focus, then the focus without a text.
        await input.blur();
        await page.waitForTimeout(700);
        assert.equal(await input.inputValue(), "half a na");
        await input.fill("");
        await page.waitForTimeout(700);
        assert.ok(await isMarked());
        await input.blur();
        await page.waitForFunction(() => !("before" in globalThis));
        await shown(`Updated to ${NEW}`);
      });
    }

    test("a short gap does not turn installing back into downloading", async () => {
      say(offer);
      await phone.pair("#settings");
      await button("Update").click();
      await shown("Downloading…");
      phone.agent.disconnect();
      await shown("Installing…");
      await phone.page.waitForTimeout(2_000);
      await shown("Installing…");
      assert.equal(await count("Downloading…"), 0);
    });

    for (const [message, line] of [
      ["cannot look for the new version: the signature of the release is not right", "The signature of the new version is not right. Nothing was changed."],
      ["the download failed: timeout", "The download failed."],
    ] as const) {
      test(`it tells when it fails: ${line}`, async () => {
        say(offer);
        await phone.pair("#settings");
        await button("Update").click();
        await shown("Downloading…");
        say({ ...offer, failed: { message, at: 1, version: NEW } });
        await shown(line);
        await shown(OLD);
        // The older agent repeats the last failure when the next update begins.
        await button("Try again").click();
        await shown("Downloading…");
        assert.equal(await count(line), 0);
        say({ ...offer, installing: true, failed: { message, at: 1, version: NEW } });
        await phone.page.waitForTimeout(1_800);
        assert.equal(await count(line), 0);
        await shown("Downloading…");
        assert.equal(installs(), 2);
      });
    }

    test("a new version that does not work gives way to the old one", async () => {
      say(offer);
      await phone.pair("#settings");
      await mark();
      await button("Update").click();
      await shown("Downloading…");
      const comeBack = await restart();
      await shown("Installing…");
      say(offer);
      await comeBack();
      // The reason comes a little later, and until then nothing is claimed.
      await phone.page.waitForTimeout(3_000);
      await shown("Installing…");
      assert.equal(await count(/interrupted/), 0);
      say({ ...offer, failed: { message: "the version from before runs again: version 0.3.0 does not start", at: 1, version: NEW } });
      await shown("The new version did not work. The old one is back.");
      await button("Try again").waitFor();
      assert.ok(await isMarked());
    });

    test("an update that ended without a word was interrupted", async () => {
      await phone.page.clock.install();
      say(offer);
      await phone.pair("#settings");
      await button("Update").click();
      await shown("Downloading…");
      phone.agent.disconnect();
      say(offer);
      await shown(/interrupted/).catch(() => {});
      for (let i = 0; i < 40 && !(await count(/interrupted/)); i++) {
        await phone.page.clock.runFor(1_000);
        await phone.page.waitForTimeout(20);
      }
      await shown("The update was interrupted. Try again.");
      await button("Update").waitFor();
    });

    test("a phone without the permission is told where to get it", async () => {
      say(offer);
      phone.agent.permissions = ["input", "media"];
      await phone.pair("#remotes");
      await button(`New version ${NEW}`).click();
      await shown(/tick “Updating RemoteAnything”/);
      await shown("ractl allow ID update");
      assert.equal(await button("Update").count(), 0);
      assert.equal(installs(), 0);
      // The computer ends the connection when somebody allows it.
      for (const device of phone.agent.devices.values()) device.permissions = ["input", "media", "update"];
      phone.agent.disconnect();
      await button("Update").waitFor();
      assert.equal(await count(/ractl/), 0);
    });

    test("what has to be done at the computer is said", async () => {
      say({ ...offer, possible: false });
      await phone.pair("#settings");
      await shown("Update on the computer");
      assert.equal(await button("Update").count(), 0);
      say({ setup: true });
      phone.agent.disconnect();
      await shown("remoteanything-setup");
    });
  });
}
