import { useEffect, useState } from "preact/hooks";
import { favourites, matches, refresh, remotes, sort, toggleFavourite } from "../remotes/catalogue.ts";
import { useTopic } from "../state/feed.ts";
import { link } from "../state/link.ts";
import type { Place } from "../state/route.ts";
import { visit } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { isAllowed, nameOf, offered } from "../tools/tools.ts";
import { canEdit } from "./editor.tsx";
import { Icon } from "../ui/icon.tsx";
import { Row, Search } from "../ui/list.tsx";

/** Below this a search is slower than looking. */
const SEARCH_FROM = 8;

interface Entry {
  id: string;
  name: string;
  note?: string | false;
  to: Place;
}

/** One plain list. What fits the application in use on the computer comes first. */
export function Remotes() {
  const text = useText();
  const { is } = useValue(link);
  const known = useValue(remotes);
  const favourite = useValue(favourites);
  const active = useTopic("active");
  const [query, setQuery] = useState("");
  useEffect(() => void refresh(), [is]);

  const own = offered().map((tool) => ({
    id: `own:${tool}`,
    name: nameOf(tool, text),
    description: text.toolWords[tool],
    ready: true,
    note: !isAllowed(tool) && text.notAllowed,
    to: `own/${tool}` as const,
  }));
  const written = known.map(({ id, name, description, approved }) => ({
    id,
    name,
    description,
    ready: approved,
    to: `remote/${id}` as const,
  }));
  const all = [...own, ...written];
  const found = sort(
    all.filter((entry) => matches(query, entry.name, entry.description)),
    favourite,
  );
  const fitting = query ? [] : found.filter((entry) => entry.ready && active?.remotes?.includes(entry.id));
  const rest = found.filter((entry) => !fitting.includes(entry));
  const waiting = rest.filter(({ ready }) => !ready);
  return (
    <div class="list-page">
      {all.length >= SEARCH_FROM && <Search value={query} onChange={setQuery} />}
      {fitting.length > 0 && (
        <section aria-label={text.inUse}>
          <h2 class="list-head">{active?.window?.app_name ?? text.inUse}</h2>
          <List entries={fitting} />
        </section>
      )}
      <List entries={rest.filter(({ ready }) => ready)} />
      {waiting.length > 0 && (
        <section aria-label={text.waitsForApproval}>
          <h2 class="list-head">{text.waitsForApproval}</h2>
          <List entries={waiting} />
        </section>
      )}
      {!query && is === "ready" && canEdit() && (
        <button type="button" class="link" onClick={() => visit("edit")}>
          {text.newRemote}
        </button>
      )}
      {found.length === 0 && is === "ready" && <p class="nothing">{query ? text.nothingFound : text.noRemotes}</p>}
    </div>
  );
}

function List({ entries }: { entries: Entry[] }) {
  const text = useText();
  const favourite = useValue(favourites);
  return (
    <ul class="list">
      {entries.map(({ id, name, note, to }) => {
        const starred = favourite.includes(id);
        return (
          <Row key={id} name={name} note={note} onPress={() => visit(to)}>
            <button
              type="button"
              class="round star"
              aria-label={text.favourite(name)}
              aria-pressed={starred}
              onClick={() => toggleFavourite(id)}
            >
              <Icon name={starred ? "starFill" : "star"} />
            </button>
          </Row>
        );
      })}
    </ul>
  );
}
