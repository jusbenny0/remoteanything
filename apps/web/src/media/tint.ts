/** Colours of a picture for the screen of media. Pure: no page is touched here. */

export type RGB = readonly [number, number, number];

/** The two texts the screen may have; they are the ink of the style sheet, in both themes. */
export const INK_DARK: RGB = [0x17, 0x18, 0x1a];
export const INK_LIGHT: RGB = [0xf2, 0xf3, 0xf4];

/** Hue groups of 30 degrees each. */
const HUE_GROUPS = 12;
/** A group speaks only with at least this share of the opaque pixels. */
const SHARE = 0.05;
/** Below this saturation a pixel is grey and speaks for no hue. */
const GREY = 0.12;
/** The saturation a group needs to be taken over the others. */
const VIVID = 0.25;

interface Group {
  count: number;
  red: number;
  green: number;
  blue: number;
  saturation: number;
}

/** The pixels of a picture sorted by hue, and the sum of all that are opaque. */
function sort(pixels: ArrayLike<number>): { usable: Group[]; total: number; average: RGB } | null {
  const groups: Group[] = Array.from({ length: HUE_GROUPS }, () => ({ count: 0, red: 0, green: 0, blue: 0, saturation: 0 }));
  let total = 0;
  let red = 0;
  let green = 0;
  let blue = 0;
  for (let at = 0; at + 3 < pixels.length; at += 4) {
    if (pixels[at + 3]! < 128) continue;
    const colour: RGB = [pixels[at]!, pixels[at + 1]!, pixels[at + 2]!];
    total += 1;
    red += colour[0];
    green += colour[1];
    blue += colour[2];
    const [hue, saturation] = hsl(colour);
    if (saturation < GREY) continue;
    const group = groups[Math.floor(hue / (360 / HUE_GROUPS)) % HUE_GROUPS]!;
    group.count += 1;
    group.red += colour[0];
    group.green += colour[1];
    group.blue += colour[2];
    group.saturation += saturation;
  }
  if (total === 0) return null;
  return {
    usable: groups.filter((group) => group.count > 0 && group.count >= SHARE * total),
    total,
    average: [Math.round(red / total), Math.round(green / total), Math.round(blue / total)],
  };
}

const mean = (group: Group): RGB => [Math.round(group.red / group.count), Math.round(group.green / group.count), Math.round(group.blue / group.count)];
const isVivid = (group: Group): boolean => group.saturation / group.count >= VIVID;
const largest = (groups: Group[]): Group => groups.reduce((best, group) => (group.count > best.count ? group : best));

/**
 * The strong colour of a picture, given as RGBA bytes: the largest group of pixels of one hue that is
 * saturated enough, else the most saturated group with enough pixels, else the grey average. Null when
 * every pixel is see-through. A large grey or cream area does not wash out a navy or ochre cover.
 */
export function dominant(pixels: ArrayLike<number>): RGB | null {
  const sorted = sort(pixels);
  if (!sorted) return null;
  const vivid = sorted.usable.filter(isVivid);
  if (vivid.length) return mean(largest(vivid));
  if (!sorted.usable.length) return sorted.average;
  return mean(sorted.usable.reduce((best, group) => (group.saturation / group.count > best.saturation / best.count ? group : best)));
}

/** Hues this far apart are two colours, not two shades of one. */
const APART = 60;

/**
 * The colour that stands out on the ground of the same picture: the largest saturated group whose hue is far
 * from the dominant one, else the dominant colour itself. Null for a picture without a hue.
 */
export function counterpoint(pixels: ArrayLike<number>): RGB | null {
  const main = dominant(pixels);
  if (!main) return null;
  const [hue, saturation] = hsl(main);
  if (saturation < GREY) return null;
  const others = sort(pixels)!.usable.filter((group) => {
    const away = Math.abs(hsl(mean(group))[0] - hue);
    return isVivid(group) && Math.min(away, 360 - away) >= APART;
  });
  return others.length ? mean(largest(others)) : main;
}

/** Hue in degrees, saturation and lightness in 0 to 1. */
export function hsl([red, green, blue]: RGB): [number, number, number] {
  const r = red / 255;
  const g = green / 255;
  const b = blue / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const lightness = (max + min) / 2;
  const span = max - min;
  if (span === 0) return [0, 0, lightness];
  const saturation = span / (1 - Math.abs(2 * lightness - 1));
  const hue =
    max === r ? ((g - b) / span) % 6 : max === g ? (b - r) / span + 2 : (r - g) / span + 4;
  return [(hue * 60 + 360) % 360, saturation, lightness];
}

