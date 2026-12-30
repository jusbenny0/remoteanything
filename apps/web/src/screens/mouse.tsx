import { canPoint, follow } from "../pointer/air.ts";
import { hand } from "../pointer/hand.ts";
import { Touchpad } from "../pointer/touchpad.tsx";
import type { Button } from "../protocol/messages.ts";
import { useHold } from "../state/letgo.ts";
import { settings } from "../state/settings.ts";
import { useText } from "../state/text.ts";
import { tick } from "../ui/feel.ts";
import { useValue } from "../state/value.ts";

export function Mouse() {
  const text = useText();
  const { mouseButtons, airMouse } = useValue(settings);
  return (
    <div class="mouse">
      <Touchpad />
      {airMouse && canPoint && <Air />}
      {mouseButtons && (
        <div class="mouse-buttons">
          <MouseButton button="left" label={text.leftButton} />
          <MouseButton button="right" label={text.rightButton} />
        </div>
      )}
    </div>
  );
}

/** Way of the pointer for one degree, before the speed that the person chose. */
const DEGREE = 16;

/** While it is held, the pointer goes where the phone points. */
function Air() {
  const text = useText();
  const hold = useHold(() => {
    tick();
    return { end: follow((right, down) => hand.move(right * DEGREE, down * DEGREE)) };
  });
  return (
    <div class="mouse-buttons air">
      <button type="button" class="mouse-button" {...hold}>
        {text.airHold}
      </button>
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
