import { settings } from "../state/settings.ts";

/** A short tick under the finger, where the browser and the person allow it. */
export function tick(ms = 8): void {
  // Before the first touch the browser refuses and complains.
  if (settings.get().vibration && navigator.userActivation?.hasBeenActive) navigator.vibrate?.(ms);
}
