/**
 * The picture at the top of the README, light and dark, in docs/images.
 * Run it again when the look changes: npm run build && npm run readme
 */
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { launch, Phone } from "./phone.ts";
import type { Face, View } from "../../src/protocol/messages.ts";
import { leave, SCREENS, show } from "./screens.ts";

const OUTPUT = join(import.meta.dirname, "../../../../docs/images");
/** Names from screens.ts, from left to right. */
const SHOWN = ["remotes", "remote-vlc", "media"];
SCREENS["remote-vlc"] = async (page) => {
  await page.goto(page.url().replace(/#.*/, "") + "#remote/vlc");
  await page.locator(".remote-handle").click();
};
const SIZE = { width: 360, height: 800 };

const browser = await launch("chromium");
await mkdir(OUTPUT, { recursive: true });
for (const colorScheme of ["light", "dark"] as const) {
  const phone = await Phone.open(browser, { viewport: SIZE, deviceScaleFactor: 2, colorScheme, locale: "en-GB" });
  // Without the one with a Czech name, which is there for a test.
  phone.agent.world.remotes = phone.agent.world.remotes.filter(({ id }) => id !== "reading");
  phone.agent.world.remotes.push(await shipped("vlc"));
  // As the agent marks it: under "More remotes".
  phone.agent.world.extra = ["browser"];
  await phone.pair();
  const pictures: string[] = [];
  for (const screen of SHOWN) {
    await show(phone, screen);
    pictures.push((await phone.page.screenshot()).toString("base64"));
    await leave(phone, screen);
  }
  if (phone.problems.length) throw new Error(phone.problems.join("\n"));
  await phone.close();

  const page = await browser.newPage();
  const webp = await page.evaluate(sideBySide, { pictures, edge: colorScheme === "dark" ? "#4b5058" : "#c3c8cf" });
  await writeFile(join(OUTPUT, `phone-${colorScheme}.webp`), Buffer.from(webp, "base64"));
  await page.close();
}
await browser.close();

/** How a remote of the catalogue looks. Reads only what its buttons need, one on a line. */
async function shipped(id: string): Promise<View> {
  const file = await readFile(join(import.meta.dirname, `../../../../remotes/${id}.toml`), "utf8");
  const name = /^name = "(.*)"$/m.exec(file)![1]!;
  const rows = file.split("[[rows]]").slice(1).map((row) => ({
    more: /^more = true$/m.test(row),
    controls: [...row.matchAll(/^ {2}\{ type = "button".*$/gm)].map(([line]) => {
      const text = (key: string) => new RegExp(`\\b${key} = "(.*?)"`).exec(line)?.[1];
      const [icon, width] = [text("icon"), Number(/\bwidth = (\d+)/.exec(line)?.[1] ?? 1)];
      return { type: "button", id: text("id")!, label: text("label")!, width, ...(icon && { icon }) } as Face;
    }),
  }));
  return { id, name, permissions: ["input"], rows: rows.filter(({ controls }) => controls.length > 0) } as View;
}

/** Runs in the browser, which can draw and write WebP without another program. */
async function sideBySide({ pictures, edge }: { pictures: string[]; edge: string }): Promise<string> {
  const [gap, border, radius] = [56, 6, 56];
  const images = await Promise.all(
    pictures.map(async (data) => {
      const image = new Image();
      image.src = `data:image/png;base64,${data}`;
      await image.decode();
      return image;
    }),
  );
  const { width, height } = images[0]!;
  const canvas = document.createElement("canvas");
  canvas.width = images.length * (width + 2 * border) + (images.length - 1) * gap;
  canvas.height = height + 2 * border;
  const context = canvas.getContext("2d")!;
  images.forEach((image, i) => {
    const left = i * (width + 2 * border + gap);
    context.fillStyle = edge;
    context.beginPath();
    context.roundRect(left, 0, width + 2 * border, canvas.height, radius + border);
    context.fill();
    context.save();
    context.beginPath();
    context.roundRect(left + border, border, width, height, radius);
    context.clip();
    context.drawImage(image, left + border, border);
    context.restore();
  });
  return canvas.toDataURL("image/webp", 0.85).split(",")[1]!;
}
