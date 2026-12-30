import { read, write } from "./storage.ts";
import { Value } from "./value.ts";

export interface Settings {
  language: "auto" | "en" | "cs";
  theme: "auto" | "light" | "dark";
  /** Multiplies the way of the finger, 0.4 to 3. */
  pointerSpeed: number;
  scrollSpeed: number;
  /** The page follows the fingers, as on the phone itself. */
  naturalScroll: boolean;
  clickButtons: boolean;
  /** Media and volume above the surface of the mouse. */
  mediaRow: boolean;
  vibration: boolean;
  /** A button that moves the pointer with the phone itself. */
  airMouse: boolean;
  stayAwake: boolean;
  /** Draw a whole keyboard instead of using the one of the phone. */
  fullKeyboard: boolean;
}

const DEFAULTS: Settings = {
  language: "auto",
  theme: "auto",
  pointerSpeed: 1.4,
  scrollSpeed: 1,
  naturalScroll: true,
  clickButtons: false,
  mediaRow: true,
  vibration: true,
  airMouse: false,
  stayAwake: false,
  fullKeyboard: false,
};

export const settings = new Value<Settings>({ ...DEFAULTS, ...read<Partial<Settings>>("settings") });

export function change(changes: Partial<Settings>): void {
  settings.set({ ...settings.get(), ...changes });
  write("settings", settings.get());
}
