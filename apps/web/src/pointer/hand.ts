import type { Connection } from "../link/connection.ts";
import { computer } from "../state/link.ts";
import { inTurn, outOfTurn } from "../state/turn.ts";
import { settings } from "../state/settings.ts";
import { tick } from "../ui/feel.ts";
import type { Hand } from "./gestures.ts";

/** Way of the fingers that turns a wheel by one notch. */
export const NOTCH = 42;

/**
 * Fingers on a touchpad, passed on to the computer without waiting for a frame.
 * What presses something waits for text before it, which would end up elsewhere.
 */
export const hand: Hand = {
  move(dx, dy) {
    const { pointerSpeed } = settings.get();
    computer()?.move(dx * pointerSpeed, dy * pointerSpeed);
  },
  scroll(dx, dy) {
    const { scrollSpeed, naturalScroll } = settings.get();
    const notches = (naturalScroll ? -scrollSpeed : scrollSpeed) / NOTCH;
    computer()?.scroll(dx * notches, dy * notches);
  },
  zoom(steps) {
    const send = (connection: Connection) => {
      connection.keyDown("ctrl");
      connection.scroll(0, -steps);
    };
    inTurn(computer(), send, ["key ctrl"]);
  },
  zoomDone() {
    outOfTurn(computer(), "key ctrl", (connection) => connection.keyUp("ctrl"));
  },
  click(button) {
    tick();
    inTurn(computer(), (connection) => connection.tell({ type: "pointer.button", button, action: "click" }));
  },
  press(button) {
    tick(16);
    inTurn(computer(), (connection) => connection.buttonDown(button), [button]);
  },
  release(button) {
    outOfTurn(computer(), button, (connection) => connection.buttonUp(button));
  },
};