export function fromHsl(hue: number, saturation: number, lightness: number): RGB {
  const chroma = (1 - Math.abs(2 * lightness - 1)) * saturation;
  const second = chroma * (1 - Math.abs(((hue / 60) % 2) - 1));
  const offset = lightness - chroma / 2;
  const [r, g, b] =
    hue < 60 ? [chroma, second, 0]
    : hue < 120 ? [second, chroma, 0]
    : hue < 180 ? [0, chroma, second]
    : hue < 240 ? [0, second, chroma]
    : hue < 300 ? [second, 0, chroma]
    : [chroma, 0, second];
  return bytes([r + offset, g + offset, b + offset].map((value) => value * 255));
}

/** The picture laid down as a ground: its hue at 45 % saturation (a grey stays grey), light by day and dark by night. */
export function tone(art: RGB, dark: boolean): RGB {
  const [hue, saturation] = hsl(art);
  return fromHsl(hue, saturation < GREY ? saturation : 0.45, dark ? 0.18 : 0.83);
}

/** WCAG relative luminance. */
export function luminance([red, green, blue]: RGB): number {
  const linear = (value: number) => {
    const part = value / 255;
    return part <= 0.03928 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
}

/** WCAG contrast ratio, from 1 to 21. */
export function contrast(a: RGB, b: RGB): number {
  const brighter = Math.max(luminance(a), luminance(b));
  const darker = Math.min(luminance(a), luminance(b));
  return (brighter + 0.05) / (darker + 0.05);
}

export function mix(a: RGB, b: RGB, share: number): RGB {
  return bytes([0, 1, 2].map((at) => a[at]! * (1 - share) + b[at]! * share));
}

/** Rounded to whole bytes, and kept to them. */
const bytes = (values: number[]): RGB => {
  const [red, green, blue] = values.map((value) => Math.min(255, Math.max(0, Math.round(value))));
  return [red!, green!, blue!];
};

export const css = ([red, green, blue]: RGB): string => `rgb(${red} ${green} ${blue})`;

/** The text colour that reads better on the ground: one of the two inks, whichever has the higher contrast. */
export function inkOn(ground: RGB): RGB {
  return contrast(ground, INK_DARK) >= contrast(ground, INK_LIGHT) ? INK_DARK : INK_LIGHT;
}

/** The same as a CSS colour. */
export const ink = (ground: RGB): string => (inkOn(ground) === INK_DARK ? "#17181a" : "#f2f3f4");

export interface Paint {
  /** The ground of the screen. */
  tint: string;
  /** The text on it. */
  ink: string;
  /** Text that should lie back, still readable. */
  soft: string;
}

/** What the screen takes from a picture for one theme; without a picture, the ground and ink of the page. */
export function paint(art: RGB | null, dark: boolean): Paint {
  if (!art) return { tint: "var(--ground)", ink: "var(--ink)", soft: "var(--ink-2)" };
  const tint = tone(art, dark);
  const text = inkOn(tint);
  return { tint: css(tint), ink: css(text), soft: css(mix(text, tint, 0.22)) };
}

/** The track of the bars: by night the text colour in the ground, by day white in it, so a strong fill stands out. */
const WELL_NIGHT = 0.14;
const WELL_DAY = 0.6;
const WHITE: RGB = [0xff, 0xff, 0xff];

/** A yellow or orange that is darkened turns brown or olive: by day it goes to the red or green beside it. */
const byDay = (hue: number): number => (hue > 18 && hue < 70 ? 18 : hue >= 70 && hue < 100 ? 115 : hue);

/**
 * The colour of the things to touch, taken from the picture for one theme: its hue at full strength, only as dark
 * (by day) or as light (by night) as it must be to stand out on the ground and on the track, and to carry a sign
 * or words. With it the track. Without a picture, the colour of the page.
 */
export function highlight(art: RGB | null, ground: RGB | null, dark: boolean): { fill: string; on: string; well: string } {
  if (!art || !ground) return { fill: "var(--accent)", on: "var(--on-accent)", well: "color-mix(in srgb, var(--ink) 14%, var(--ground))" };
  const tint = tone(ground, dark);
  const well = dark ? mix(tint, inkOn(tint), WELL_NIGHT) : mix(tint, WHITE, WELL_DAY);
  const [hue, saturation] = hsl(art);
  const strong = Math.max(0.9, saturation);
  let fill = art;
  for (let step = 0; step <= 100; step++) {
    const lightness = dark ? Math.min(1, 0.6 + step / 100) : Math.max(0, 0.5 - step / 100);
    fill = fromHsl(dark ? hue : byDay(hue), strong, lightness);
    if (contrast(fill, tint) >= 3 && contrast(fill, well) >= 3 && contrast(fill, inkOn(fill)) >= 4.5) break;
  }
  return { fill: css(fill), on: css(inkOn(fill)), well: css(well) };
}
