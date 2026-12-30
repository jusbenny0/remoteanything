import type { Value } from "../protocol/messages.ts";

/** Whether a switch is on. `null` if the computer does not know. */
export const isOn = (value: Value | undefined): boolean | null => (value === undefined ? null : value === true);
