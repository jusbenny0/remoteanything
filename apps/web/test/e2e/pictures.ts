/**
 * Pictures of every screen for a person to look at, in test/output.
 * node test/e2e/pictures.ts [part of a name]
 */
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import type { BrowserContextOptions } from "playwright-core";
import { launch, Phone } from "./phone.ts";
import { leave, SCREENS, show } from "./screens.ts";

const OUTPUT = join(import.meta.dirname, "../output");

const DEVICES: Record<string, BrowserContextOptions> = {
  small: { viewport: { width: 360, height: 800 }, deviceScaleFactor: 2 },
  phone: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2 },
  // The text of the system twice as large.
  large: { viewport: { width: 360, height: 800 }, deviceScaleFactor: 2 },
  side: { viewport: { width: 915, height: 412 }, deviceScaleFactor: 2 },
  tablet: { viewport: { width: 800, height: 1180 } },
  computer: { viewport: { width: 1280, height: 800 } },
};

const wanted = process.argv[2] ?? "";
const browser = await launch("chromium");
await mkdir(OUTPUT, { recursive: true });
for (const [device, options] of Object.entries(DEVICES)) {
  for (const colorScheme of ["light", "dark"] as const) {
    // Czech in the dark, so that both are seen without doubling the pictures.
    const locale = colorScheme === "dark" ? "cs-CZ" : "en-GB";
    const names = Object.keys(SCREENS).filter((screen) => `${screen}-${device}-${colorScheme}`.includes(wanted));
    if (names.length === 0) continue;
    const phone = await Phone.open(browser, { ...options, colorScheme, locale });
    await phone.page.addInitScript("globalThis.webkitSpeechRecognition ??= class {}");
    if (device === "large") {
      await phone.page.addInitScript(() => addEventListener("DOMContentLoaded", () => (document.documentElement.style.fontSize = "200%")));
    }
    await phone.pair();
    for (const screen of names) {
      await show(phone, screen);
      await phone.page.screenshot({ path: join(OUTPUT, `${screen}-${device}-${colorScheme}.png`) });
      await leave(phone, screen);
    }
    if (phone.problems.length) console.error(device, colorScheme, phone.problems);
    await phone.close();
  }
}
await browser.close();
