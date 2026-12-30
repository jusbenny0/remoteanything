import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { after, before, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import type { Remote } from "../../src/protocol/messages.ts";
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
    // Ten letters beside each other leave no more on the smallest phone.
    const least = innerWidth < 360 && node.matches(".key") ? 24 : 28;
    // The row around a slider and a switch belongs to them.
    if (node.matches("button, a, select") && (height < 40 || width < least)) say(node, `only ${Math.round(width)}×${Math.round(height)}`);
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
    // The browser lets the dots after a shortened name stand out a little.
    const { display, webkitLineClamp } = getComputedStyle(node);
    const over = webkitLineClamp === "none" ? 2 : 6;
    if (node.scrollWidth > node.clientWidth + over && display !== "inline") say(node, "cut off");
  }
  for (const node of top.querySelectorAll(".group, .button, .control")) {
    if (seen(node) && node.scrollHeight > node.clientHeight + 2) say(node, "cut off below");
  }
  for (const field of top.querySelectorAll<HTMLInputElement>("input[placeholder]")) {
    if (!seen(field) || field.value) continue;
    const { font } = getComputedStyle(field, "::placeholder");
    const { paddingLeft, paddingRight } = getComputedStyle(field);
    const pen = document.createElement("canvas").getContext("2d")!;
    pen.font = font;
    const room = field.getBoundingClientRect().width - Number.parseFloat(paddingLeft) - Number.parseFloat(paddingRight);
    if (pen.measureText(field.placeholder).width > room + 1) say(field, `cut off ${field.placeholder}`);
  }
  for (const round of top.querySelectorAll("li > .round")) {
    const line = round.parentElement!.querySelector(".list-main")!;
    if (seen(round) && round.getBoundingClientRect().top >= line.getBoundingClientRect().bottom - 1) say(round, "below its line");
  }
  if (document.querySelector("select")) found.push("a list of the system");
  // All of it can be brought into sight.
  for (const node of top.querySelectorAll("button, input, textarea, li, p, h2")) {
    if (!seen(node) || node.closest(".menu-fixed, .bar")) continue;
    node.scrollIntoView({ block: "nearest" });
    const { top: from, bottom: to, height } = node.getBoundingClientRect();
    if (height < innerHeight / 2 && (to > innerHeight + 1 || from < -1)) say(node, "out of reach");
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
  { name: "on the smallest phone", options: { locale: "cs-CZ", viewport: { width: 320, height: 568 } }, size: null },
  { name: "on the smallest phone with text twice as large", options: { locale: "cs-CZ", viewport: { width: 320, height: 568 } }, size: "200%" },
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

  for (const [name, options, size] of [
    ["", { viewport: { width: 320, height: 568 } }, "100%"],
    [" in the dark, with text twice as large", { viewport: { width: 360, height: 800 }, colorScheme: "dark" }, "200%"],
  ] as const) {
    test(`before there is anything to control, and where it is not allowed${name}`, async (context) => {
      const all: string[] = [];
      const open = async () => {
        const phone = await Phone.open(browser, { locale: "cs-CZ", ...options });
        context.after(() => phone.close());
        await phone.page.addInitScript((size) => {
          addEventListener("DOMContentLoaded", () => (document.documentElement.style.fontSize = size));
        }, size);
        return phone;
      };
      const look = async ({ page }: Phone, what: string, sign: string) => {
        await page.locator(sign).first().waitFor();
        all.push(...(await page.evaluate(complaints)).map((text) => `${what}: ${text}`));
      };
      const phone = await open();
      const { page, agent } = phone;
      await page.goto(phone.address);
      await look(phone, "pairing", ".pair code");
      await page.locator(".pair .button").click();
      await look(phone, "refused", "[role=alert]");
      let decide = (_: boolean) => {};
      agent.accept = () => new Promise((resolve) => (decide = resolve));
      await page.goto(`${phone.address}/?again${agent.invite()}`);
      await look(phone, "comparing", ".pair-code");
      decide(true);
      await page.locator(".stage").waitFor();
      await page.goto(`${phone.address}/#remote/later`);
      await look(phone, "a remote that waits", ".nothing code");
      const own = { format: 1, id: "couch", name: "Couch", rows: [{ controls: [{ type: "touchpad" }] }] } as Remote;
      agent.world.perform({ type: "remotes.save", remote: own });
      await page.goto(`${phone.address}/#remote/couch`);
      await look(phone, "an own remote that waits", ".nothing-keys");
      await page.goto(`${phone.address}/#own/screen`);
      await page.locator(".screen-view canvas").waitFor();
      agent.world.computer.screen = null;
      await look(phone, "a picture that was stopped", ".screen-view .nothing button");
      for (const device of agent.devices.values()) device.permissions = ["input"];
      agent.disconnect();
      await page.goto(`${phone.address}/#own/files`);
      await look(phone, "a tool that is not allowed", ".nothing code");
      await agent.stop();
      await look(phone, "a computer that is away", ".bar-status .link");

      const guarded = await open();
      await guarded.page.addInitScript(() => Object.assign(crypto.subtle, { generateKey: () => Promise.reject(new Error("no")) }));
      await guarded.page.goto(`${guarded.address}/${guarded.agent.invite()}`);
      await look(guarded, "a key to keep", ".pair .main");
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

  test("what a remote is for fits on one line of a small phone", async () => {
    const folder = new URL("../../../../remotes/", import.meta.url);
    const told: string[] = [];
    for (const file of (await readdir(folder)).filter((name) => name.endsWith(".toml"))) {
      const text = await readFile(new URL(file, folder), "utf8");
      const about = /^description = (".*")$/m.exec(text)?.[1];
      if (!about) continue;
      const czech = text.split("\n").find((line) => line.startsWith(`${about} = `));
      assert.ok(czech, `${file} says it only in English`);
      told.push(JSON.parse(about), JSON.parse(czech.slice(about.length + 3)));
    }
    assert.ok(told.length > 100);
    for (const locale of ["cs-CZ", "en-GB"]) {
      const phone = await Phone.open(browser, { locale, viewport: { width: 360, height: 800 } });
      await phone.pair("#remotes");
      await phone.page.locator(".list small").nth(9).waitFor();
      const broken = await phone.page.evaluate((told) => {
        const isBroken = (line: Element) => line.getBoundingClientRect().height > Number.parseFloat(getComputedStyle(line).lineHeight) * 1.5;
        const own = [...document.querySelectorAll(".list small")];
        const found = own.filter(isBroken).map((line) => line.textContent);
        // The star of a favourite leaves the least room.
        const line = document.querySelector("li:has(.star) small")!;
        for (const text of told) {
          line.textContent = text;
          if (isBroken(line)) found.push(text);
        }
        return found;
      }, told);
      assert.deepEqual(broken, [], locale);
      await phone.close();
    }
  });

  test("on a computer the menu is always there", async () => {
    const phone = await Phone.open(browser, VIEWS.at(-1)!.options);
    await phone.pair("#remotes");
    const { page } = phone;
    const menu = page.locator(".menu-fixed");
    for (const [name, to] of [["Computers", "computers"], ["Quick actions", "actions"], ["Settings", "settings"], ["Remotes", "remotes"]] as const) {
      await menu.getByRole("button", { name, exact: true }).click();
      await page.waitForURL(`**/#${to}`);
      assert.equal(await menu.locator("[aria-current=page]").innerText(), name);
      assert.equal(await page.locator(".menu-button").isVisible(), false);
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
