import { useState } from "preact/hooks";
import { matches } from "../remotes/catalogue.ts";
import { say } from "../state/notice.ts";
import { useText } from "../state/text.ts";
import { Picture, Row, Search } from "../ui/list.tsx";
import { act } from "../state/act.ts";
import { useAnswer } from "./answer.ts";

export function start(id: string, name: string): void {
  // The computer answers once the application runs, which can take a while.
  say((text) => text.starts(name));
  void act({ type: "apps.start", app: id });
}

export function Apps() {
  const text = useText();
  const [apps] = useAnswer({ type: "apps.list" }, "apps");
  const [query, setQuery] = useState("");
  if (!apps) return null;
  const found = apps
    .filter((app) => matches(query, app.name, app.description, app.id))
    .sort((a, b) => a.name.localeCompare(b.name));
  return (
    <div class="list-page bare calm">
      <Search value={query} onChange={setQuery} />
      <ul class="list">
        {found.map(({ id, name, icon_url: icon }) => (
          <Row key={id} name={name} picture={<Picture url={icon} instead="app" />} onPress={() => start(id, name)} />
        ))}
      </ul>
      {found.length === 0 && <p class="nothing">{text.nothingFound}</p>}
    </div>
  );
}
