import { go, place } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { tick } from "./feel.ts";
import { Icon } from "./icon.tsx";

/** One touch away from anywhere. */
export function Dock() {
  const text = useText();
  const here = useValue(place);
  return (
    <nav class="dock">
      <button
        type="button"
        class="dock-mouse"
        aria-label={text.mouse}
        aria-current={here === "mouse" ? "page" : undefined}
        onPointerDown={() => tick()}
        onClick={() => go("mouse")}
      >
        <Icon name="mouse" />
      </button>
    </nav>
  );
}
