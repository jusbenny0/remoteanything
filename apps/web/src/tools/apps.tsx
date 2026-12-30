import { useState } from "preact/hooks";
import { matches } from "../remotes/catalogue.ts";
import { say } from "../state/notice.ts";
import { useText } from "../state/text.ts";
import { Picture, Row, Search } from "../ui/list.tsx";
import { act, useAnswer } from "./answer.ts";

export function Apps() {
  const text = useText();
  const [apps] = useAnswer({ type: "apps.list" }, "apps");
  const [query, setQuery] = useState("");
  if (!apps) return null;
  const found = apps
    .filter((app) => matches(query, app.name, app.description))
    .sort((a, b) => a.name.localeCompare(b.name));
  const start = async (id: string, name: string) => {
    if (await act({ type: "apps.start", app: id })) say((text) => text.starts(name));
  };
  return (
    <div class="list-page">
      <Search value={query} onChange={setQuery} />
      <ul class="list">
        {found.map(({ id, name, icon_url: icon }) => (
          <Row key={id} name={name} picture={<Picture url={icon} instead="app" />} onPress={() => void start(id, name)} />
        ))}
      </ul>
      {found.length === 0 && <p class="nothing">{text.nothingFound}</p>}
    </div>
  );
}
