import { useRef } from "preact/hooks";
import { link, session } from "../state/link.ts";
import type { Overlay, Tab } from "../state/route.ts";
import { go, open, place } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Dialog } from "./dialog.tsx";
import type { IconName } from "./icon.tsx";
import { Icon } from "./icon.tsx";

/** Everything that is not a remote. Always visible where there is room for it. */
export function Menu() {
  const text = useText();
  return (
    <>
      <nav class="menu menu-fixed" aria-label={text.menu}>
        <Entries />
      </nav>
      <Dialog name="menu" label={text.menu} class="menu menu-drawer">
        <Entries />
      </Dialog>
      <Edge />
    </>
  );
}

function Entries() {
  const text = useText();
  const state = useValue(link);
  const connected = state.is === "ready";
  return (
    <>
      <button type="button" class="menu-computer" onClick={() => open("computer")}>
        <span class={connected ? "lamp on" : "lamp"} />
        <span class="menu-computer-name">
          {session.computer?.name}
          <small>{connected ? text.connected : text.notConnected}</small>
        </span>
        <Icon name="caretDown" />
      </button>
      <Place icon="remotes" label={text.remotes} to="remotes" />
      <Place icon="computer" label={text.computers} to="computers" />
      <Place icon="bolt" label={text.actions} to="actions" />
      <Entry icon="settings" label={text.settings} opens="settings" />
      <Entry icon="gauge" label={text.status} opens="status" />
    </>
  );
}

function Place({ icon, label, to }: { icon: IconName; label: string; to: Tab }) {
  const here = useValue(place) === to;
  return (
    <button type="button" class="menu-entry" aria-current={here ? "page" : undefined} onClick={() => go(to)}>
      <Icon name={icon} />
      {label}
    </button>
  );
}

function Entry({ icon, label, opens }: { icon: IconName; label: string; opens: Overlay }) {
  return (
    <button type="button" class="menu-entry" onClick={() => open(opens)}>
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
