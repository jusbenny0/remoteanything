import { useEffect, useState } from "preact/hooks";
import { matches, sort } from "../remotes/catalogue.ts";
import type { CatalogueEntry as Entry } from "../protocol/messages.ts";
import { ready, refreshReady, setReady } from "../remotes/ready.ts";
import { inLanguage } from "../remotes/words.ts";
import { link } from "../state/link.ts";
import { language, useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Search } from "../ui/list.tsx";

/** Remotes that come with the agent, each with a switch. What cannot work here waits below. */
export function Ready() {
  const text = useText();
  const { is } = useValue(link);
  const known = useValue(ready);
  const [query, setQuery] = useState("");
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
    <div class="list-page">
      <Search value={query} onChange={setQuery} />
      <List entries={found.filter(isUseful)} />
      {others.length > 0 && (
        <details
          class="more"
          key={query ? "found" : "all"}
          open={query !== ""}
          // It is the last line, so what it opens would lie below the screen.
          onToggle={({ currentTarget }) => !query && currentTarget.open && currentTarget.scrollIntoView()}
        >
          <summary>{text.programMissing}</summary>
          <List entries={others} />
        </details>
      )}
      {found.length === 0 && is === "ready" && query && <p class="nothing">{text.nothingFound}</p>}
    </div>
  );
}

function List({ entries }: { entries: Entry[] }) {
  return (
    <ul class="list">
      {entries.map((entry) => (
        <Switch key={entry.id} of={entry} />
      ))}
    </ul>
  );
}

function Switch({ of: { id, name, on } }: { of: Entry }) {
  /** What was asked for, until the computer has answered. */
  const [asked, setAsked] = useState<boolean | null>(null);
  return (
    <li>
      <label class="row">
        <span>{name}</span>
        <input
          type="checkbox"
          role="switch"
          checked={asked ?? on}
          onChange={async (event) => {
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
