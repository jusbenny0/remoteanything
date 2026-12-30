/**
 * Things that go on while a finger is down: a drag, a repeated key. When the
 * page loses sight of the finger they have to stop at once, and nobody else
 * would tell them.
 */
const going = new Set<() => void>();

/** Registers what ends it. The result takes that back. */
export function whileHeld(stop: () => void): () => void {
  going.add(stop);
  return () => going.delete(stop);
}

export function letGo(): void {
  for (const stop of [...going]) stop();
}
