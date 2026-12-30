import type { Connection } from "../link/connection.ts";
import { Refused } from "../protocol/messages.ts";
import { session } from "../state/link.ts";

/** No layout of a keyboard has these. */
const PICTURE = /\p{Extended_Pictographic}|\p{Regional_Indicator}/u;
/** Characters that this computer has refused to type. */
const refused = new Set<string>();
/** Characters that were typed as keys on a connection. */
const typed = new WeakMap<Connection, Set<string>>();
/** The application has taken the text by then. */
const TAKEN = 400;

const canPaste = (): boolean => session.has("clipboard") && session.allows("clipboard");

const isPasted = (text: string): boolean =>
  canPaste() && (PICTURE.test(text) || [...text].some((character) => refused.has(character)));

/**
 * Whether the next step has to wait for this text. Any character may turn out
 * to need the clipboard, which holds one text at a time and is slower than keys.
 */
export function mustWait(connection: Connection, text: string): boolean {
  const known = typed.get(connection);
  return canPaste() && [...text].some((character) => !known?.has(character));
}

/** Types a text, or puts it in through the clipboard if the keyboard layout lacks a character. */
export async function type(connection: Connection, text: string): Promise<void> {
  if (isPasted(text)) return paste(connection, text);
  try {
    await connection.do({ type: "text.type", text });
    const known = typed.get(connection) ?? new Set();
    for (const character of text) known.add(character);
    typed.set(connection, known);
  } catch (error) {
    if (!(error instanceof Refused) || error.code !== "unsupported_text" || !canPaste()) throw error;
    // The layouts of the computer may have changed.
    typed.delete(connection);
    for (const character of text) if (character > "\u007f") refused.add(character);
    await paste(connection, text);
  }
}

async function paste(connection: Connection, text: string): Promise<void> {
  try {
    await throughClipboard(connection, text);
  } catch (error) {
    // The clipboard is only the way around; the person has to know what went wrong at first.
    throw error instanceof Refused ? new Refused("unsupported_text", error.message) : error;
  }
}

async function throughClipboard(connection: Connection, text: string): Promise<void> {
  const before = await connection.ask({ type: "clipboard.get" }, "clipboard");
  await connection.do({ type: "clipboard.set", text });
  await connection.do({ type: "key.combo", keys: "ctrl+v" });
  await new Promise((resolve) => setTimeout(resolve, TAKEN));
  // What was copied before is there again, unless it was no text.
  if (before.text) await connection.do({ type: "clipboard.set", text: before.text });
}
