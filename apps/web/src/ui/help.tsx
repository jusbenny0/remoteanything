import { canLink } from "../screens/actions.tsx";
import { isClose } from "../screen/lens.ts";
import { link, session } from "../state/link.ts";
import type { Place } from "../state/route.ts";
import { place } from "../state/route.ts";
import { settings } from "../state/settings.ts";
import type { Text } from "../state/text.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Sheet } from "./dialog.tsx";
import type { IconName } from "./icon.tsx";
import { Icon } from "./icon.tsx";

type Line = [icon: IconName, of: keyof Text["gestures"]];

const MOUSE: Line[] = [
  ["leftClick", "tap"],
  ["rightClick", "tapTwo"],
  ["middleClick", "tapThree"],
  ["grab", "hold"],
  ["wheel", "scroll"],
  ["zoomIn", "pinch"],
];

const SCREEN: Line[] = [
  ["leftClick", "tap"],
  ["rightClick", "tapTwo"],
  ["grab", "hold"],
  ["wheel", "drag"],
  ["zoomIn", "pinch"],
];

const CLOSE: Line[] = [
  ["leftClick", "tap"],
  ["rightClick", "tapTwo"],
  ["grab", "hold"],
  ["move", "pan"],
  ["wheel", "scroll"],
  ["zoomOut", "pinchBack"],
];

function linesOf(here: Place): Line[] {
  switch (here) {
    case "mouse":
      return MOUSE;
    case "own/screen":
      if (!session.allows("input")) return [];
      if (!session.has("point")) return MOUSE;
      return isClose.get() ? CLOSE : SCREEN;
    case "keyboard": {
      const latch: Line[] = [["tap", "tapKey"], ["grab", "holdKey"]];
      return settings.get().fullKeyboard
        ? [...latch, ["phone", "phoneKeyboard"]]
        : [...latch, ["pointer", "pad"], ["keyboard", "wholeKeyboard"]];
    }
    case "actions":
      return [["tap", "run"], ...(canLink() ? [["edit", "share"] as Line] : []), ["plus", "add"]];
    case "edit":
      return [["tap", "editOne"], ["right", "arrange"]];
    default:
      return [];
  }
}

/** What cannot be seen on a screen. Most have nothing like that. */
export const helpFor = (here: Place, text: Text) =>
  linesOf(here).map(([icon, of]) => ({ icon, how: text.gestures[of][0], what: text.gestures[of][1] }));

export function Help() {
  const text = useText();
  const here = useValue(place);
  // They decide about the lines.
  useValue(link);
  useValue(settings);
  useValue(isClose);
  return (
    <Sheet name="help" label={text.help} isRead>
      <ul class="group help">
        {helpFor(here, text).map(({ icon, how, what }) => (
          <li key={how}>
            <Icon name={icon} />
            <p>
              <span>{how}</span> <span>{what}</span>
            </p>
          </li>
        ))}
      </ul>
    </Sheet>
  );
}
