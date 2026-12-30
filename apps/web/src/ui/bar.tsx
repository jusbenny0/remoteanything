import { actions } from "../actions/actions.ts";
import { link, session } from "../state/link.ts";
import { remotes } from "../remotes/catalogue.ts";
import { notice } from "../state/notice.ts";
import { open, partsOf, place } from "../state/route.ts";
import type { Text } from "../state/text.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { isTool, nameOf } from "../tools/tools.ts";
import { Icon } from "./icon.tsx";

const titleOf = (path: string, text: Text): string =>
  path.startsWith("add") ? text.add : (path && actions.get()[Number(path)]?.name) || text.actions;

/** Failures in a row before it is worth a word; a short gap heals by itself. */
const PATIENCE = 2;

export function Bar() {
  const text = useText();
  const state = useValue(link);
  const here = useValue(place);
  const list = useValue(remotes);
  const problem = useValue(notice);
  const id = here.startsWith("remote/") ? here.slice("remote/".length) : null;
  const own = partsOf(here);
  const title = id
    ? (list.find((remote) => remote.id === id)?.name ?? id)
    : own && (own.path.split("/").at(-1) || (isTool(own.tool) ? nameOf(own.tool, text) : null));
  const page = here === "computers" ? text.computers : here.startsWith("edit") ? text.editRemote : here.startsWith("actions") && titleOf(here.slice("actions/".length), text);
  const lost = state.is === "connecting" && state.attempts >= PATIENCE;
  return (
    <header class="bar">
      <button type="button" class="round menu-button" aria-label={text.menu} onClick={() => open("menu")}>
        <Icon name="list" />
      </button>
      {(title || page) && !lost && !problem && <h1 class="bar-title">{title || page}</h1>}
      <div class="bar-status" role="status">
        {problem && !lost && <span>{problem(text)}</span>}
        {lost && (
          <>
            <span>{text.noAnswer(session.computer?.name ?? "")}</span>
            <button type="button" class="link" onClick={() => session.retryNow()}>
              {text.tryNow}
            </button>
          </>
        )}
      </div>
    </header>
  );
}
