import type { RefObject } from "preact";
import { useLayoutEffect, useRef } from "preact/hooks";

const kept = new Map<string, number>();

/** A list that is where it was when somebody comes back to it. What is found by a search begins at the top. */
export function useKeptScroll(name: string, isWhole: boolean): { ref: RefObject<HTMLDivElement | null>; onScroll: () => void } {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (isWhole) ref.current!.scrollTop = kept.get(name) ?? 0;
  }, [isWhole]);
  const onScroll = () => {
    // The last report may come after the list is gone.
    if (isWhole && ref.current) kept.set(name, ref.current.scrollTop);
  };
  return { ref, onScroll };
}
