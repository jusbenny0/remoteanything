import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { counterpoint, dominant, highlight } from "../../src/media/tint.ts";
import { colourOf } from "../../src/remotes/paint.ts";
import type { Colour } from "../../src/state/colours.ts";
import { blend, COLOURS } from "../../src/state/colours.ts";
import { launch, Phone } from "./phone.ts";

const rgb = (colour: string) => `rgb(${[1, 3, 5].map((at) => Number.parseInt(colour.slice(at, at + 2), 16)).join(", ")})`;

for (const engine of ["chromium", "firefox"] as const) {
  describe(`colours in ${engine}`, () => {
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
    const painted = (selector: string) =>
      phone.page.locator(selector).first().evaluate((node) => getComputedStyle(node).backgroundColor);
    const go = async (place: string) => {
      await phone.page.goto(`${phone.address}/#${place}`);
      await phone.page.waitForTimeout(100);
    };

    for (const theme of ["light", "dark"] as const) {
      test(`a remote keeps its colour inside when it is ${theme}`, async () => {
        await phone.prefer({ theme });
        await phone.pair();
        const kind = theme === "dark" ? "pale" : "deep";
        const of = (place: Parameters<typeof colourOf>[0]) => COLOURS[colourOf(place)!][kind];
        await go("remote/slides");
        await phone.page.locator(".control.main").waitFor();
        assert.equal(await painted(".control.main"), rgb(of("remote/slides")));
        const ground = theme === "dark" ? "#0f1012" : "#f1f1f4";
        const head = blend(of("remote/slides"), ground, 0.14);
        assert.equal(await painted(".bar"), rgb(head));
        assert.equal(await phone.page.locator('meta[name="theme-color"]').getAttribute("content"), head);
        await go("media");
        // With a picture, what is touched takes its colour from the same picture as the ground does.
        // The picture is read only once it is loaded; before that the canvas holds nothing.
        await phone.page.waitForFunction(() => {
          const image = document.querySelector<HTMLImageElement>(".now-picture img");
          return !!image && image.complete && image.naturalWidth > 0;
        });
        const pixels = await phone.page.locator(".now-picture img").evaluate((image: HTMLImageElement) => {
          const context = Object.assign(document.createElement("canvas"), { width: 16, height: 16 }).getContext("2d", { willReadFrequently: true })!;
          context.drawImage(image, 0, 0, 16, 16);
          return [...context.getImageData(0, 0, 16, 16).data];
        });
        const fromPicture = highlight(counterpoint(pixels), dominant(pixels), theme === "dark").fill;
        await phone.page.waitForFunction(
          (colour) => getComputedStyle(document.querySelector(".transport .main")!).backgroundColor === colour,
          fromPicture.replace(/ /g, ", "),
        );
        // Without one it stays the colour of media.
        delete phone.agent.world.players[0]!.art_url;
        await phone.page.reload();
        await phone.page.locator(".transport .main").waitFor();
        assert.equal(await painted(".transport .main"), rgb(of("media")));
        await go("own/power");
        assert.notEqual(await painted(".control.harm"), await painted(".tiles .control"));
        await go("remotes");
        assert.equal(await painted(".bar"), rgb(ground));
      });
    }

    test("the colour of the application is chosen, kept, and leaves remotes alone", async () => {
      await phone.pair("#settings");
      const { page } = phone;
      const accent = () => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--accent").trim());
      const deep = (name: Colour) => COLOURS[name].deep;
      const choice = page.getByRole("radiogroup", { name: "Colour" });
      assert.equal(await choice.getByRole("radio").count(), 6);
      assert.equal(await choice.getByRole("radio", { checked: true }).getAttribute("aria-label"), "Blue");
      assert.equal(await accent(), deep("blue"));
      await choice.getByRole("radio", { name: "Violet" }).check();
      assert.equal(await accent(), deep("violet"));
      // Not only the colour tells which one it is.
      assert.equal(await choice.locator(".icon").count(), 1);
      await page.reload();
      await choice.waitFor();
      assert.equal(await accent(), deep("violet"));
      await go("remote/slides");
      assert.equal(await accent(), deep(colourOf("remote/slides")!));
      await page.getByRole("button", { name: "Back" }).click();
      await page.getByRole("searchbox").waitFor();
      assert.equal(await accent(), deep("violet"));
    });

    test("the frame of the keyboard is seen on a chosen button too", async () => {
      await phone.pair("#own/tasks");
      const { page } = phone;
      const chosen = page.locator('.joined .control[aria-pressed="true"]').first();
      await chosen.waitFor();
      await page.keyboard.press("Tab");
      await chosen.focus();
      const [outline, background] = await chosen.evaluate((node) => {
        const { outlineColor, backgroundColor } = getComputedStyle(node);
        return [outlineColor, backgroundColor];
      });
      assert.equal(outline, "rgb(255, 255, 255)");
      assert.notEqual(outline, background);
    });

    test("the main button is paler while the computer works on it", async () => {
      await phone.pair("#remote/slides");
      const main = phone.page.locator(".control.main");
      await main.waitFor();
      const before = await painted(".control.main");
      let go = () => {};
      phone.agent.hold = new Promise((resolve) => (go = resolve));
      await main.click();
      await phone.page.locator('.control.main[aria-busy="true"]').waitFor();
      assert.notEqual(await painted(".control.main"), before);
      go();
      await phone.page.locator('.control.main[aria-busy="false"]').waitFor();
      assert.equal(await painted(".control.main"), before);
    });

    test("every colour is large enough for a finger", async () => {
      await phone.pair("#settings");
      const { page } = phone;
      for (const width of [320, 360, 412]) {
        await page.setViewportSize({ width, height: 800 });
        const boxes = await page.locator(".swatches input").evaluateAll((all) =>
          all.map((node) => {
            const { left, right, top, bottom } = node.getBoundingClientRect();
            return { left, right, top, bottom };
          }),
        );
        for (const [i, a] of boxes.entries()) {
          assert.ok(a.right - a.left >= 48 && a.bottom - a.top >= 48 && a.left >= 0 && a.right <= width, `${width}: ${JSON.stringify(a)}`);
          const over = boxes.slice(i + 1).find((b) => a.left < b.right - 0.1 && b.left < a.right - 0.1 && a.top < b.bottom - 0.1 && b.top < a.bottom - 0.1);
          assert.equal(over, undefined, `${width}`);
        }
      }
    });

    test("a colour that nobody knows is blue", async () => {
      await phone.prefer({ colour: "plaid" });
      await phone.pair("#settings");
      assert.equal(await phone.page.evaluate(() => document.documentElement.style.getPropertyValue("--accent")), COLOURS.blue.deep);
    });

    test("the icon is there in every size that is promised", async () => {
      await phone.page.goto(phone.address);
      await phone.page.locator(".pair-icon").waitFor();
      const wrong = await phone.page.evaluate(async () => {
        const { icons } = (await (await fetch("app.webmanifest")).json()) as { icons: { src: string; sizes: string; purpose?: string }[] };
        const linked = [...document.querySelectorAll<HTMLLinkElement>('link[rel*="icon"]')].map(({ href }) => ({ src: href, sizes: "any" }));
        const wrong: string[] = [];
        if (!["maskable", "monochrome"].every((purpose) => icons.some((icon) => icon.purpose === purpose))) wrong.push("purpose");
        for (const { src, sizes } of [...icons, ...linked]) {
          const image = new Image();
          image.src = src;
          await image.decode().catch(() => wrong.push(src));
          if (sizes !== "any" && `${image.naturalWidth}x${image.naturalHeight}` !== sizes) wrong.push(`${src} ${image.naturalWidth}`);
        }
        return wrong;
      });
      assert.deepEqual(wrong, []);
    });
  });
}
