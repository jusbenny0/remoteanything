import type { Color, Light } from "../protocol/messages.ts";
import { blend } from "../state/colours.ts";

/** White from the warmest to the coldest, as it looks on a screen. */
const WHITES = ["#ffd050", "#ffe487", "#ffeeb0", "#fff7de", "#ffffff", "#e4f4ff"] as const;

/** Whites that are ready, by their temperature. */
export const READY_WHITES: readonly number[] = WHITES.map((_, at) => at / (WHITES.length - 1));
/** For a light that knows colours but no white of its own. */
export const READY_HUES: readonly number[] = [0, 30, 120, 220, 275, 330];

export function whiteOf(temperature: number): string {
  const place = Math.min(1, Math.max(0, temperature)) * (WHITES.length - 1);
  const at = Math.min(WHITES.length - 2, Math.floor(place));
  return blend(WHITES[at + 1]!, WHITES[at]!, place - at);
}

/** A screen shows full colours harder than a lamp does, so a little white stays in them. */
export function hexOf({ hue, saturation }: Color): string {
  const part = (from: number) => {
    const at = (from + hue / 60) % 6;
    const share = 1 - saturation * 0.85 * Math.max(0, Math.min(at, 4 - at, 1));
    return Math.round(share * 255)
      .toString(16)
      .padStart(2, "0");
  };
  return `#${part(5)}${part(3)}${part(1)}`;
}

/** What a light looks like when it is on. How bright it is has to be shown in another way. */
export const shadeOf = ({ color, temperature }: Pick<Light, "color" | "temperature">): string =>
  color ? hexOf(color) : whiteOf(temperature ?? 0.5);

/** Black or white, whichever can be read on it. */
export function inkOn(shade: string): string {
  const [red, green, blue] = [1, 3, 5].map((at) => (Number.parseInt(shade.slice(at, at + 2), 16) / 255) ** 2.2);
  return 0.2126 * red! + 0.7152 * green! + 0.0722 * blue! > 0.2 ? "#101114" : "#ffffff";
}

/** So near that nobody sees a difference. A light may round what it is told. */
export const isNear = (one: number | null | undefined, other: number, by = 0.015): boolean => one != null && Math.abs(one - other) <= by;

/** Where each name begins on the colour wheel. */
const BEGINS = [0, 16, 46, 71, 161, 201, 261, 301, 341];

export function nameOfHue(hue: number, hues: readonly string[]): string {
  const place = BEGINS.findLastIndex((begin) => hue >= begin);
  return hues[place % hues.length]!;
}

/** Where the hues are on the wheel, by the angle from the right. Yellow and orange have more room than they have by numbers. */
const ANGLES = [0, 45, 90, 135, 180, 210, 225, 255, 270, 300, 315, 360];
const HUES = [0, 31, 49, 66, 143, 190, 205, 247, 265, 306, 320, 360];

function between(value: number, from: readonly number[], to: readonly number[]): number {
  const at = Math.min(from.length - 2, from.findLastIndex((each) => value >= each));
  return to[at]! + ((value - from[at]!) / (from[at + 1]! - from[at]!)) * (to[at + 1]! - to[at]!);
}

/** The rim of the wheel, as stops of a gradient around it. */
export const RIM = Array.from({ length: 25 }, (_, at) => hexOf({ hue: between(at * 15, ANGLES, HUES), saturation: 1 })).join(", ");

/** Pale colours take most of the wheel, since a little of a colour is seen at once. */
export const PALE = Array.from({ length: 11 }, (_, at) => `rgb(255 255 255 / ${(1 - (at / 10) ** 2).toFixed(2)})`).join(", ");

/** A place in the wheel, from -1 to 1 in both directions. Red is on the right, white in the middle. */
export function colourAt(right: number, down: number): Color {
  const angle = ((Math.atan2(down, right) * 180) / Math.PI + 360) % 360;
  const saturation = Math.min(1, right ** 2 + down ** 2);
  return { hue: Math.round(between(angle, ANGLES, HUES)) % 360, saturation: Math.round(saturation * 100) / 100 };
}

export function placeOf({ hue, saturation }: Color): { right: number; down: number } {
  const angle = (between(hue, HUES, ANGLES) * Math.PI) / 180;
  const far = Math.sqrt(saturation);
  return { right: Math.cos(angle) * far, down: Math.sin(angle) * far };
}
