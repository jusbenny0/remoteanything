import { TooLong } from "../link/connection.ts";
import { Refused } from "../protocol/messages.ts";
import type { Text } from "./text.ts";
import { Value } from "./value.ts";

type Line = (text: Text) => string;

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

/** What it offers belongs to the page that it came from. */
export function dropWay(): void {
  if (notice.get()?.way) notice.set(null);
}

/** Tells why a request failed. A lost connection is shown elsewhere. */
export function sayWhy(error: unknown): void {
  if (error instanceof TooLong) return say((text) => text.tooLong);
  if (!(error instanceof Refused)) return;
  const { code, message } = error;
  say((text) => text.errors[code] ?? `${text.failed} ${message}`);
}
