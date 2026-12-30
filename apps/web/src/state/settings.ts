import type { Colour } from "./colours.ts";
import { read, write } from "./storage.ts";
import { Value } from "./value.ts";

export interface Settings {
  language: "auto" | "en" | "cs";
  theme: "auto" | "light" | "dark";
  /** Of everything that has no colour of its own. */
  colour: Colour;
  /** Multiplies the way of the finger, 0.4 to 5. */
  pointerSpeed: number;
  /** The same for pointing with the phone. It goes with `pointerSpeed`. */
  airSpeed: number;
  scrollSpeed: number;
  /** The page follows the fingers, as on the phone itself. */
  naturalScroll: boolean;
  clickButtons: boolean;
  /** Media and volume above the surface of the mouse. */
  mediaRow: boolean;
  vibration: boolean;
  /** The buttons on the side of the phone, where the app gives them away. */
  volumeKeys: boolean;
  /** A button that moves the pointer with the phone itself. */
  airMouse: boolean;
  stayAwake: boolean;
  /** Draw a whole keyboard instead of using the one of the phone. */
  fullKeyboard: boolean;
}

const DEFAULTS: Settings = {
  language: "auto",
  theme: "auto",
  colour: "blue",
  pointerSpeed: 2,
  airSpeed: 1.4,
  scrollSpeed: 1,
  naturalScroll: true,
  clickButtons: false,
  mediaRow: true,
  vibration: true,
  volumeKeys: true,
  airMouse: false,
  stayAwake: false,
  fullKeyboard: false,
};

/** What `pointerSpeed` was before anybody touched it, when `airSpeed` did not exist. */
const OLD_SPEED = 1.4;

/** Whoever never chose a speed gets the present one. All settings are stored together, so only the value tells. */
export function complete(saved: Partial<Settings> | null): Settings {
  const all = { ...DEFAULTS, ...saved };
  if (saved?.pointerSpeed === undefined || saved.airSpeed !== undefined) return all;
  const { pointerSpeed } = saved;
  return { ...all, airSpeed: pointerSpeed, pointerSpeed: pointerSpeed === OLD_SPEED ? DEFAULTS.pointerSpeed : pointerSpeed };
}

export const settings = new Value<Settings>(complete(read<Partial<Settings>>("settings")));

export const setPointerSpeed = (pointerSpeed: number): void =>
  change({ pointerSpeed, airSpeed: (pointerSpeed * DEFAULTS.airSpeed) / DEFAULTS.pointerSpeed });

export function change(changes: Partial<Settings>): void {
  settings.set({ ...settings.get(), ...changes });
  write("settings", settings.get());
}
