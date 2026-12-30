import assert from "node:assert/strict";
import { test } from "node:test";
import { COLOURS } from "../../src/state/colours.ts";
import type { RGB } from "../../src/media/tint.ts";
import { contrast, dominant, fromHsl, hsl, ink, inkOn, INK_DARK, INK_LIGHT, paint, tone } from "../../src/media/tint.ts";

const parse = (colour: string): RGB => [1, 3, 5].map((at) => Number.parseInt(colour.slice(at, at + 2), 16)) as unknown as RGB;

/** The bytes of an `rgb(r g b)` text. */
const mixed = (css: string): RGB => css.slice(4, -1).split(" ").map(Number) as unknown as RGB;

/** Every hue, from grey to full colour, in light and in dark. */
function sweep(): RGB[] {
  const found: RGB[] = [];
  for (let hue = 0; hue < 360; hue += 6)
    for (const saturation of [0, 0.2, 0.5, 0.8, 1])
      for (const lightness of [0, 0.15, 0.3, 0.5, 0.7, 0.85, 1]) found.push(fromHsl(hue, saturation, lightness));
  return found;
}

test("dominant takes the strong colour of the picture, not the grey average of it", () => {
  // Two opaque red pixels and one blue, and one transparent green that must not count.
  const pixels = [255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255, 0, 255, 0, 0];
  assert.deepEqual(dominant(pixels), [255, 0, 0]);
  assert.equal(dominant([0, 255, 0, 0]), null);
  assert.equal(dominant([]), null);
});

test("dominant of a navy, ochre, brown and cream field is navy or ochre, never grey", () => {
  // Four equal quarters of a 16 by 16 picture: navy, ochre, brown and cream.
  const navy = [0x1d, 0x2b, 0x53];
  const ochre = [0xc8, 0x92, 0x2a];
  const brown = [0x6b, 0x4a, 0x2e];
  const cream = [0xef, 0xe3, 0xc8];
  const pixels: number[] = [];
  for (let y = 0; y < 16; y++)
    for (let x = 0; x < 16; x++) {
      const colour = y < 8 ? (x < 8 ? navy : ochre) : x < 8 ? brown : cream;
      pixels.push(...colour, 255);
    }
  const [hue, saturation] = hsl(dominant(pixels)!);
  assert.ok(saturation >= 0.25, `saturation ${saturation}`);
  const navyHue = hsl(navy as unknown as RGB)[0];
  const ochreHue = hsl(ochre as unknown as RGB)[0];
  const near = (a: number, b: number) => Math.min(Math.abs(a - b), 360 - Math.abs(a - b)) < 25;
  assert.ok(near(hue, navyHue) || near(hue, ochreHue), `hue ${hue}`);
});

test("dominant prefers a saturated group with enough pixels to a larger grey one", () => {
  const pixels: number[] = [];
  for (let at = 0; at < 256; at++) pixels.push(...(at < 200 ? [120, 120, 120] : [0, 90, 200]), 255);
  assert.deepEqual(dominant(pixels), [0, 90, 200]);
});

test("dominant of a grey picture is its grey, and a single stray pixel is not taken", () => {
  const grey: number[] = [];
  for (let at = 0; at < 64; at++) grey.push(90, 90, 90, 255);
  assert.deepEqual(dominant(grey), [90, 90, 90]);
  const speck: number[] = [];
  for (let at = 0; at < 200; at++) speck.push(128, 128, 128, 255);
  speck.push(255, 0, 0, 255);
  const [, saturation] = hsl(dominant(speck)!);
  assert.ok(saturation < 0.12, `a stray red is grey on average: ${saturation}`);
});

test("tone keeps the hue, lowers the saturation to 45 % at most, and sets the lightness", () => {
  for (const art of sweep()) {
    const [hue, saturation] = hsl(art);
    const day = hsl(tone(art, false));
    const night = hsl(tone(art, true));
    assert.ok(day[1] <= 0.45 + 0.02, `day saturation ${day[1]}`);
    assert.ok(night[1] <= 0.45 + 0.02, `night saturation ${night[1]}`);
    assert.ok(Math.abs(day[2] - 0.86) < 0.01, `day lightness ${day[2]}`);
    assert.ok(Math.abs(night[2] - 0.18) < 0.01, `night lightness ${night[2]}`);
    // Only a colour that has a hue keeps it; whole bytes move it a few degrees at low chroma.
    if (saturation > 0.1 && day[1] > 0.15) assert.ok(Math.min(Math.abs(day[0] - hue), 360 - Math.abs(day[0] - hue)) < 6, `hue ${hue} -> ${day[0]}`);
  }
});

test("ink is one of the two texts and reads on any ground", () => {
  assert.equal(ink([0, 0, 0]), "#f2f3f4");
  assert.equal(ink([255, 255, 255]), "#17181a");
  assert.deepEqual(inkOn([0, 0, 0]), INK_LIGHT);
  assert.deepEqual(inkOn([255, 255, 255]), INK_DARK);
  // Only the grounds the screen really takes: light by day and dark by night. Mid-grey has no ink that reads at 4.5.
  for (const art of sweep())
    for (const dark of [false, true]) {
      const ground = tone(art, dark);
      assert.ok(contrast(ground, parse(ink(ground))) >= 4.5, `ink on ${ground}`);
    }
});

test("the text of a painted screen reads at 4.5 : 1 in both themes, and the accents at 3 : 1", () => {
  for (const art of sweep()) {
    for (const dark of [false, true]) {
      const painted = paint(art, dark);
      const ground = mixed(painted.tint);
      assert.ok(contrast(ground, mixed(painted.ink)) >= 4.5, `ink ${painted.ink} on ${painted.tint}`);
      assert.ok(contrast(ground, mixed(painted.soft)) >= 4.5, `soft ${painted.soft} on ${painted.tint}`);
      for (const colour of Object.values(COLOURS)) {
        const accent = parse(dark ? colour.pale : colour.deep);
        assert.ok(contrast(ground, accent) >= 3, `${dark ? colour.pale : colour.deep} on ${painted.tint}`);
      }
    }
  }
});

test("without a picture the screen takes the ground and the ink of the page", () => {
  assert.deepEqual(paint(null, false), { tint: "var(--ground)", ink: "var(--ink)", soft: "var(--ink-2)" });
  assert.deepEqual(paint(null, true), { tint: "var(--ground)", ink: "var(--ink)", soft: "var(--ink-2)" });
});
