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
    const { width, height, left, right } = node.getBoundingClientRect();
    if ((left < -1 || right > innerWidth + 1) && !node.closest(".menu-drawer")) say(node, "beside the page");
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
    // A word or a number with its unit stays on one line. Names of files may be longer than any line.
    const written = texts.currentNode.textContent!;
    for (const { 0: word, index } of written.matchAll(/[^\s–-]+(\u00a0[^\s]+)*/g)) {
      if (word.length > 16) continue;
      range.setStart(texts.currentNode, index);
      range.setEnd(texts.currentNode, index + word.length);
      if (new Set([...range.getClientRects()].map((line) => Math.round(line.top))).size > 1) say(node, `broken word ${word}`);
    }
    if (node.scrollWidth > node.clientWidth + 2 && getComputedStyle(node).display !== "inline") say(node, "cut off");
  }
  if (document.querySelector("select")) found.push("a list of the system");
  // All of it can be brought into sight, and nothing lies below what stands at the bottom.
  const floor = top === document.body ? Math.min(innerHeight, ...[...document.querySelectorAll(".dock")].map((dock) => dock.getBoundingClientRect()).filter((dock) => dock.top > 0 && dock.width > dock.height).map((dock) => dock.top)) : innerHeight;
  for (const node of top.querySelectorAll("button, input, textarea, li, p, h2")) {
    if (!seen(node) || node.closest(".dock, .menu-fixed, .bar")) continue;
    node.scrollIntoView({ block: "nearest" });
    const { top: from, bottom: to, height } = node.getBoundingClientRect();
    if (height < floor / 2 && (to > floor + 1 || from < -1)) say(node, "out of reach");
  }
  const ends = new Set([...top.querySelectorAll("[role=switch]")].filter(seen).map((box) => Math.round(box.getBoundingClientRect().right)));
  if (ends.size > 1) found.push("switches in more than one column");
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

  test("the title stays whole beside its buttons, also on a narrow screen with large text", async () => {
    const phone = await Phone.open(browser, { locale: "cs-CZ", viewport: { width: 320, height: 800 } });
    await phone.page.addInitScript(() => addEventListener("DOMContentLoaded", () => (document.documentElement.style.fontSize = "200%")));
    await phone.pair("#own/screen");
    // Fonts of other computers are wider.
    for (const spacing of ["0", "0.04em"]) {
      for (const place of ["own/screen", "own/power", "remote/video", "remote/slides"]) {
        await phone.page.goto(`${phone.address}/#${place}`);
        await phone.page.locator(".bar .star").waitFor();
        await phone.page.locator(".bar-title").evaluate((title, spacing) => (title.style.letterSpacing = spacing), spacing);
        const broken = (await phone.page.evaluate(complaints)).filter((text) => text.includes("bar-title"));
        assert.deepEqual(broken, [], `${place} ${spacing}`);
      }
    }
    await phone.close();
  });

  test("on a computer the menu does what the dock does", async () => {
    const phone = await Phone.open(browser, VIEWS.at(-1)!.options);
    await phone.pair("#remotes");
    const { page } = phone;
    const menu = page.locator(".menu-fixed");
    for (const [name, to] of [["Keyboard", "keyboard"], ["Media", "media"], ["Mouse", "mouse"], ["Remotes", "remotes"]] as const) {
      await menu.getByRole("button", { name, exact: true }).click();
      await page.waitForURL(`**/#${to}`);
      assert.equal(await menu.locator("[aria-current=page]").innerText(), name);
      assert.equal(await page.locator(".dock").isVisible(), false);
    }
    const { width } = (await page.locator(".list-page").boundingBox())!;
    assert.ok(width <= 640, `${width}`);
    await phone.close();
  });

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
