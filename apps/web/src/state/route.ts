import { read, write } from "./storage.ts";
import { Value } from "./value.ts";

export type Place = "mouse" | "keyboard";
export type Overlay = "menu" | "computer" | "settings" | "status";

const PLACES: readonly Place[] = ["mouse", "keyboard"];

/** Where the person is. It lives in the fragment, so that a bookmark can open it. */
export const place = new Value<Place>(parse(location.hash) ?? parse(read<string>("place") ?? "") ?? "mouse");

/** What lies above it. It has its own history entry, so that Back closes it. */
export const overlay = new Value<Overlay | null>(null);

function parse(fragment: string): Place | null {
  return PLACES.find((name) => name === fragment.replace(/^#/, "")) ?? null;
}

export function go(to: Place): void {
  history.replaceState(null, "", `#${to}`);
  follow();
}

export function open(name: Overlay): void {
  if (overlay.get()) history.replaceState({ overlay: name }, "");
  else history.pushState({ overlay: name }, "");
  overlay.set(name);
}

export function close(): void {
  if (overlay.get()) history.back();
}

function follow(): void {
  const to = parse(location.hash);
  if (to) {
    place.set(to);
    write("place", to);
  }
  overlay.set((history.state as { overlay?: Overlay } | null)?.overlay ?? null);
}

export function startRouting(): void {
  // An overlay does not survive a reload.
  history.replaceState(null, "", `#${place.get()}`);
  addEventListener("popstate", follow);
}
