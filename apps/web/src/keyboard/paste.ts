import type { Connection } from "../link/connection.ts";
import { Refused } from "../protocol/messages.ts";
import { computer, link, session } from "../state/link.ts";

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
  if (isPasted(text)) {
    const before = await copied(connection);
    if (before) return paste(connection, text, before);
    // It may hold a picture, which could not be put back. Perhaps keys can do it after all.
  }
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
    await paste(connection, text, await copied(connection));
  }
}

/** The clipboard is only the way around; the person has to know what went wrong at first. */
const asUnsupported = (error: unknown): unknown =>
  error instanceof Refused ? new Refused("unsupported_text", error.message) : error;

/** The text in the clipboard. Empty if there is something else in it. */
async function copied(connection: Connection): Promise<string> {
  try {
    return (await connection.ask({ type: "clipboard.get" }, "clipboard")).text ?? "";
  } catch (error) {
    throw asUnsupported(error);
  }
}

async function paste(connection: Connection, text: string, before: string): Promise<void> {
  try {
    await connection.do({ type: "clipboard.set", text });
    await connection.do({ type: "key.combo", keys: "ctrl+v" });
    await new Promise((resolve) => setTimeout(resolve, TAKEN));
  } catch (error) {
    throw asUnsupported(error);
  } finally {
    if (before) await giveBack(connection, text, before);
  }
}

/** What was copied before is there again, if need be when the computer is back. */
async function giveBack(connection: Connection, text: string, before: string): Promise<void> {
  try {
    await connection.do({ type: "clipboard.set", text: before });
  } catch (error) {
    if (error instanceof Refused) return;
    const unsubscribe = link.subscribe(async () => {
      const next = computer();
      if (!next || next === connection) return;
      unsubscribe();
      // Somebody may have copied something else meanwhile.
      const now = await copied(next).catch(() => null);
      if (now === text) await next.do({ type: "clipboard.set", text: before }).catch(() => {});
    });
  }
}
