import type { ComponentChildren } from "preact";
import { useState } from "preact/hooks";
import { ticket } from "../link/ticket.ts";
import { useText } from "../state/text.ts";
import type { IconName } from "./icon.tsx";
import { Icon } from "./icon.tsx";

interface RowProps {
  name: string;
  /** Something about this one that differs from the others, not an explanation. */
  note?: string | false | undefined;
  picture?: ComponentChildren;
  current?: boolean | undefined;
  open?: boolean | undefined;
  onPress?: (() => void) | undefined;
  /** Buttons at the end of the line. */
  children?: ComponentChildren;
}

export function Row({ name, note, picture, current, open, onPress, children }: RowProps) {
  const inside = (
    <>
      {picture}
      <span class="list-text">
        <span>{name}</span>
        {note && <small>{note}</small>}
      </span>
    </>
  );
  return (
    <li>
      {onPress ? (
        <button type="button" class="list-main" aria-current={current || undefined} aria-expanded={open} onClick={onPress}>
          {inside}
        </button>
      ) : (
        <div class="list-main">{inside}</div>
      )}
      {children}
    </li>
  );
}

/** The last line of a list, which makes a new one. */
export function AddRow({ name, onPress }: { name: string; onPress(): void }) {
  const picture = (
    <span class="list-picture">
      <Icon name="plus" />
    </span>
  );
  return <Row name={name} picture={picture} onPress={onPress} />;
}

/** Picture of an application, or a plain sign where it has none. */
export function Picture({ url: given, instead }: { url?: string | null | undefined; instead: IconName }) {
  const url = ticket(given);
  const [broken, setBroken] = useState<string | null>(null);
  if (!url || broken === url) {
    return (
      <span class="list-picture">
        <Icon name={instead} />
      </span>
    );
  }
  return <img class="list-picture" src={url} alt="" loading="lazy" onError={() => setBroken(url)} />;
}

export function Search({ value, label, onChange }: { value: string; label?: string; onChange(value: string): void }) {
  const text = useText();
  return (
    <input
      type="search"
      class="search"
      aria-label={label ?? text.search}
      placeholder={label ?? text.search}
      enterkeyhint="search"
      autocomplete="off"
      value={value}
      onInput={(event) => onChange(event.currentTarget.value)}
    />
  );
}
