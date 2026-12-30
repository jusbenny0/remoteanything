import { useRef } from "preact/hooks";
import { link, session } from "../state/link.ts";
import type { Tab } from "../state/route.ts";
import { go, open, parentOf, place, sectionOf } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Dialog } from "./dialog.tsx";
import type { IconName } from "./icon.tsx";
import { Icon } from "./icon.tsx";

/** Always visible where there is room for it. */
export function Menu() {
  const text = useText();
  const here = useValue(place);
  return (
    <>
      <nav class="menu menu-fixed" aria-label={text.menu}>
        <Entries />
      </nav>
      <Dialog name="menu" label={text.menu} class="menu menu-drawer">
        <Entries />
      </Dialog>
      {!parentOf(here) && <Edge />}
    </>
  );
}

function Entries() {
  const text = useText();
  const { is } = useValue(link);
  const name = session.computer?.name ?? text.computer;
  return (
    <>
      <button
        type="button"
        class="menu-computer"
        aria-label={`${text.computers}: ${name}, ${is === "ready" ? text.connected : text.notConnected}`}
        onClick={() => go("computers")}
      >
        <Icon name="computer" />
        <span class="menu-computer-name">{name}</span>
        <Icon name="caretDown" />
      </button>
      <div class="menu-entries">
        <Place icon="remotes" label={text.remotes} to="remotes" />
        <Place icon="computer" label={text.computers} to="computers" />
        <Place icon="bolt" label={text.actions} to="actions" />
        <button type="button" class="menu-entry" onClick={() => open("settings")}>
          <Icon name="settings" />
          {text.settings}
        </button>
      </div>
    </>
  );
}

function Place({ icon, label, to }: { icon: IconName; label: string; to: Tab }) {
  const here = sectionOf(useValue(place)) === to;
  return (
    <button type="button" class="menu-entry" aria-current={here ? "page" : undefined} onClick={() => go(to)}>
      <Icon name={icon} />
      {label}
    </button>
  );
}

/** A pull from the left edge opens the menu. Android may keep that for itself, hence the button. */
function Edge() {
  const from = useRef(0);
  return (
    <div
      class="menu-edge"
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        from.current = event.clientX;
      }}
      onPointerMove={(event) => {
        if (!event.currentTarget.hasPointerCapture(event.pointerId) || event.clientX - from.current < 32) return;
        event.currentTarget.releasePointerCapture(event.pointerId);
        open("menu");
      }}
    />
  );
}
