import { useEffect, useRef } from "preact/hooks";
import { useText } from "../state/text.ts";
import { hand } from "./hand.ts";
import { attach } from "./surface.ts";

/** A surface that is the touchpad of the computer. Fills its parent. */
export function Touchpad() {
  const text = useText();
  const surface = useRef<HTMLDivElement>(null);
  useEffect(() => attach(surface.current!, hand), []);
  return <div class="touchpad" ref={surface} role="application" aria-label={text.touchpad} />;
}
