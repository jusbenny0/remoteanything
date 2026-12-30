import { computer } from "../state/link.ts";
import { settings } from "../state/settings.ts";
import { tick } from "../ui/feel.ts";
import type { Hand } from "./gestures.ts";
import { gain } from "./pace.ts";

/** Way of the fingers that turns a wheel by one notch. */
export const NOTCH = 42;

/**
 * Fingers on a touchpad, passed on to the computer without waiting for a frame
 * or for text before them: a late click would hit something else.
 */
export const hand: Hand = {
  move(dx, dy, speed) {
    const times = settings.get().pointerSpeed * gain(speed);
    computer()?.move(dx * times, dy * times);
  },
  scroll(dx, dy) {
    const { scrollSpeed, naturalScroll } = settings.get();
    const notches = (naturalScroll ? -scrollSpeed : scrollSpeed) / NOTCH;
    computer()?.scroll(dx * notches, dy * notches);
  },
  zoom(steps) {
    const connection = computer();
    connection?.keyDown("ctrl");
    connection?.scroll(0, -steps);
  },
  zoomDone() {
    computer()?.keyUp("ctrl");
  },
  click(button) {
    tick();
    computer()?.tell({ type: "pointer.button", button, action: "click" });
  },
  press(button) {
    tick(16);
    computer()?.buttonDown(button);
  },
  release(button) {
    computer()?.buttonUp(button);
  },
};

/** Way of the pointer for one degree, before the speed that the person chose. */
const DEGREE = 16;

/** The phone itself was turned, in degrees. */
export function point(right: number, down: number): void {
  const times = settings.get().airSpeed * DEGREE;
  computer()?.move(right * times, down * times);
}
