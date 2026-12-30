import { useEffect, useRef, useState } from "preact/hooks";

/** A finger that has just left may come back, and one on its way cannot stop any more, in ms. */
const LIFTED = 500;
const LANDING = 400;

/**
 * What moves the lines below it when it changes. It waits while a finger is on the page, and
 * `isSudden` tells of a press that was meant for what has just moved away.
 */
export function useCalm<T>(value: T): [T, isSudden: () => boolean] {
  const [shown, setShown] = useState(value);
  const [touched, setTouched] = useState(false);
  const moved = useRef(-Infinity);
  useEffect(() => {
    if (touched || value === shown) return;
    moved.current = performance.now();
    setShown(value);
  }, [touched, value]);
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const down = () => {
      clearTimeout(timer);
      setTouched(true);
    };
    const up = (event: Event) => {
      if ("touches" in event && (event as TouchEvent).touches.length > 0) return;
      clearTimeout(timer);
      timer = setTimeout(() => setTouched(false), LIFTED);
    };
    // Scrolling ends the pointer but not the touch.
    const all: [string, (event: Event) => void][] = [["touchstart", down], ["touchend", up], ["touchcancel", up], ["mousedown", down], ["mouseup", up], ["blur", up]];
    for (const [name, listen] of all) addEventListener(name, listen, { passive: true });
    return () => {
      clearTimeout(timer);
      for (const [name, listen] of all) removeEventListener(name, listen);
    };
  }, []);
  return [shown, () => performance.now() - moved.current < LANDING];
}
