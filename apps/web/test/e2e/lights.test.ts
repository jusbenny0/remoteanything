import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";

for (const engine of ["chromium", "firefox"] as const) {
  describe(`lights in ${engine}`, () => {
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
    const light = (name: string) => phone.page.getByRole("switch", { name, exact: true });
    const slider = (name: string) => phone.page.getByRole("slider", { name: `Desk lamp, ${name}` });
    const sent = () =>
      phone.agent.log.flatMap((request) => {
        if (request.type !== "lights.set") return [];
        const { type: _, id: __, ...change } = request as typeof request & { id: number };
        return [change];
      });
    /** A finger that moves over the whole slider. */
    const slide = (name: string, to: number, steps: number) =>
      slider(name).evaluate(
        async (input: HTMLInputElement, { to, steps }) => {
          for (let i = 1; i <= steps; i++) {
            input.value = String((to * i) / steps);
            input.dispatchEvent(new Event("input", { bubbles: true }));
            await new Promise((resolve) => setTimeout(resolve, 4));
          }
          input.dispatchEvent(new Event("change", { bubbles: true }));
        },
        { to, steps },
      );

    test("a light is switched, and one without power cannot be", async () => {
      await phone.pair("#own/lights");
      await light("Desk lamp").click();
      await phone.asked(() => sent().length === 1, "the light goes off");
      await light("Hall").click();
      await phone.asked(() => sent().length === 2, "the other goes on");
      assert.deepEqual(sent(), [{ light: "l1", on: false }, { light: "l2", on: true }]);
      assert.equal(await light("Desk lamp").isChecked(), false);
      assert.equal(await light("Hall").isChecked(), true);
      assert.equal(await light("Bedroom").isDisabled(), true);
      await phone.page.getByText("Not available").waitFor();
      // The one that can only be switched has nothing to open.
      assert.equal(await phone.page.locator(".list-main[aria-expanded]").count(), 1);
    });

    test("a slider sends few changes, and the last one", async () => {
      await phone.pair("#own/lights");
      await button("Desk lamp").click();
      phone.agent.lag = 30;
      await slide("Brightness", 1, 150);
      const last = () => (sent().at(-1) as { level?: number } | undefined)?.level;
      await phone.asked(() => last() === 1, "the last place");
      assert.ok(sent().length >= 2 && sent().length <= 12, `${sent().length} changes`);
      await phone.page.waitForTimeout(800);
      assert.equal(await slider("Brightness").getAttribute("aria-valuetext"), "100\u00a0%");
    });

    test("white and colour replace each other", async () => {
      await phone.pair("#own/lights");
      await button("Desk lamp").click();
      assert.equal(await slider("Temperature").getAttribute("aria-valuetext"), "warm, 30\u00a0%");
      assert.equal(await slider("Colour").getAttribute("aria-valuetext"), "not used");
      await slider("Colour").press("End");
      await phone.asked(() => sent().length === 1, "the colour");
      assert.deepEqual(sent(), [{ light: "l1", color: { hue: 360, saturation: 1 } }]);
      await phone.page.locator("[aria-valuetext=red]").waitFor();
      assert.equal(await slider("Temperature").getAttribute("aria-valuetext"), "not used");
      await slider("Temperature").press("End");
      await phone.page.locator("[aria-valuetext^='cold']").waitFor();
      await phone.page.locator("[aria-valuetext='not used']").waitFor();
    });

    test("a light that has just lost its power is only not available", async () => {
      await phone.pair("#own/lights");
      await light("Hall").waitFor();
      const { computer } = phone.agent.world;
      computer.lights = computer.lights.map((known) => ({ ...known, available: false }));
      await light("Desk lamp").click();
      await phone.page.getByText("Desk lamp: Not available").waitFor();
      assert.equal(await light("Desk lamp").isDisabled(), true);
    });

    test("a refusal shows what the light really does", async () => {
      await phone.pair("#own/lights");
      await light("Hall").waitFor();
      phone.agent.refuses.set("lights.set", "failed");
      await light("Hall").click();
      await phone.page.locator("[role=switch][aria-label=Hall]:not(:checked)").waitFor();
      assert.equal(await light("Hall").isChecked(), false);
    });

    test("a light is a quick action", async () => {
      await phone.pair("#actions");
      await button("Add").click();
      await button("Lights").click();
      await button("Hall: on").click();
      await button(/^Hall: on/).click();
      await phone.asked(() => sent().length === 1, "the light goes on");
      assert.deepEqual(sent(), [{ light: "l2", on: true }]);
      await button(/^Change/).click();
      await button("Remove from quick actions").waitFor();
      // A link would need a remote that somebody approved.
      assert.equal(await button("Link and QR code").count(), 0);
    });

    test("only who has lights and may use them sees them", async () => {
      phone.agent.permissions = phone.agent.permissions.filter((name) => name !== "lights");
      await phone.pair("#remotes");
      await phone.row("Sound").waitFor();
      assert.equal(await phone.row("Lights").count(), 0);
      await phone.page.goto(`${phone.address}/#own/lights`);
      await phone.page.getByText("ractl allow ID lights").waitFor();
    });
  });
}
