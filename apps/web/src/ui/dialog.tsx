import type { ComponentChildren } from "preact";
import { useLayoutEffect, useRef } from "preact/hooks";
import type { Overlay } from "../state/route.ts";
import { close, overlay } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Icon } from "./icon.tsx";

interface Props {
  name: Overlay;
  label: string;
  class: string;
  children: ComponentChildren;
}

/** Something above the page. Escape, Back and a touch beside it close it. */
export function Dialog({ name, label, class: className, children }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const isOpen = useValue(overlay) === name;
  // Together with what is in it: an empty one would still take the next touch.
  useLayoutEffect(() => {
    if (isOpen) dialog.current!.showModal();
    else dialog.current!.close();
  }, [isOpen]);
  return (
    <dialog
      ref={dialog}
      class={className}
      aria-label={label}
      onCancel={(event) => {
        event.preventDefault();
        close();
      }}
      onClick={(event) => event.target === dialog.current && close()}
    >
      {isOpen && children}
    </dialog>
  );
}

interface SheetProps extends Omit<Props, "class"> {
  /** There is nothing to choose, so it begins at the title and not at a button. */
  isRead?: boolean;
}

/** A small page from the bottom edge, in the middle of a large screen. */
export function Sheet({ name, label, isRead = false, children }: SheetProps) {
  const text = useText();
  return (
    <Dialog name={name} label={label} class="sheet">
      <div class="sheet-body">
        <header class="sheet-head">
          <h2 {...(isRead && { tabIndex: -1, autofocus: true })}>{label}</h2>
          <button type="button" class="round" aria-label={text.close} onClick={close}>
            <Icon name="close" />
          </button>
        </header>
        {children}
      </div>
    </Dialog>
  );
}
