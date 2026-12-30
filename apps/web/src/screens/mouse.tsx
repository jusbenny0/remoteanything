import { hand } from "../pointer/hand.ts";
import { Touchpad } from "../pointer/touchpad.tsx";
import type { Button } from "../protocol/messages.ts";
import { useHold } from "../state/letgo.ts";
import { settings } from "../state/settings.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";

export function Mouse() {
  const text = useText();
  const { mouseButtons } = useValue(settings);
  return (
    <div class="mouse">
      <Touchpad />
      {mouseButtons && (
        <div class="mouse-buttons">
          <MouseButton button="left" label={text.leftButton} />
          <MouseButton button="right" label={text.rightButton} />
        </div>
      )}
    </div>
  );
}

/** Down with the finger and up with it, so that a second finger can drag. */
function MouseButton({ button, label }: { button: Button; label: string }) {
  const hold = useHold(() => {
    hand.press(button);
    return { end: () => hand.release(button) };
  });
  return (
    <button
      type="button"
      class="mouse-button"
      {...hold}
      // Without a finger: a keyboard or a screen reader.
      onClick={(event) => event.detail === 0 && hand.click(button)}
    >
      {label}
    </button>
  );
}
