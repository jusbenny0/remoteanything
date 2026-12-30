import type { Value } from "../protocol/messages.ts";

/** Whether a value read from the computer means that a switch is on. */
export function isOn(value: Value | undefined, onWhen?: string | null): boolean | null {
  if (value === undefined) return null;
  if (onWhen != null) return String(value).trim() === onWhen;
  return ["true", "on", "yes", "1"].includes(String(value).trim().toLowerCase());
}
