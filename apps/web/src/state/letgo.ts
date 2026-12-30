import { useEffect, useMemo } from "preact/hooks";

/**
 * Things that go on while a finger is down: a key, a drag, a repeated press.
 * They end with the finger, or earlier: with the page, the screen or the
 * connection. Then nobody else would tell them.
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

export interface Touch {
  /** The finger left as it should, so a tap counts. */
  lift?(): void;
  /** Called once and last, however it ended. */
  end?(): void;
}

interface Holding {
  onPointerDown(event: PointerEvent): void;
  onPointerUp(event: PointerEvent): void;
  onPointerCancel(event: PointerEvent): void;
  onLostPointerCapture(event: PointerEvent): void;
  onContextMenu(event: Event): void;
}

/**
 * For a button that does something from the touch until it is left. It belongs
 * to the first finger; others on it change nothing.
 */
export function useHold(begin: () => Touch): Holding {
  const hold = useMemo(() => new Hold(), []);
  hold.begin = begin;
  useEffect(() => () => hold.finish(false), [hold]);
  return hold.handlers;
}

class Hold {
  begin: () => Touch = () => ({});
  #finger: number | null = null;
  #touch: Touch | null = null;
  #forget = () => {};

  readonly handlers: Holding = {
    onPointerDown: (event) => {
      if (this.#finger !== null || event.button !== 0) return;
      this.#finger = event.pointerId;
      (event.currentTarget as Element).setPointerCapture(event.pointerId);
      this.#forget = whileHeld(() => this.finish(false));
      this.#touch = this.begin();
    },
    onPointerUp: (event) => this.#leave(event, true),
    onPointerCancel: (event) => this.#leave(event, false),
    onLostPointerCapture: (event) => this.#leave(event, false),
    onContextMenu: (event) => event.preventDefault(),
  };

  #leave(event: PointerEvent, properly: boolean): void {
    if (event.pointerId === this.#finger) this.finish(properly);
  }

  finish(properly: boolean): void {
    const touch = this.#touch;
    this.#finger = null;
    this.#touch = null;
    this.#forget();
    if (properly) touch?.lift?.();
    touch?.end?.();
  }
}
