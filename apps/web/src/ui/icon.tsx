import bolt from "@phosphor-icons/core/regular/lightning.svg";
import caretDown from "@phosphor-icons/core/regular/caret-down.svg";
import caretLeft from "@phosphor-icons/core/regular/caret-left.svg";
import close from "@phosphor-icons/core/regular/x.svg";
import computer from "@phosphor-icons/core/regular/desktop.svg";
import gauge from "@phosphor-icons/core/regular/gauge.svg";
import list from "@phosphor-icons/core/regular/list.svg";
import mouse from "@phosphor-icons/core/fill/mouse-fill.svg";
import settings from "@phosphor-icons/core/regular/gear-six.svg";

export const icons = { bolt, caretDown, caretLeft, close, computer, gauge, list, mouse, settings };
export type IconName = keyof typeof icons;

/** Decoration only: whatever it belongs to carries the name for screen readers. */
export function Icon({ name }: { name: IconName }) {
  return <span class="icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: icons[name] }} />;
}
