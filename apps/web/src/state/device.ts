import { settings } from "./settings.ts";
import { Value } from "./value.ts";

interface InstallPrompt extends Event {
  prompt(): Promise<unknown>;
}

/** What the browser offers for the home screen, if it does. */
export const installing = new Value<InstallPrompt | null>(null);

addEventListener("beforeinstallprompt", (event) => {
  event.preventDefault();
  installing.set(event as InstallPrompt);
});
addEventListener("appinstalled", () => installing.set(null));

export const canStayAwake = "wakeLock" in navigator;

let lock: WakeLockSentinel | null = null;

/** The screen of the phone stays on while the page is seen, if that is wanted. */
async function stayAwake(): Promise<void> {
  const wanted = settings.get().stayAwake && document.visibilityState === "visible";
  if (!wanted) {
    void lock?.release();
    lock = null;
  } else if (!lock || lock.released) {
    // Refused with a nearly empty battery.
    lock = await navigator.wakeLock.request("screen").catch(() => null);
  }
}

export function startDevice(): void {
  if (!canStayAwake) return;
  void stayAwake();
  settings.subscribe(() => void stayAwake());
  document.addEventListener("visibilitychange", () => void stayAwake());
}

export const isWhole = new Value(false);
document.addEventListener("fullscreenchange", () => isWhole.set(document.fullscreenElement !== null));

/** An installed page has no bars to hide. */
export const canBeWhole = document.fullscreenEnabled && !matchMedia("(display-mode: standalone)").matches;

export const setWhole = (whole: boolean): Promise<void> =>
  (whole ? document.documentElement.requestFullscreen() : document.exitFullscreen()).catch(() => {});
