import type { RemoteSummary, View } from "../protocol/messages.ts";
import { computer } from "../state/link.ts";
import { sayWhy } from "../state/notice.ts";
import { read, write } from "../state/storage.ts";
import { Value } from "../state/value.ts";

/**
 * `own`: this device saved it and may change it. `unreviewed`: nobody approved it, but it
 * does no more than the device may do itself. Older agents know neither.
 */
type Entry = RemoteSummary & { own?: boolean; unreviewed?: boolean };

/** Kept from the last time, so that the list is there before the connection. */
export const remotes = new Value<Entry[]>(read<Entry[]>("remotes") ?? []);
/** What almost everybody needs is there from the beginning. */
const BASIC = ["own:mouse", "own:keyboard", "own:media"];
export const favourites = new Value<readonly string[]>(read<string[]>("starred") ?? [...BASIC, ...(read<string[]>("favourites") ?? [])]);

export async function refresh(): Promise<void> {
  const connection = computer();
  if (!connection) return;
  try {
    const list = await connection.ask({ type: "remotes.list" }, "remotes");
    remotes.set(list);
    write("remotes", list);
  } catch (error) {
    sayWhy(error);
  }
}

export function toggleFavourite(id: string): void {
  const now = favourites.get();
  favourites.set(now.includes(id) ? now.filter((other) => other !== id) : [...now, id]);
  write("starred", favourites.get());
}

const definitions = new Map<string, View>();

export const lastKnown = (id: string): View | null => definitions.get(id) ?? null;

export async function load(id: string): Promise<View | null> {
  const remote = await computer()?.ask({ type: "remotes.get", remote: id }, "remote");
  if (remote) definitions.set(id, remote);
  return remote ?? null;
}

const plain = (text: string) =>
  text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

/** Every word has to begin some word of the entry; case and accents do not matter. */
export function matches(query: string, ...texts: (string | undefined)[]): boolean {
  const words = plain(texts.join(" ")).split(/[^\p{L}\p{N}]+/u);
  return plain(query)
    .split(/\s+/)
    .every((part) => words.some((word) => word.startsWith(part)));
}

/** Favourites first, in the order in which they were chosen, then by name. */
export function sort<T extends { id: string; name: string }>(entries: T[], favourite: readonly string[]): T[] {
  const rank = (entry: T) => (favourite.includes(entry.id) ? favourite.indexOf(entry.id) : Infinity);
  return [...entries].sort((a, b) => (rank(a) === rank(b) ? a.name.localeCompare(b.name) : rank(a) - rank(b)));
}
