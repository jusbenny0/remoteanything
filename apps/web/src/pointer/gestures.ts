import type { Button } from "../protocol/messages.ts";

/** What the fingers do to the computer. Distances are in CSS pixels. */
export interface Hand {
  move(dx: number, dy: number): void;
  scroll(dx: number, dy: number): void;
  /** Steps of a wheel, positive is closer. `done` ends the gesture. */
  zoom(steps: number): void;
  zoomDone(): void;
  click(button: Button): void;
  press(button: Button): void;
  release(button: Button): void;
}

interface Finger {
  x: number;
  y: number;
}

type Doing =
  | "nothing"
  /** Fingers are down, and it could still become a tap, a hold or a movement. */
  | "waiting"
  | "moving"
  | "dragging"
  | "scrolling"
  | "zooming"
  /** The gesture is over but some fingers are still down. */
  | "leaving";

/** A finger that stays within this distance has not moved. */
const SLOP = 5;
const TWO_FINGER_SLOP = 8;
const PINCH_SLOP = 26;
const TAP_TIME = 260;
const HOLD_TIME = 380;
const PINCH_STEP = 36;
/** Scrolling goes on by itself above this speed, in pixels per millisecond. */
const FLING_FROM = 0.25;
const FLING_UNTIL = 0.02;
const FLING_SLOWING = 325;
const BUTTONS: readonly Button[] = ["left", "right", "middle"];

/**
 * Turns touches into gestures: tap, tap with two and three fingers, move, hold
 * and drag, scroll with two fingers, pinch. It knows nothing about the page, so
 * that it can be tested without one.
 */
export class Gestures {
  readonly #hand: Hand;
  readonly #fingers = new Map<number, Finger>();
  #doing: Doing = "nothing";
  #began = 0;
  #most = 0;
  #start: Finger = { x: 0, y: 0 };
  #startSpread = 0;
  #zoomed = 0;
  #hold: ReturnType<typeof setTimeout> | undefined;
  #speed = { x: 0, y: 0, at: 0 };
  #fling: number | undefined;

  constructor(hand: Hand) {
    this.#hand = hand;
  }

  get doing(): Doing {
    return this.#doing;
  }

