import { useId, useState } from "preact/hooks";
import { matches } from "../remotes/catalogue.ts";
import { close, open } from "../state/route.ts";
import { Value, useValue } from "../state/value.ts";
import { Sheet } from "./dialog.tsx";
import { tick } from "./feel.ts";
import type { IconName } from "./icon.tsx";
import { Icon } from "./icon.tsx";
import { Search } from "./list.tsx";

export interface Option<K extends string = string> {
  value: K;
  label: string;
  /** Shown instead of the words, which stay for screen readers. */
  icon?: IconName;
}

interface Props<K extends string> {
  label: string;
  value: K;
  options: readonly Option<K>[];
  onChange(value: K): void;
  /** Nothing is chosen yet, and it has to be. */
  missing?: boolean;
}

/** Up to so many stand beside each other, more of them wait in a list. */
export const BESIDE = 3;
const SEARCH_FROM = 12;

/** What the list at the bottom is asked about. */
const asked = new Value<Props<string> | null>(null);

/** One of several. */
export function Pick<K extends string>(props: Props<K>) {
  return props.options.length <= BESIDE ? <Segments {...props} /> : <Opener {...props} />;
}

function Segments<K extends string>({ label, value, options, missing, onChange }: Props<K>) {
  const name = useId();
  return (
    <div class={missing ? "segments missing" : "segments"} role="radiogroup" aria-label={label} aria-invalid={missing}>
      {options.map((option) => (
        <label key={option.value}>
          <input
            type="radio"
            name={name}
            checked={option.value === value}
            onChange={() => {
              tick();
              onChange(option.value);
            }}
          />
          <span>{option.label}</span>
        </label>
      ))}
    </div>
  );
}

function Opener<K extends string>(props: Props<K>) {
  const { label, value, options, missing } = props;
  const chosen = options.find((option) => option.value === value);
  const shown = chosen?.label ?? "–";
  return (
    <button
      type="button"
      class={missing ? "pick missing" : "pick"}
      aria-haspopup="dialog"
      aria-invalid={missing}
      aria-label={`${label}: ${shown}`}
      onClick={() => {
        asked.set(props as unknown as Props<string>);
        open("pick");
      }}
    >
      {chosen?.icon ? <Icon name={chosen.icon} /> : <span>{shown}</span>}
      <Icon name="caretDown" />
    </button>
  );
}

/** The list itself. There is one for the whole page. */
export function PickSheet() {
  const about = useValue(asked);
  return (
    <Sheet name="pick" label={about?.label ?? ""}>
      {about && <List {...about} />}
    </Sheet>
  );
}

function List({ label, value, options, onChange }: Props<string>) {
  const [query, setQuery] = useState("");
  const drawn = options.some(({ icon }) => icon);
  const found = options.filter((option) => matches(query, option.label));
  // Tab leads to the chosen one, arrows to the others.
  const first = found.some((option) => option.value === value) ? value : found[0]?.value;
  return (
    <>
      {!drawn && options.length >= SEARCH_FROM && <Search value={query} onChange={setQuery} />}
      <div class={drawn ? "pick-list drawn" : "pick-list"} role="listbox" aria-label={label} onKeyDown={walk}>
        {found.map((option) => (
          <button
            key={option.value}
            type="button"
            role="option"
            aria-label={option.icon && option.label}
            aria-selected={option.value === value}
            tabIndex={option.value === first ? 0 : -1}
            autofocus={option.value === first}
            onClick={() => {
              tick();
              close();
              onChange(option.value);
            }}
          >
            {option.icon ? <Icon name={option.icon} /> : option.label}
          </button>
        ))}
      </div>
    </>
  );
}

function walk(event: KeyboardEvent & { currentTarget: HTMLElement }): void {
  const all = [...event.currentTarget.children] as HTMLElement[];
  const at = all.indexOf(document.activeElement as HTMLElement);
  const line = all.filter((one) => one.offsetTop === all[0]!.offsetTop).length;
  const to = {
    ArrowDown: at + line,
    ArrowUp: at - line,
    ArrowRight: at + 1,
    ArrowLeft: at - 1,
    Home: 0,
    End: all.length - 1,
  }[event.key];
  if (to === undefined) return;
  event.preventDefault();
  all[to]?.focus();
}
