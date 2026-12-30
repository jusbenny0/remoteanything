/** How quickly the pace follows the finger, in ms. Smooths the steps in which a screen reports it. */
const FOLLOWS = 20;

/**
 * How fast fingers go right now, in pixels per millisecond. It comes from the
 * times of the events, so a screen that reports twice as often changes nothing.
 */
export class Pace {
  #speed = 0;
  #way = 0;

  get speed(): number {
    return this.#speed;
  }

  /** A finger went this far in this time. Several reports may carry the same time. */
  add(way: number, time: number): void {
    this.#way += way;
    if (time <= 0) return;
    const fresh = 1 - Math.exp(-time / FOLLOWS);
    this.#speed += (this.#way / time - this.#speed) * fresh;
    this.#way = 0;
  }

  reset(): void {
    this.#speed = 0;
    this.#way = 0;
  }
}

const SLOWEST = 0.7;
const FASTEST = 4;
const GROWTH = 1.35;

/** What the way of a finger is multiplied by: slow is exact, a flick crosses a large screen. */
export const gain = (speed: number): number => Math.min(FASTEST, SLOWEST + GROWTH * speed);
