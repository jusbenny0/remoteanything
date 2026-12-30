import { whileHeld } from "../state/letgo.ts";
import type { Hand } from "./gestures.ts";
import { Gestures } from "./gestures.ts";

const WHEEL_LINE = 40;

export interface SurfaceHand extends Hand {
  /** The first finger touches this place of the surface. */
  begin?(x: number, y: number): void;
  /** Takes a real mouse, which otherwise counts as a finger. */
  mouse?(event: PointerEvent, x: number, y: number): void;
}

/** Listens without going through rendering: nothing may stand between finger and pointer. */
export function attach(surface: HTMLElement, hand: SurfaceHand): () => void {
  const gestures = new Gestures(hand);
  const marks = new Map<number, HTMLElement>();
  const isMouse = (event: PointerEvent) => event.pointerType === "mouse" && hand.mouse !== undefined;
  const listening = new AbortController();

  const follow = (event: PointerEvent) => {
    const mark = marks.get(event.pointerId);
    if (mark) mark.style.transform = `translate(${event.offsetX}px, ${event.offsetY}px)`;
  };
  const lift = (event: PointerEvent) => {
    marks.get(event.pointerId)?.remove();
    marks.delete(event.pointerId);
  };
  const on = <K extends keyof HTMLElementEventMap>(name: K, listener: (event: HTMLElementEventMap[K]) => void) =>
    surface.addEventListener(name, listener, { signal: listening.signal, passive: false });

  on("pointerdown", (event) => {
    surface.setPointerCapture(event.pointerId);
    if (isMouse(event)) return hand.mouse!(event, event.offsetX, event.offsetY);
    if (marks.size === 0) hand.begin?.(event.offsetX, event.offsetY);
    const mark = document.createElement("div");
    mark.className = "touchpad-finger";
    surface.append(mark);
    marks.set(event.pointerId, mark);
    follow(event);
    gestures.down(event.pointerId, event.offsetX, event.offsetY, event.timeStamp);
  });
  on("pointermove", (event) => {
    if (isMouse(event)) return hand.mouse!(event, event.offsetX, event.offsetY);
    gestures.move(event.pointerId, event.offsetX, event.offsetY, event.timeStamp);
    follow(event);
  });
  on("pointerup", (event) => {
    if (isMouse(event)) return hand.mouse!(event, event.offsetX, event.offsetY);
    gestures.up(event.pointerId, event.timeStamp);
    lift(event);
  });
  on("pointercancel", (event) => {
    gestures.cancel();
    lift(event);
  });
  // Otherwise the browser prepares to scroll all the same, and after a quick
  // movement it takes the next tap, on whatever button, for the end of that.
  on("touchstart", (event) => event.preventDefault());
  // A text field that is being written into keeps the keyboard of the phone open.
  on("mousedown", (event) => event.preventDefault());
  on("contextmenu", (event) => event.preventDefault());
  // The page in front of a real mouse or touchpad.
  on("wheel", (event) => {
    event.preventDefault();
    const unit = event.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? 1 : WHEEL_LINE;
    hand.scroll(-event.deltaX * unit, -event.deltaY * unit);
  });

  const letGo = () => {
    gestures.cancel();
    for (const mark of marks.values()) mark.remove();
    marks.clear();
  };
  const detached = whileHeld(letGo);
  return () => {
    detached();
    listening.abort();
    letGo();
  };
}
