import { actions } from "../actions/actions.ts";
import { remotes } from "../remotes/catalogue.ts";
import { findReady, ready } from "../remotes/ready.ts";
import { inLanguage } from "../remotes/words.ts";
import { canEdit } from "../screens/editor.tsx";
import { link, session } from "../state/link.ts";
import { notice } from "../state/notice.ts";
import type { Place } from "../state/route.ts";
import { leave, open, overlay, parentOf, partsOf, place, visit } from "../state/route.ts";
import type { Text } from "../state/text.ts";
import { language, useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { isTool, nameOf } from "../tools/tools.ts";
import { Icon } from "./icon.tsx";

/** Failures in a row before it is worth a word; a short gap heals by itself. */
const PATIENCE = 2;

/** The surface of the mouse stays empty, everything else says what it is. */
function titleOf(here: Place, text: Text): string | null {
  const own = partsOf(here);
  if (own) return own.path.split("/").at(-1) || (isTool(own.tool) ? nameOf(own.tool, text) : null);
  if (here === "remotes/ready") return text.readyRemotes;
  const [section, id] = here.split("/");
  if (section === "remote") {
    const remote = [...remotes.get(), ...ready.get()].find((remote) => remote.id === id);
    return remote ? inLanguage(remote, language(), remote.name) : id!;
  }
  if (section === "actions") return id === "add" ? text.add : ((id && actions.get()[Number(id)]?.name) || text.actions);
  if (section === "edit") return text.editRemote;
  return section === "mouse" ? null : text[section as "keyboard" | "media" | "remotes" | "computers"];
}

async function add(): Promise<void> {
  const isThere = await findReady();
  // Something else may have been pressed meanwhile.
  if (place.get() !== "remotes" || overlay.get()) return;
  if (isThere) open("add");
  else visit("edit");
}

export function Bar() {
  const text = useText();
  const state = useValue(link);
  const here = useValue(place);
  const problem = useValue(notice);
  useValue(remotes);
  useValue(actions);
  const title = titleOf(here, text);
  const lost = state.is === "connecting" && state.attempts >= PATIENCE;
  return (
    <header class="bar">
      <button type="button" class="round menu-button" aria-label={text.menu} onClick={() => open("menu")}>
        <Icon name="list" />
      </button>
      {parentOf(here) && (
        <button type="button" class="round" aria-label={text.back} onClick={leave}>
          <Icon name="left" />
        </button>
      )}
      {title && !lost && !problem && <h1 class="bar-title">{title}</h1>}
      <div class="bar-status" role="status">
        {problem && !lost && (
          <>
            <span>{problem.line(text)}</span>
            {problem.way && (
              <button type="button" class="link" onClick={problem.way.go}>
                {problem.way.label(text)}
              </button>
            )}
          </>
        )}
        {lost && (
          <>
            <span>{text.noAnswer(session.computer?.name ?? "")}</span>
            <button type="button" class="link" onClick={() => session.retryNow()}>
              {text.tryNow}
            </button>
          </>
        )}
      </div>
      {here === "remotes" && state.is === "ready" && canEdit() && (
        <button type="button" class="round" aria-label={text.newRemote} onClick={() => void add()}>
          <Icon name="plus" />
        </button>
      )}
    </header>
  );
}
