import type { Tab } from "../state/route.ts";
import { go, goToMouse, place } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { tick } from "./feel.ts";
import type { IconName } from "./icon.tsx";
import { Icon } from "./icon.tsx";

/** One touch away from anywhere. */
export function Dock() {
  const text = useText();
  const here = useValue(place);
  return (
    <nav class="dock">
      <div class="dock-places">
        <Entry to="keyboard" icon="keyboardFill" label={text.keyboard} />
        <Entry to="media" icon="mediaFill" label={text.media} />
        <Entry to="remotes" icon="remotesFill" label={text.remotes} />
      </div>
      <button
        type="button"
        class="dock-mouse"
        aria-label={text.mouse}
        aria-current={here === "mouse" ? "page" : undefined}
        onPointerDown={() => tick()}
        onClick={goToMouse}
      >
        <Icon name="mouse" />
      </button>
    </nav>
  );
}

function Entry({ to, icon, label }: { to: Tab; icon: IconName; label: string }) {
  const at = useValue(place);
  const here = at === to || (to === "remotes" && /^(remote|own|edit)\b/.test(at) && at !== "remotes");
  return (
    <button
      type="button"
      class="dock-place"
      aria-current={here ? "page" : undefined}
      onPointerDown={() => tick()}
      onClick={() => go(to)}
    >
      <Icon name={icon} />
      {label}
    </button>
  );
}