  down(id: number, x: number, y: number, at: number): void {
    this.stopFling();
    this.#fingers.set(id, { x, y });
    const count = this.#fingers.size;
    if (count === 1) {
      this.#doing = "waiting";
      this.#began = at;
      this.#most = 1;
      this.#hold = setTimeout(() => this.#startDrag(), HOLD_TIME);
    } else if (this.#doing === "waiting" || this.#doing === "moving") {
      // A finger that joins a moving one starts to scroll, it does not tap.
      if (this.#doing === "moving") this.#began = -Infinity;
      clearTimeout(this.#hold);
      this.#doing = "waiting";
      this.#most = Math.max(this.#most, count);
    }
    this.#restart();
  }

  move(id: number, x: number, y: number, at: number): void {
    const finger = this.#fingers.get(id);
    if (!finger) return;
    const before = this.#centre();
    const dx = x - finger.x;
    const dy = y - finger.y;
    finger.x = x;
    finger.y = y;
    const centre = this.#centre();

    if (this.#doing === "waiting") this.#decide(centre);
    else if (this.#doing === "moving" || this.#doing === "dragging") this.#hand.move(dx, dy);
    else if (this.#doing === "scrolling") this.#scroll(centre.x - before.x, centre.y - before.y, at);
    else if (this.#doing === "zooming") this.#zoom();
  }

  up(id: number, at: number): void {
    if (!this.#fingers.delete(id)) return;
    const last = this.#fingers.size === 0;
    if (this.#doing === "dragging") {
      // Another finger may carry on, so that a drag can be longer than the phone.
      if (last) this.#hand.release("left");
    } else if (this.#doing === "scrolling") {
      this.#startFling(at);
      this.#doing = "leaving";
    } else if (this.#doing === "zooming") {
      this.#hand.zoomDone();
      this.#doing = "leaving";
    } else if (this.#doing === "waiting" && last && at - this.#began < TAP_TIME) {
      const button = BUTTONS[this.#most - 1];
      if (button) this.#hand.click(button);
    }
    if (last) {
      clearTimeout(this.#hold);
      this.#doing = "nothing";
    } else {
      this.#restart();
    }
  }

  /** The browser took the touch away, for a system gesture or a hidden page. */
  cancel(): void {
    clearTimeout(this.#hold);
    this.stopFling();
    if (this.#doing === "dragging") this.#hand.release("left");
    if (this.#doing === "zooming") this.#hand.zoomDone();
    this.#fingers.clear();
    this.#doing = "nothing";
  }

  stopFling(): void {
    if (this.#fling !== undefined) cancelAnimationFrame(this.#fling);
    this.#fling = undefined;
  }

  #decide(centre: Finger): void {
    const distance = Math.hypot(centre.x - this.#start.x, centre.y - this.#start.y);
    if (this.#fingers.size === 1) {
      // One finger that is left of two or three must not move the pointer.
      if (distance > SLOP) {
        clearTimeout(this.#hold);
        this.#doing = this.#most === 1 ? "moving" : "leaving";
      }
      return;
    }
    const spread = Math.abs(this.#spread() - this.#startSpread);
    if (this.#fingers.size === 2 && spread > PINCH_SLOP && spread > distance * 1.5) {
      this.#doing = "zooming";
      this.#zoomed = 0;
      this.#startSpread = this.#spread();
    } else if (distance > TWO_FINGER_SLOP) {
      this.#doing = "scrolling";
      this.#speed = { x: 0, y: 0, at: 0 };
    }
  }

  #startDrag(): void {
    if (this.#doing !== "waiting" || this.#fingers.size !== 1) return;
    this.#doing = "dragging";
    this.#hand.press("left");
  }

  #scroll(dx: number, dy: number, at: number): void {
    this.#hand.scroll(dx, dy);
    const time = Math.max(1, at - this.#speed.at);
    const fresh = Math.min(1, time / 40);
    // Each finger reports its own half of the way, hence the smoothing.
    this.#speed = {
      x: this.#speed.x * (1 - fresh) + (dx / time) * fresh,
      y: this.#speed.y * (1 - fresh) + (dy / time) * fresh,
      at,
    };
  }

  #zoom(): void {
    const steps = Math.trunc((this.#spread() - this.#startSpread) / PINCH_STEP);
    if (steps !== this.#zoomed) this.#hand.zoom(steps - this.#zoomed);
    this.#zoomed = steps;
  }

  #startFling(at: number): void {
    let { x, y } = this.#speed;
    if (at - this.#speed.at > 60 || Math.hypot(x, y) < FLING_FROM) return;
    let before = performance.now();
    const step = (now: number) => {
      const time = Math.min(50, now - before);
      before = now;
      this.#hand.scroll(x * time, y * time);
      const slower = Math.exp(-time / FLING_SLOWING);
      x *= slower;
      y *= slower;
      this.#fling = Math.hypot(x, y) > FLING_UNTIL ? requestAnimationFrame(step) : undefined;
    };
    this.#fling = requestAnimationFrame(step);
  }

  /** Measures from where the fingers are now. */
  #restart(): void {
    this.#start = this.#centre();
    this.#startSpread = this.#spread();
  }

  #centre(): Finger {
    let x = 0;
    let y = 0;
    for (const finger of this.#fingers.values()) {
      x += finger.x;
      y += finger.y;
    }
    const count = this.#fingers.size || 1;
    return { x: x / count, y: y / count };
  }

  #spread(): number {
    const [a, b] = this.#fingers.values();
    return a && b ? Math.hypot(a.x - b.x, a.y - b.y) : 0;
  }
}
