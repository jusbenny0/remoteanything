import type { SurfaceHand } from "../pointer/surface.ts";
import type { Connection } from "../link/connection.ts";
import type { Button } from "../protocol/messages.ts";
import { NOTCH } from "../pointer/hand.ts";
import { computer } from "../state/link.ts";
import { inTurn, isWaiting, outOfTurn } from "../state/turn.ts";
import { settings } from "../state/settings.ts";
import { tick } from "../ui/feel.ts";
import type { Lens, Spot } from "./lens.ts";

const MOUSE: readonly Button[] = ["left", "middle", "right"];

/** Fingers on the picture itself: whatever they touch is what the computer gets. */
export class Direct implements SurfaceHand {
  readonly #lens: Lens;
  readonly #monitor: string;
  readonly #redraw: () => void;
  /** Where the gesture is, in the view. */
  #place: Spot = { x: 0, y: 0 };
  #dragging = false;
  /** The pointer is already where the page is being moved. */
  #there = false;

  constructor(lens: Lens, monitor: string, redraw: () => void) {
    this.#lens = lens;
    this.#monitor = monitor;
    this.#redraw = redraw;
  }

  begin(x: number, y: number): void {
    this.#place = { x, y };
    this.#there = false;
  }

  move(dx: number, dy: number): void {
    if (this.#dragging) {
      this.#place = { x: this.#place.x + dx, y: this.#place.y + dy };
      this.#point();
    } else if (this.#lens.zoom > 1) {
      this.#lens.pan(dx, dy);
      this.#redraw();
    } else this.scroll(dx, dy);
  }

  scroll(dx: number, dy: number): void {
    if (!this.#there) this.#point();
    this.#there = true;
    // The page goes with the finger here, whatever the touchpad is set to.
    const notches = -settings.get().scrollSpeed / NOTCH;
    computer()?.scroll(dx * notches, dy * notches);
  }

  pinch(factor: number, x: number, y: number): void {
    this.#lens.magnify(factor, { x, y });
    this.#redraw();
  }

  click(button: Button): void {
    if (!this.#lens.at(this.#place)) return;
    tick();
    this.#point();
    this.#here((connection) => connection.tell({ type: "pointer.button", button, action: "click" }));
  }

  press(button: Button): void {
    if (!this.#lens.at(this.#place)) return;
    tick(16);
    this.#dragging = true;
    this.#point();
    this.#here((connection) => connection.buttonDown(button));
  }

  release(button: Button): void {
    if (!this.#dragging) return;
    this.#dragging = false;
    this.#letGo(button);
  }

  /** A real mouse in front of the page does what it would do there. */
  mouse(event: PointerEvent, x: number, y: number): void {
    this.#place = { x, y };
    this.#there = false;
    const button = MOUSE[event.button];
    if (event.type === "pointerdown" && button && this.#lens.at(this.#place)) {
      this.#point();
      this.#here((connection) => connection.buttonDown(button));
    } else if (event.type === "pointermove") {
      if (event.buttons || this.#lens.at(this.#place)) this.#point();
    } else if (button) this.#letGo(button);
  }

  /** Happens at this place, even if text has to be written first and the pointer goes on meanwhile. */
  #here(send: (connection: Connection) => void): void {
    const { x, y } = this.#lens.near(this.#place);
    const isLate = isWaiting();
    inTurn(computer(), (connection) => {
      if (isLate) connection.moveTo(this.#monitor, x, y);
      send(connection);
    });
  }

  /** At once if the button is down, even while text waits. */
  #letGo(button: Button): void {
    const { x, y } = this.#lens.near(this.#place);
    let isLate = false;
    outOfTurn(computer(), button, (connection) => {
      if (isLate) connection.moveTo(this.#monitor, x, y);
      connection.buttonUp(button);
    });
    isLate = true;
  }

  #point(): void {
    const { x, y } = this.#lens.near(this.#place);
    computer()?.moveTo(this.#monitor, x, y);
  }
}
