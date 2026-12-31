import { useEffect, useRef, useState } from "preact/hooks";
import { matches, sort } from "../remotes/catalogue.ts";
import type { CatalogueEntry as Entry } from "../protocol/messages.ts";
import { ready, refreshReady, setReady } from "../remotes/ready.ts";
import { inLanguage } from "../remotes/words.ts";
import { link } from "../state/link.ts";
import { language, useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Disc } from "../ui/disc.tsx";
import { Search } from "../ui/list.tsx";

/** Remotes that come with the agent, each with a switch. What cannot work here waits below. */
export function Ready() {
  const text = useText();
  const { is } = useValue(link);
  const known = useValue(ready);
  const [query, setQuery] = useState("");
  const pressed = useRef<Pressed | null>(null);
  useEffect(() => void (is === "ready" && refreshReady()), [is]);

  const say = (entry: Entry, words = "") => inLanguage(entry, language(), words);
  const found = sort(
    known
      .filter((entry) => {
        const { name, description } = entry;
        return matches(query, name, description, say(entry, name), say(entry, description));
      })
      .map((entry) => ({ ...entry, name: say(entry, entry.name) })),
    [],
  );
  // What is on has to be in sight, so that it can be switched off.
  const isUseful = ({ on, missing_programs }: Entry) => on || !missing_programs?.length;
  const others = found.filter((entry) => !isUseful(entry));
  return (
    <div class="list-page bare calm">
      <Search value={query} onChange={setQuery} />
      <List entries={found.filter(isUseful)} pressed={pressed} />
      {others.length > 0 && (
        <details
          class="more"
          key={query ? "found" : "all"}
          open={query !== ""}
          // It is the last line, so what it opens would lie below the screen.
          onToggle={({ currentTarget }) => !query && currentTarget.open && currentTarget.scrollIntoView()}
        >
          <summary>{text.programMissing}</summary>
          <List entries={others} pressed={pressed} />
        </details>
      )}
      {found.length === 0 && is === "ready" && query && <p class="nothing">{text.nothingFound}</p>}
    </div>
  );
}

/** The switch that has the focus, which may move to the other list. */
interface Pressed {
  id: string;
  /** Reached with a keyboard, so it has to be in sight. */
  visible: boolean;
}

interface ListProps {
  entries: Entry[];
  pressed: { current: Pressed | null };
}

function List({ entries, pressed }: ListProps) {
  return (
    <ul class="list">
      {entries.map((entry) => (
        <Switch key={entry.id} of={entry} pressed={pressed} />
      ))}
    </ul>
  );
}

function Switch({ of: { id, name, description, translations, on }, pressed }: { of: Entry; pressed: { current: Pressed | null } }) {
  /** What was asked for, until the computer has answered. */
  const [asked, setAsked] = useState<boolean | null>(null);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (pressed.current?.id !== id || document.activeElement !== document.body) return;
    const how = { preventScroll: !pressed.current.visible };
    input.current!.focus(how);
    // It went where nothing is seen until it is opened.
    if (document.activeElement !== input.current) input.current!.closest("details")?.querySelector("summary")?.focus(how);
  }, []);
  return (
    <li>
      <label class="list-main">
        <Disc id={id} />
        <span class="list-text">
          <span>{name}</span>
          {description && <small>{inLanguage({ translations }, language(), description)}</small>}
        </span>
        <input
          ref={input}
          type="checkbox"
          role="switch"
          aria-label={name}
          checked={asked ?? on}
          onChange={async (event) => {
            pressed.current = { id, visible: event.currentTarget.matches(":focus-visible") };
            const wanted = event.currentTarget.checked;
            setAsked(wanted);
            await setReady(id, wanted);
            setAsked(null);
          }}
        />
      </label>
    </li>
  );
}
