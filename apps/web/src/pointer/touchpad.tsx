import { useEffect, useRef } from "preact/hooks";
import { whileHeld } from "../state/letgo.ts";
import { useText } from "../state/text.ts";
import { Gestures } from "./gestures.ts";
import { hand } from "./hand.ts";

const WHEEL_LINE = 40;

/** A surface that is the touchpad of the computer. Fills its parent. */
export function Touchpad() {
  const text = useText();
  const surface = useRef<HTMLDivElement>(null);
  useEffect(() => attach(surface.current!), []);
  return <div class="touchpad" ref={surface} role="application" aria-label={text.touchpad} />;
}

/** Listens without going through rendering: nothing may stand between finger and pointer. */
function attach(surface: HTMLElement): () => void {
  const gestures = new Gestures(hand);
  const marks = new Map<number, HTMLElement>();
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
    const mark = document.createElement("div");
    mark.className = "touchpad-finger";
    surface.append(mark);
    marks.set(event.pointerId, mark);
    follow(event);
    gestures.down(event.pointerId, event.clientX, event.clientY, event.timeStamp);
  });
  on("pointermove", (event) => {
    gestures.move(event.pointerId, event.clientX, event.clientY, event.timeStamp);
    follow(event);
  });
  on("pointerup", (event) => {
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
