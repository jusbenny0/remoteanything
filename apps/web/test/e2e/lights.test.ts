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
    const slider = (name: string, of = "Desk lamp") => phone.page.getByRole("slider", { name: `${of}, ${name}` });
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

    /** The computer has only this one. */
    const only = (more: object = {}) => {
      const { computer } = phone.agent.world;
      computer.lights = [{ ...computer.lights[0]!, ...more }];
    };
    const swatches = () => phone.page.locator(".lamp-ready button");
    const thumb = () => phone.page.locator(".lamp-thumb");
    /** A finger from one place of something to another, both from 0 to 1. */
    const drag = async (what: string, from: [number, number], to: [number, number], steps = 20) => {
      const { x, y, width, height } = (await phone.page.locator(what).boundingBox())!;
      const { mouse } = phone.page;
      await mouse.move(x + from[0] * width, y + from[1] * height);
      await mouse.down();
      await mouse.move(x + to[0] * width, y + to[1] * height, { steps });
      return () => mouse.up();
    };

    test("one light is there at once, and a touch switches it", async () => {
      only();
      await phone.pair("#own/lights");
      await phone.page.getByRole("heading", { name: "Desk lamp" }).waitFor();
      assert.equal(await phone.page.locator(".lamp-tiles").count(), 0);
      assert.match(await light("Desk lamp").innerText(), /60\u00a0%/);
      await light("Desk lamp").click();
      await phone.asked(() => sent().length === 1, "the light goes off");
      assert.equal(await light("Desk lamp").innerText(), "Off");
      // The keyboard does the same, and the light comes back as it was.
      await light("Desk lamp").press("Space");
      await phone.asked(() => sent().length === 2, "the light goes on");
      assert.deepEqual(sent(), [{ light: "l1", on: false }, { light: "l1", on: true }]);
      assert.match(await light("Desk lamp").innerText(), /60\u00a0%/);
    });

    test("a finger on the column changes the brightness and does not switch", async () => {
      only();
      await phone.pair("#own/lights");
      await light("Desk lamp").waitFor();
      const up = await drag(".lamp-level", [0.5, 0.5], [0.5, 0.25]);
      await phone.asked(() => sent().length > 0, "a change before the finger is up");
      await up();
      const last = () => (sent().at(-1) as { level?: number }).level;
      await phone.asked(() => Math.abs(last()! - 0.85) < 0.02, "a quarter more");
      await phone.page.waitForTimeout(300);
      assert.ok(sent().every((change) => !("on" in change)));
      assert.equal(await light("Desk lamp").isChecked(), true);
    });

    test("what others do waits until the finger is up", async () => {
      only();
      await phone.pair("#own/lights");
      await light("Desk lamp").waitFor();
      const up = await drag(".lamp-level", [0.5, 0.5], [0.5, 0.25]);
      const shown = await slider("Brightness").inputValue();
      await phone.page.waitForTimeout(400);
      only({ level: 0.1 });
      await phone.page.waitForTimeout(5_500);
      assert.equal(await slider("Brightness").inputValue(), shown);
      await up();
      await phone.page.getByText("10\u00a0%").first().waitFor();
    });

    test("several lights are changed together or alone", async () => {
      await phone.pair("#own/lights");
      await button(/^Hall/).waitFor();
      assert.deepEqual(await phone.page.locator(".lamp-tiles small").allInnerTexts(), ["60\u00a0%", "Off", "Not available"]);
      await light("All lights").click();
      await phone.asked(() => sent().length === 1, "what is on goes off");
      await light("All lights").click();
      await phone.asked(() => sent().length === 3, "both go on");
      const [first, ...both] = sent();
      assert.deepEqual(first, { light: "l1", on: false });
      // Each light has a pace of its own, so either may be the first.
      assert.deepEqual(new Set(both.map((change) => JSON.stringify(change))), new Set(['{"light":"l1","on":true}', '{"light":"l2","on":true}']));
      await button(/^Hall/).click();
      await phone.page.getByRole("heading", { name: "Hall" }).waitFor();
      // It can only be switched.
      assert.equal(await phone.page.locator(".lamp-more, .lamp input, .lamp-ready").count(), 0);
      await light("Hall").click();
      await phone.asked(() => sent().length === 4, "one goes off");
      assert.deepEqual(sent().at(-1), { light: "l2", on: false });
      await button("Back").click();
      await button(/^Bedroom/).click();
      assert.equal(await light("Bedroom").isDisabled(), true);
      await phone.page.getByText("Not available").first().waitFor();
    });

    test("a slider sends few changes, and the last one", async () => {
      only();
      await phone.pair("#own/lights");
      await slider("Brightness").waitFor();
      phone.agent.lag = 30;
      await slide("Brightness", 1, 150);
      const last = () => (sent().at(-1) as { level?: number } | undefined)?.level;
      await phone.asked(() => last() === 1, "the last place");
      assert.ok(sent().length >= 2 && sent().length <= 12, `${sent().length} changes`);
      await phone.page.waitForTimeout(800);
      assert.equal(await slider("Brightness").getAttribute("aria-valuetext"), "100\u00a0%");
    });

    test("a ready white is one touch", async () => {
      only({ on: false });
      await phone.pair("#own/lights");
      await swatches().last().click();
      await phone.asked(() => sent().length === 1, "the coldest white");
      assert.deepEqual(sent(), [{ light: "l1", temperature: 1 }]);
      assert.equal(await swatches().count(), 6);
      assert.equal(await swatches().last().getAttribute("aria-pressed"), "true");
    });

    test("a colour is seen on the light at once, and can be taken back", async () => {
      only();
      await phone.pair("#own/lights");
      await button("Light colour").click();
      await phone.page.getByRole("radio", { name: "Colour", exact: true }).check();
      assert.equal(await thumb().count(), 0);
      const up = await drag(".lamp-wheel", [0.5, 0.5], [0.5, 0.95]);
      const last = () => (sent().at(-1) as { color?: { hue: number; saturation: number } } | undefined)?.color;
      await phone.asked(() => last()?.hue === 49 && last()!.saturation > 0.75, "yellow at the bottom");
      await up();
      await thumb().waitFor();
      await button("Cancel").click();
      await phone.asked(() => (sent().at(-1) as { temperature?: number }).temperature === 0.3, "the white from before");
      assert.equal(phone.agent.world.computer.lights[0]!.level, 0.6);
      assert.equal(await phone.page.locator("dialog[open]").count(), 0);
    });

    test("a light that was off is off again after a colour is taken back", async () => {
      only({ on: false });
      await phone.pair("#own/lights");
      await button("Light colour").click();
      await slider("Temperature").press("End");
      await phone.asked(() => sent().length === 1, "cold white");
      await button("Cancel").click();
      await phone.asked(() => (sent().at(-1) as { on?: boolean }).on === false, "off");
      assert.equal(phone.agent.world.computer.lights[0]!.temperature, 0.3);
    });

    test("a colour that was chosen stays, with the keyboard too", async () => {
      only();
      await phone.pair("#own/lights");
      await button("Light colour").click();
      await phone.page.getByRole("radio", { name: "Colour", exact: true }).check();
      await slider("Hue").press("End");
      await phone.asked(() => sent().length === 1, "a colour");
      await phone.page.waitForTimeout(300);
      await slider("Saturation").press("Home");
      await phone.asked(() => sent().length === 2, "no colour");
      await button("Done").click();
      await phone.page.waitForTimeout(300);
      assert.deepEqual(sent(), [{ light: "l1", color: { hue: 359, saturation: 1 } }, { light: "l1", color: { hue: 359, saturation: 0 } }]);
    });

    /** One that shines white and one that is off but tells its colour. */
    const pair = (first: object = {}) => {
      const { computer } = phone.agent.world;
      const lamp = computer.lights[0]!;
      computer.lights = [
        { ...lamp, ...first },
        { ...lamp, id: "l2", name: "Hall", on: false, temperature: undefined, color: { hue: 200, saturation: 1 } },
      ];
    };

    test("taking a colour back leaves alone what nobody changed", async () => {
      pair();
      await phone.pair("#own/lights");
      await button("Light colour").click();
      await slider("Temperature", "All lights").press("End");
      await phone.asked(() => sent().length === 1, "cold white");
      // The computer is asked again meanwhile, and tells the same in new words.
      await phone.page.waitForTimeout(5_500);
      await button("Cancel").click();
      await phone.asked(() => sent().length === 2, "the white from before");
      await phone.page.waitForTimeout(500);
      assert.deepEqual(sent(), [{ light: "l1", temperature: 1 }, { light: "l1", temperature: 0.3, level: 0.6 }]);
    });

    test("a colour that is opened again is taken back to what was there then", async () => {
      only();
      await phone.pair("#own/lights");
      await button("Light colour").click();
      await slider("Temperature").press("Home");
      await phone.asked(() => sent().length === 1, "warm white");
      await phone.page.goBack();
      await swatches().last().click();
      await phone.asked(() => sent().length === 2, "cold white");
      await phone.page.goForward();
      await slider("Temperature").press("Home");
      await phone.asked(() => sent().length === 3, "warm white again");
      await button("Cancel").click();
      await phone.asked(() => sent().length === 4, "cold white again");
      assert.equal((sent().at(-1) as { temperature?: number }).temperature, 1);
    });

    test("a white goes to the light that has one, although only another is on", async () => {
      pair({ has_temperature: false, has_color: false, temperature: undefined });
      await phone.pair("#own/lights");
      await swatches().last().click();
      await phone.asked(() => sent().length === 1, "the white");
      assert.deepEqual(sent(), [{ light: "l2", temperature: 1 }]);
    });

    test("what is refused moves back only when the finger is up", async () => {
      only();
      await phone.pair("#own/lights");
      await light("Desk lamp").waitFor();
      phone.agent.refuses.set("lights.set", "failed");
      const up = await drag(".lamp-level", [0.5, 0.5], [0.5, 0.25]);
      const shown = await slider("Brightness").inputValue();
      for (let time = 0; time < 10; time++) {
        await phone.page.waitForTimeout(50);
        assert.equal(await slider("Brightness").inputValue(), shown);
      }
      await up();
      await phone.page.waitForFunction(() => document.querySelector<HTMLInputElement>(".lamp-level input")!.value === "0.6");
    });

    test("the second finger still holds the light", async (context) => {
      if (engine === "firefox") return context.skip("touches are sent through Chromium");
      only();
      await phone.pair("#own/lights");
      await light("Desk lamp").waitFor();
      const { x, y, width, height } = (await phone.page.locator(".lamp-level").boundingBox())!;
      const [one, other]: [number, number][] = [[x + width * 0.3, y + height * 0.5], [x + width * 0.7, y + height * 0.5]];
      await phone.touch("touchStart", one!, other!);
      await phone.touch("touchEnd", one!);
      only({ level: 0.1 });
      await phone.page.waitForTimeout(5_500);
      assert.equal(await slider("Brightness").inputValue(), "0.6");
      await phone.touch("touchEnd");
      await phone.page.getByText("10\u00a0%").first().waitFor();
    });

    test("a light that has just lost its power is only not available", async () => {
      only();
      await phone.pair("#own/lights");
      await light("Desk lamp").waitFor();
      only({ available: false });
      await light("Desk lamp").click();
      await phone.page.getByText("Desk lamp: Not available").waitFor();
      assert.equal(await light("Desk lamp").isDisabled(), true);
    });

    test("a refusal shows what the light really does", async () => {
      only();
      await phone.pair("#own/lights");
      await light("Desk lamp").waitFor();
      phone.agent.refuses.set("lights.set", "failed");
      phone.agent.lag = 500;
      await light("Desk lamp").click();
      await phone.page.getByRole("switch", { name: "Desk lamp", checked: false }).waitFor();
      await phone.page.getByRole("switch", { name: "Desk lamp", checked: true }).waitFor();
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
