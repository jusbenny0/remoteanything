import { language } from "../state/text.ts";

const UNITS = ["B", "kB", "MB", "GB", "TB"];

export function sizeOf(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < UNITS.length - 1) {
    value /= 1000;
    unit++;
  }
  const digits = unit > 0 && value < 10 ? 1 : 0;
  return `${value.toLocaleString(language(), { maximumFractionDigits: digits })}\u00a0${UNITS[unit]}`;
}

export const percent = (share: number): string => `${Math.round(share * 100)}\u00a0%`;

/** `1 h 5 min`, never less than a minute. */
export function span(seconds: number): string {
  const minutes = Math.max(1, Math.round(seconds / 60));
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours && `${hours}\u00a0h`, rest && `${rest}\u00a0min`].filter(Boolean).join(" ");
}

/** A day from seconds since the Unix epoch. */
export const dayOf = (seconds: number): string =>
  new Date(seconds * 1000).toLocaleDateString(language(), { day: "numeric", month: "numeric", year: "numeric" });
