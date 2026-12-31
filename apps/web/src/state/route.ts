import { textFields } from "./fields.ts";
import { Value } from "./value.ts";

const TABS = ["mouse", "keyboard", "media", "remotes", "computers", "actions", "edit", "settings"] as const;
export type Tab = (typeof TABS)[number];
export type Place = Tab | `actions/${string}` | `edit/${string}` | "remotes/ready" | `remote/${string}` | `own/${string}`;
export type Overlay = "menu" | "computer" | "pick" | "add" | "help" | "shine";

/** Where the person is. It lives in the fragment, so that a bookmark can open it; without one it is the list. */
export const place = new Value<Place>(parse(location.hash) ?? "remotes");

/** What lies above it. It has its own history entry, so that Back closes it. */
export const overlay = new Value<Overlay | null>(null);

function parse(fragment: string): Place | null {
  const name = fragment.replace(/^#/, "");
  if (/^remote\/[a-z0-9-]+$/.test(name)) return name as Place;
  if (/^actions\/(add(\/(own:)?[a-z0-9-]+)?|\d+)$/.test(name)) return name as Place;
  if (/^edit\/\d+\/\d+$/.test(name) || name === "remotes/ready") return name as Place;
  if (/^own\/[a-z]+(\/.+)?$/.test(name)) return name as Place;
  return TABS.find((tab) => tab === name) ?? null;
}

/** The parts of `own/files/Folder%20one/two`. */
export function partsOf(place: Place): { tool: string; path: string } | null {
  if (!place.startsWith("own/")) return null;
  const [, tool = "", ...path] = place.split("/");
  try {
    return { tool, path: path.map(decodeURIComponent).join("/") };
  } catch {
    return { tool, path: "" };
  }
}

/** Where the place that is open was come to from. */
let origin: Place | undefined;

/** The place in the menu that something belongs to. */
export const sectionOf = (place: Place): Tab =>
  /^(mouse|keyboard|media|remote|own|edit)\b/.test(place) ? "remotes" : (place.replace(/\/.*/, "") as Tab);

/** Where the arrow beside the title leads. The keyboard can be opened from the mouse, and the sound from media. */
export function parentOf(place: Place): Place | null {
  if (/^edit\/|^actions\/add\//.test(place)) return place.replace(/^(edit|actions\/add)\/.*/, "$1") as Place;
  if (/^own\/lights\/./.test(place)) return "own/lights";
  // Out of a folder into the one around it.
  if (/^own\/files\/./.test(place)) return place.replace(/\/[^/]+$/, "") as Place;
  if (place === "keyboard" && origin && /^(mouse$|remote\/)/.test(origin)) return origin;
  const section = place === "own/sound" && origin === "media" ? "media" : sectionOf(place);
  return section === place ? null : section;
}

/** Up to the list. The way that was taken is walked back, so that it does not pile up. */
export function leave(): void {
  const to = parentOf(place.get());
  if (!to) return;
  if ((history.state as { from?: Place } | null)?.from === to) history.back();
  else go(to);
}

/** Goes to one of the places in the menu. They do not pile up behind Back. */
export function go(to: Place): void {
  const from = (history.state as { from?: Place } | null)?.from;
  history.replaceState(from && from === parentOf(to) ? { from } : null, "", `#${to}`);
  follow();
}

/** Goes deeper; Back returns. */
export function visit(to: Place): void {
  history.pushState({ from: place.get() }, "", `#${to}`);
  follow();
}

/** Returns from what `visit` opened. */
export const back = (steps = 1): void => history.go(-steps);

export function open(name: Overlay): void {
  // A place that is chosen in it takes its entry, and has been come to from here.
  const state = { overlay: name, from: place.get() };
  if (overlay.get()) history.replaceState(state, "");
  else history.pushState(state, "");
  overlay.set(name);
}

export function close(): void {
  if (overlay.get()) history.back();
}

/** Places that are gone though Back may still lead to them. */
const gone = new Set<Place>();
export const forget = (place: Place): void => void gone.add(place);
export const remember = (place: Place): void => void gone.delete(place);

function follow(): void {
  // A link for one action or a code to pair with was opened in a page that is already here.
  if (/^#(run|pair)\?/.test(location.hash)) return location.reload();
  const to = parse(location.hash);
  const state = history.state as { from?: Place; overlay?: Overlay } | null;
  if (to && gone.has(to)) {
    // Whatever led there lies right before it.
    if (state?.from) return history.back();
    return go("remotes");
  }
  // What lies above the place comes from the place itself.
  if (!state?.overlay) origin = state?.from;
  if (to) place.set(to);
  overlay.set(state?.overlay ?? null);
}

/** Who comes back after this long opens the app anew, though the phone has kept the page. */
const AWAY = 10 * 60_000;

/** Back to the list, the way that was taken, so that Back does not lead into it again. */
function home(): void {
  const state = history.state as { from?: Place; overlay?: Overlay } | null;
  const here = parse(location.hash);
  // `follow` is on its way back from a place that is gone.
  if (here && gone.has(here)) return addEventListener("popstate", home, { once: true });
  if (!state?.overlay && place.get() === "remotes") return;
  if (!state?.overlay && !state?.from) return go("remotes");
  // Runs after `follow`, which has been listening for longer.
  addEventListener("popstate", home, { once: true });
  history.back();
}

/** Nobody is taken away from something that is being made, from a file on its way or from a text half written. */
const isMaking = (): boolean =>
  /^(edit|actions\/|own\/files)/.test(place.get()) || textFields().some((field) => field.value !== "");

export function startRouting(): void {
  // An overlay does not survive a reload.
  history.replaceState(null, "", `#${place.get()}`);
  addEventListener("popstate", follow);
  // The clock of the page may stand still while the phone sleeps.
  let hiddenAt = Date.now();
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) hiddenAt = Date.now();
    else if (Date.now() - hiddenAt >= AWAY && !isMaking()) home();
  });
}
