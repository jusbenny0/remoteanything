import { useEffect, useState } from "preact/hooks";
import { favourites, matches, refresh, remotes, sort, toggleFavourite } from "../remotes/catalogue.ts";
import { useTopic } from "../state/feed.ts";
import { link } from "../state/link.ts";
import { visit } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Icon } from "../ui/icon.tsx";

/** Below this a search is slower than looking. */
const SEARCH_FROM = 8;

interface Entry {
  id: string;
  name: string;
  approved: boolean;
}

/** One plain list. What fits the application in use on the computer comes first. */
export function Remotes() {
  const text = useText();
  const { is } = useValue(link);
  const all = useValue(remotes);
  const favourite = useValue(favourites);
  const active = useTopic("active");
  const [query, setQuery] = useState("");
  useEffect(() => void refresh(), [is]);

  const found = sort(
    all.filter((remote) => matches(query, remote.name, remote.description)),
    favourite,
  );
  const fitting = query ? [] : found.filter((remote) => active?.remotes?.includes(remote.id));
  const rest = found.filter((remote) => !fitting.includes(remote));
  return (
    <div class="list-page">
      {all.length >= SEARCH_FROM && (
        <input
          type="search"
          class="search"
          aria-label={text.search}
          placeholder={text.search}
          value={query}
          onInput={(event) => setQuery(event.currentTarget.value)}
        />
      )}
      {fitting.length > 0 && (
        <section aria-label={text.inUse}>
          <h2 class="list-head">{active?.window?.app_name ?? text.inUse}</h2>
          <List entries={fitting} />
        </section>
      )}
      <List entries={rest} />
      {found.length === 0 && is === "ready" && <p class="nothing">{query ? text.noMatch : text.noRemotes}</p>}
    </div>
  );
}

function List({ entries }: { entries: Entry[] }) {
  const text = useText();
  const favourite = useValue(favourites);
  return (
    <ul class="list">
      {entries.map(({ id, name, approved }) => {
        const starred = favourite.includes(id);
        return (
          <li key={id}>
            <button type="button" class="list-main" onClick={() => visit(`remote/${id}`)}>
              <span>{name}</span>
              {!approved && <small>{text.waitsForApproval}</small>}
            </button>
            <button
              type="button"
              class="round star"
              aria-label={text.favourite(name)}
              aria-pressed={starred}
              onClick={() => toggleFavourite(id)}
            >
              <Icon name={starred ? "starFill" : "star"} />
            </button>
          </li>
        );
      })}
    </ul>
  );
}
