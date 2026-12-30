import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { launch, Phone } from "./phone.ts";
import { leave, SCREENS, show } from "./screens.ts";

/** Runs in the page: what somebody could not hear, hit or read. */
function complaints(): string[] {
  const found: string[] = [];
  const top = [...document.querySelectorAll("dialog[open]")].at(-1) ?? document.body;
  const seen = (node: Element) => node.checkVisibility({ visibilityProperty: true, opacityProperty: true });
  const say = (node: Element, what: string) =>
    found.push(`${what}: ${node.tagName.toLowerCase()}.${node.className} "${(node.textContent ?? "").trim().slice(0, 30)}"`);

  for (const node of top.querySelectorAll("button, a[href], input, select, textarea, [role=application]")) {
    if (!seen(node)) continue;
    const labels = "labels" in node ? [...((node as HTMLInputElement).labels ?? [])] : [];
    const name = node.getAttribute("aria-label") || labels.map((l) => l.textContent).join("") || node.textContent;
    if (!name?.trim()) say(node, "no name");
    const { width, height } = node.getBoundingClientRect();
    // The row around a slider and a switch belongs to them.
    if (node.matches("button, a, select") && (height < 40 || width < 28)) say(node, `only ${Math.round(width)}×${Math.round(height)}`);
  }

  const colour = (text: string) => (text.match(/[\d.]+/g) ?? []).map(Number);
  const light = ([r = 0, g = 0, b = 0]: number[]) => {
    const [x, y, z] = [r, g, b].map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
    return 0.2126 * x! + 0.7152 * y! + 0.0722 * z!;
  };
  const texts = document.createTreeWalker(top, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const node = texts.currentNode.parentElement!;
    if (!texts.currentNode.textContent!.trim() || !seen(node) || node.closest(":disabled, option, script, noscript, datalist")) continue;
    let behind: Element | null = node;
    while (behind && (colour(getComputedStyle(behind).backgroundColor)[3] ?? 1) === 0) behind = behind.parentElement;
    const [a, b] = [colour(getComputedStyle(node).color), colour(getComputedStyle(behind ?? document.body).backgroundColor)].map(light);
    const ratio = (Math.max(a!, b!) + 0.05) / (Math.min(a!, b!) + 0.05);
    if (ratio < 4.5) say(node, `contrast ${ratio.toFixed(1)}`);
    const range = document.createRange();
    range.selectNodeContents(texts.currentNode);
    const box = range.getBoundingClientRect();
    if ((box.right > innerWidth + 1 || box.left < 0) && !node.closest(".menu-drawer")) say(node, "beside the page");
    if (node.scrollWidth > node.clientWidth + 2 && getComputedStyle(node).display !== "inline") say(node, "cut off");
  }
  if (document.documentElement.scrollWidth > innerWidth) found.push("the page is wider than the screen");
  return found;
}

const VIEWS = [
  { name: "light", options: { colorScheme: "light" }, size: null },
  { name: "dark and Czech", options: { colorScheme: "dark", locale: "cs-CZ" }, size: null },
  { name: "with text twice as large", options: { locale: "cs-CZ", viewport: { width: 360, height: 800 } }, size: "200%" },
  { name: "on a small phone", options: { locale: "cs-CZ", viewport: { width: 360, height: 800 } }, size: null },
  { name: "on its side", options: { locale: "cs-CZ", viewport: { width: 800, height: 360 } }, size: null },
  { name: "on a tablet", options: { viewport: { width: 820, height: 1180 } }, size: null },
  { name: "on a computer", options: { viewport: { width: 1440, height: 900 }, hasTouch: false, isMobile: false }, size: null },
] as const;

describe("everybody can use it", { concurrency: 3 }, () => {
  let browser: Browser;
  before(async () => {
    browser = await launch("chromium");
  });
  after(() => browser.close());

  for (const { name, options, size } of VIEWS) {
    test(name, async (context) => {
      const phone = await Phone.open(browser, options);
      context.after(() => phone.close());
      if (size) {
        await phone.page.addInitScript((size) => {
          addEventListener("DOMContentLoaded", () => (document.documentElement.style.fontSize = size));
        }, size);
      }
      await phone.pair();
      const all: string[] = [];
      for (const screen of Object.keys(SCREENS)) {
        // Nobody points with a computer.
        if (screen === "mouse-air" && name === "on a computer") continue;
        await show(phone, screen);
        all.push(...(await phone.page.evaluate(complaints)).map((text) => `${screen}: ${text}`));
        await leave(phone, screen);
      }
      assert.deepEqual([...new Set(all)], []);
    });
  }

  test("nothing slides for those who do not want it", async () => {
    const phone = await Phone.open(browser, { reducedMotion: "reduce" });
    await phone.pair();
    await phone.page.locator(".menu-button").click();
    const moving = await phone.page.evaluate(() =>
      document
        .getAnimations()
        .filter((animation) => (animation.effect as KeyframeEffect).getKeyframes().some((frame) => frame.transform || frame.translate))
        .length,
    );
    await phone.close();
    assert.equal(moving, 0);
  });
});
