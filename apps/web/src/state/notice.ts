import { TooLong } from "../link/connection.ts";
import { Refused } from "../protocol/messages.ts";
import type { Text } from "./text.ts";
import { Value } from "./value.ts";

export type Line = (text: Text) => string;

/** What can be done about it. */
interface Way {
  label: Line;
  go(): void;
}

/** One line about something that did not work. It leaves by itself. */
export const notice = new Value<{ line: Line; way?: Way } | null>(null);

const STAYS = 5_000;
let timer: ReturnType<typeof setTimeout> | undefined;

export function say(line: Line, way?: Way): void {
  clearTimeout(timer);
  notice.set({ line, ...(way && { way }) });
  timer = setTimeout(() => notice.set(null), STAYS);
}

/** What it said is settled. */
export const hush = (): void => notice.set(null);

/** What it offers belongs to the page that it came from. */
export function dropWay(): void {
  if (notice.get()?.way) notice.set(null);
}

/** Why a request failed. `null` for a lost connection, which is shown elsewhere. */
export function why(error: unknown): Line | null {
  if (error instanceof TooLong) return (text) => text.tooLong;
  if (!(error instanceof Refused)) return null;
  const { code, message } = error;
  return (text) => text.errors[code] ?? `${text.failed} ${message}`;
}

export function sayWhy(error: unknown): void {
  const line = why(error);
  if (line) say(line);
}
