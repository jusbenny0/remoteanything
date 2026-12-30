import type { Connection } from "../link/connection.ts";
import { Refused } from "../protocol/messages.ts";
import { computer, link, session } from "../state/link.ts";
import { answered, enqueue, enqueueFirst, goesOn, sendsText } from "../state/turn.ts";

/** No layout of a keyboard has these. */
const PICTURE = /\p{Extended_Pictographic}|\p{Regional_Indicator}/u;
/** Characters that this computer has refused to type. */
const refused = new Set<string>();
/** Characters that this computer has typed as keys, on any connection. Only in memory: a text may be a password. */
const typed = new Set<string>();
/** Whoever types one of these has the others too. */
const ALIKE = [/[a-z .,]/i, /\d/];
const LEARNT_FROM = [/[a-z]/i, /\d/];
/** The application has taken the text by then. */
const TAKEN = 400;

const canPaste = (): boolean => session.has("clipboard") && session.allows("clipboard");

export const isPasted = (text: string): boolean =>
  canPaste() && (PICTURE.test(text) || [...text].some((character) => refused.has(character)));

const isKnown = (character: string): boolean =>
  typed.has(character) || ALIKE.some((alike, i) => alike.test(character) && [...typed].some((other) => LEARNT_FROM[i]!.test(other)));

const unknownIn = (text: string): string[] => [...new Set(text)].filter((character) => !isKnown(character));

/**
 * Whether the next step has to wait for this text. A character that was never
 * typed may be refused or need the clipboard, which is slower than keys.
 */
export const mustWait = (text: string): boolean => isPasted(text) || unknownIn(text).length > 0;

/**
 * Types a text, or puts it in through the clipboard if the keyboard layout lacks
 * a character. `fly` keeps a place until the computer has answered the keys.
 */
export async function type(
  connection: Connection,
  text: string,
  fly: (answer: Promise<void>) => Promise<void>,
): Promise<void> {
  if (isPasted(text)) {
    const before = await copied(connection);
    if (before) return paste(connection, text, before);
    // It may hold a picture, which could not be put back. Perhaps keys can do it after all.
  }
  const isAnswered = sendsText();
  goesOn(text.length);
  try {
    await fly(connection.do({ type: "text.type", text }));
    for (const character of text) typed.add(character);
  } catch (error) {
    if (!(error instanceof Refused) || error.code !== "unsupported_text") throw error;
    const [suspect, ...others] = unknownIn(text);
    // The layouts of the computer may have changed. Until it types again, what follows waits for its answer.
    typed.clear();
    if (!canPaste()) throw error;
    // Among several nobody knows which one it was.
    if (suspect && others.length === 0 && suspect > "\u007f") refused.add(suspect);
    const isPasted = pasteWithOthers(connection, text);
    isAnswered();
    await isPasted;
  } finally {
    isAnswered();
  }
}

/** Texts that were refused one after another, until they are put in together. */
interface Refusals {
  connection: Connection;
  text: string;
  isPasted: Promise<void>;
}

let refusals: Refusals | null = null;

/** Pasting takes long, so everything on its way that is refused as well goes in at once. */
function pasteWithOthers(connection: Connection, text: string): Promise<void> {
  if (refusals?.connection === connection) {
    refusals.text += text;
    return refusals.isPasted;
  }
  const mine: Refusals = { connection, text, isPasted: Promise.resolve() };
  mine.isPasted = enqueueFirst(async () => {
    await answered();
    if (refusals === mine) refusals = null;
    await paste(connection, mine.text, await copied(connection));
  });
  refusals = mine;
  return mine.isPasted;
}

/** The clipboard is only the way around; the person has to know what went wrong at first. */
const asUnsupported = (error: unknown): unknown =>
  error instanceof Refused ? new Refused("unsupported_text", error.message) : error;

/** The text in the clipboard. Empty if there is something else in it. */
async function copied(connection: Connection): Promise<string> {
  try {
    goesOn();
    return (await connection.ask({ type: "clipboard.get" }, "clipboard")).text ?? "";
  } catch (error) {
    throw asUnsupported(error);
  }
}

async function paste(connection: Connection, text: string, before: string): Promise<void> {
  try {
    goesOn();
    await connection.do({ type: "clipboard.set", text });
    goesOn();
    await connection.do({ type: "key.combo", keys: "ctrl+v" });
    goesOn();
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
    goesOn();
    await connection.do({ type: "clipboard.set", text: before });
  } catch (error) {
    if (!(error instanceof Refused)) void giveBackLater(connection, text, before);
  }
}

async function giveBackLater(old: Connection, text: string, before: string): Promise<void> {
  const next = await connectionAfter(old);
  // Pasting uses the clipboard as well.
  enqueue(async () => {
    try {
      // Somebody may have copied something else meanwhile.
      if ((await copied(next)) === text) await next.do({ type: "clipboard.set", text: before });
    } catch (error) {
      if (!(error instanceof Refused)) void giveBackLater(next, text, before);
    }
  });
}

/** The computer may be back before anybody noticed that it was gone. */
function connectionAfter(old: Connection): Promise<Connection> {
  return new Promise((resolve) => {
    const look = () => {
      const next = computer();
      if (!next || next === old) return false;
      resolve(next);
      return true;
    };
    if (look()) return;
    const unsubscribe = link.subscribe(() => {
      if (look()) unsubscribe();
    });
  });
}
