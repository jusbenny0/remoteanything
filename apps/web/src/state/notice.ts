import { TooLong } from "../link/connection.ts";
import { Refused } from "../protocol/messages.ts";
import type { Text } from "./text.ts";
import { Value } from "./value.ts";

/** One line about something that did not work. It leaves by itself. */
export const notice = new Value<((text: Text) => string) | null>(null);

const STAYS = 5_000;
let timer: ReturnType<typeof setTimeout> | undefined;

export function say(line: (text: Text) => string): void {
  clearTimeout(timer);
  notice.set(line);
  timer = setTimeout(() => notice.set(null), STAYS);
}

/** Tells why a request failed. A lost connection is shown elsewhere. */
export function sayWhy(error: unknown): void {
  if (error instanceof TooLong) return say((text) => text.tooLong);
  if (!(error instanceof Refused)) return;
  const { code, message } = error;
  say((text) => text.errors[code] ?? `${text.failed} ${message}`);
}
