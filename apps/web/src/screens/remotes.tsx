import { useEffect, useState } from "preact/hooks";
import { favourites, matches, refresh, remotes, sort } from "../remotes/catalogue.ts";
import { isFromHere } from "../remotes/own.ts";
import { inLanguage } from "../remotes/words.ts";
import { useTopic } from "../state/feed.ts";
import { link, session } from "../state/link.ts";
import type { Place } from "../state/route.ts";
import { visit } from "../state/route.ts";
import { useKeptScroll } from "../state/scroll.ts";
import { language, useText } from "../state/text.ts";
import { update, updating, useStatus } from "../state/update.ts";
import { useValue } from "../state/value.ts";
import { nameOf, offered } from "../tools/tools.ts";
import { useCalm } from "../ui/calm.ts";
import { Disc } from "../ui/disc.tsx";
import { Icon } from "../ui/icon.tsx";
import { Row, Search } from "../ui/list.tsx";
import { Star } from "../ui/star.tsx";

interface Entry {
  id: string;
  icon?: string | null | undefined;
  name: string;
  /** What it is for, or what it lacks. */
  note: string;
  /** Other words by which people look for it. */
  words?: string;
  ready: boolean;
  waits?: boolean;
  /** Kept aside, unless chosen or looked for. */
  extra?: boolean | undefined;
  to: Place;
}

/** The first page: everything that this device can be. */
export function Remotes() {
  const text = useText();
  const { is } = useValue(link);
  const status = useStatus();
  const isUpdating = useValue(updating);
  const newer = useValue(update)?.available;
  const known = useValue(remotes);
  const favourite = useValue(favourites);
  const active = useTopic("active");
  const [query, setQuery] = useState("");
  useEffect(() => void refresh(), [is]);

  const basic = (["mouse", "keyboard", "media"] as const).map(
    (place): Entry => ({ id: `own:${place}`, name: text[place], note: text.about[place], ready: true, to: place }),
  );
  const own = offered().map(
    (tool): Entry => ({
      id: `own:${tool}`,
      name: nameOf(tool, text),
      note: text.about[tool],
      words: text.toolWords[tool],
      ready: true,
      to: `own/${tool}`,
    }),
  );
  const written = known.map((remote): Entry => {
    const about = inLanguage(remote, language(), remote.description ?? "");
    const lacks = !!remote.missing_programs?.length;
    return {
      id: remote.id,
      icon: remote.icon,
      name: inLanguage(remote, language(), remote.name),
      note: !remote.approved ? text.notAllowed : lacks ? text.programMissing : about,
      words: `${remote.name} ${remote.description ?? ""} ${about}`,
      ready: remote.approved && !lacks,
      waits: !remote.approved && (remote.own || isFromHere(remote.id)),
      extra: remote.extra && !favourite.includes(remote.id),
      to: `remote/${remote.id}`,
    };
  });
  const found = sort(
    // What cannot be used yet is there for those who look for it.
    [...basic, ...own, ...written].filter((entry) =>
      query ? matches(query, entry.name, entry.note, entry.words) : entry.ready || entry.waits,
    ),
    favourite,
  );
  const starred = query ? [] : found.filter(({ id, ready }) => ready && favourite.includes(id));
  const aside = query ? [] : found.filter((entry) => entry.extra);
  const rest = found.filter((entry) => !starred.includes(entry) && !aside.includes(entry));
  // What belongs to the application in use on the computer. It keeps its line below as well.
  const fitting = sort(written, favourite).find(({ id, ready, extra }) => ready && !extra && active?.remotes?.includes(id));
  const [inUse, isSudden] = useCalm(fitting?.id);
  const scroll = useKeptScroll("remotes", !query);
  const first = query ? [] : written.filter(({ id }) => id === inUse);
  return (
    <div class="list-page home" {...scroll} onClickCapture={(event) => event.detail > 0 && isSudden() && event.stopPropagation()}>
      <div class="home-search">
        <Icon name="search" />
        <Search value={query} label={text.searchRemotes} onChange={setQuery} />
      </div>
      {!query && (
        <button type="button" class="card home-computer" onClick={() => visit("computers")}>
          <span class={is === "ready" ? "home-state on" : "home-state"}>
            <Icon name={is === "ready" ? "check" : "computer"} />
          </span>
          <span class="list-text">
            <span>{session.computer?.name ?? text.computer}</span>
            <small>{status}</small>
          </span>
          <Icon name="caretUpDown" />
        </button>
      )}
      {!query && newer && !isUpdating && (
        <button type="button" class="home-newer" onClick={() => visit("settings")}>
          <Icon name="down" />
          {text.newVersion(newer.version)}
        </button>
      )}
      <List label={text.inUse} entries={first} />
      <List head={text.favourites} entries={starred} />
      <List head={query ? undefined : text.allRemotes} entries={rest} />
      {aside.length > 0 && (
        <details
          class="more"
          // It is the last line, so what it opens would lie below the screen.
          onToggle={({ currentTarget }) => currentTarget.open && currentTarget.scrollIntoView()}
        >
          <summary>{text.moreRemotes}</summary>
          <List label={text.moreRemotes} entries={aside} />
        </details>
      )}
      {found.length === 0 && <p class="nothing">{text.nothingFound}</p>}
    </div>
  );
}

interface ListProps {
  head?: string | undefined;
  /** Instead of a head, for those who do not see where it stands. */
  label?: string;
  entries: Entry[];
}

function List({ head, label, entries }: ListProps) {
  const favourite = useValue(favourites);
  if (!entries.length) return null;
  return (
    <section aria-label={head ?? label}>
      {head && <h2 class="list-head">{head}</h2>}
      <ul class="list">
        {entries.map(({ id, icon, name, note, ready, to }) => (
          <Row key={id} name={name} note={note} picture={<Disc id={id} icon={icon} />} onPress={() => visit(to)}>
            {ready && !label && favourite.includes(id) && <Star id={id} name={name} />}
          </Row>
        ))}
      </ul>
    </section>
  );
}
