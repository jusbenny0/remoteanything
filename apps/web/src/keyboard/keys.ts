/** Names as in `crates/protocol/src/keys.rs`. */

export type Modifier = "ctrl" | "alt" | "shift" | "meta" | "altgr";

export const isModifier = (key: string): key is Modifier =>
  ["ctrl", "alt", "shift", "meta", "altgr"].includes(key);

/** The key that a character sits on, if a shortcut can name it. */
export function keyOf(character: string): string | null {
  if (character === " ") return "space";
  if (character === "+") return "plus";
  const key = character.toLowerCase();
  return /^[a-z0-9\-=[\];'`,./\\]$/.test(key) ? key : null;
}

/** Keys of a real keyboard that a text field would keep for itself. */
const PHYSICAL: Record<string, string> = {
  Escape: "esc",
  ArrowLeft: "left",
  ArrowRight: "right",
  ArrowUp: "up",
  ArrowDown: "down",
  Home: "home",
  End: "end",
  PageUp: "pageup",
  PageDown: "pagedown",
  Insert: "insert",
  Delete: "delete",
  ContextMenu: "menu",
  PrintScreen: "print",
  Pause: "pause",
  Backspace: "backspace",
  Enter: "enter",
};

/**
 * A key press of a real keyboard as a combination; `null` for plain text. Tab
 * stays with the page, otherwise nobody without a pointer could leave.
 */
export function comboOf(event: KeyboardEvent): string | null {
  if (event.isComposing || event.key === "Unidentified" || event.getModifierState("AltGraph")) return null;
  const modifiers = [
    event.ctrlKey && "ctrl",
    event.altKey && "alt",
    event.shiftKey && "shift",
    event.metaKey && "meta",
  ].filter(Boolean);
  const named = PHYSICAL[event.key] ?? (/^F\d+$/.test(event.key) ? event.key.toLowerCase() : null);
  const shortcut = event.ctrlKey || event.altKey || event.metaKey;
  if (named && (shortcut || !["backspace", "enter"].includes(named))) return [...modifiers, named].join("+");
  const key = shortcut && [...event.key].length === 1 ? keyOf(event.key) : null;
  return key && [...modifiers, key].join("+");
}

export interface Key {
  /** Name for the computer, or a character that is typed as it is. */
  key: string;
  label: string;
  /** Character with Shift; such keys type text, whatever the layout there is. */
  shifted?: string;
  width?: number;
}

const letters = (row: string): Key[] => [...row].map((key) => ({ key, label: key }));
const characters = (row: string, shifted: string): Key[] =>
  [...row].map((key, i) => ({ key, label: key, shifted: shifted[i]! }));
const functionKeys = (from: number, to: number): Key[] =>
  Array.from({ length: to - from + 1 }, (_, i) => ({ key: `f${from + i}`, label: `F${from + i}` }));

const k = (key: string, label: string, width?: number): Key => ({ key, label, ...(width && { width }) });
const ESC = k("esc", "Esc");
const TAB = k("tab", "Tab");
const DELETE = k("delete", "Del");
const ARROWS = [k("left", "←"), k("up", "↑"), k("down", "↓"), k("right", "→")];
const NAVIGATION = [k("home", "Home"), k("end", "End"), k("pageup", "PgUp"), k("pagedown", "PgDn")];
const BACKSPACE = k("backspace", "⌫", 1.5);
const ENTER = k("enter", "⏎", 1.5);

/** Above the keyboard of the phone. */
export const BAR: Key[][] = [
  [ESC, TAB, k("ctrl", "Ctrl"), k("alt", "Alt"), k("shift", "Shift"), k("meta", "Super")],
  [...ARROWS, DELETE],
];

/** A whole keyboard, for shortcuts and for keys that a phone does not have. */
export function fullKeyboard(wide: boolean, qwertz: boolean): Key[][] {
  const [y, z] = qwertz ? ["z", "y"] : ["y", "z"];
  const top = letters(`qwert${y}uiop`);
  const home = letters("asdfghjkl");
  const bottom = letters(`${z}xcvbnm`);
  const modifiers = [k("ctrl", "Ctrl", 1.3), k("meta", "Super", 1.3), k("alt", "Alt", 1.3)];
  const space = k("space", " ", 4);
  if (wide) {
    return [
      [ESC, ...functionKeys(1, 12), k("print", "PrtSc"), k("insert", "Ins"), DELETE],
      [...characters("`1234567890-=", "~!@#$%^&*()_+"), BACKSPACE, k("home", "Home")],
      [{ ...TAB, width: 1.4 }, ...top, ...characters("[]\\", "{}|"), k("end", "End")],
      [k("capslock", "Caps", 1.6), ...home, ...characters(";'", ":\""), ENTER, k("pageup", "PgUp")],
      [k("shift", "Shift", 2), ...bottom, ...characters(",./", "<>?"), k("up", "↑"), k("pagedown", "PgDn")],
      [...modifiers, space, k("altgr", "AltGr", 1.3), k("menu", "Menu", 1.3), ARROWS[0]!, ARROWS[2]!, ARROWS[3]!],
    ];
  }
  return [
    [ESC, ...functionKeys(1, 6)],
    [DELETE, ...functionKeys(7, 12)],
    [...NAVIGATION, k("insert", "Ins"), k("print", "PrtSc")],
    characters("1234567890", "!@#$%^&*()"),
    top,
    [...home, ...characters("'", '"')],
    [k("shift", "Shift", 1.5), ...bottom, BACKSPACE],
    [...characters("-=[];\\,./", '_+{}:|<>?')],
    [...modifiers, { ...space, width: 3 }, k("altgr", "AltGr", 1.3), ENTER],
    [{ ...TAB, width: 1.5 }, ...ARROWS],
  ];
}
