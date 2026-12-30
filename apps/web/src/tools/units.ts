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
  return `${value.toLocaleString(language(), { maximumFractionDigits: digits })} ${UNITS[unit]}`;
}

export const percent = (share: number): string => `${Math.round(share * 100)} %`;

/** `1 h 5 min`, never less than a minute. */
export function span(seconds: number): string {
  const minutes = Math.max(1, Math.round(seconds / 60));
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours && `${hours} h`, rest && `${rest} min`].filter(Boolean).join(" ");
}

/** A day from seconds since the Unix epoch. */
export const dayOf = (seconds: number): string =>
  new Date(seconds * 1000).toLocaleDateString(language(), { day: "numeric", month: "numeric", year: "numeric" });
