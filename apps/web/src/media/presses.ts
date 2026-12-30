/** One press, as far as the buttons on the screen go. */
const STEP = 0.05;
/** While it is held, smaller and often. */
const HELD = 0.02;
/** Milliseconds between two of those. The phone repeats a button faster than that. */
const PAUSE = 80;

/**
 * Turns the buttons of a phone into changes of the volume. One is on its way at
 * a time. Presses meanwhile add up, but holding does not, so it ends with the finger.
 */
export class Presses {
  readonly #send: (delta: number) => Promise<unknown>;
  readonly #now: () => number;
  #waiting = 0;
  #busy = false;
  #last = -Infinity;

  constructor(send: (delta: number) => Promise<unknown>, now = () => performance.now()) {
    this.#send = send;
    this.#now = now;
  }

  press(way: 1 | -1, held: boolean): void {
    if (held && (this.#busy || this.#now() - this.#last < PAUSE)) return;
    this.#waiting += way * (held ? HELD : STEP);
    if (!this.#busy) void this.#run();
  }

  async #run(): Promise<void> {
    this.#busy = true;
    try {
      for (;;) {
        const delta = Math.min(1, Math.max(-1, Math.round(this.#waiting * 100) / 100));
        this.#waiting = 0;
        if (delta === 0) return;
        this.#last = this.#now();
        await this.#send(delta);
      }
    } finally {
      this.#busy = false;
    }
  }
}
