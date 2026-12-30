import { actions } from "../actions/actions.ts";
import { favourites, remotes } from "../remotes/catalogue.ts";
import { findReady, ready } from "../remotes/ready.ts";
import { inLanguage } from "../remotes/words.ts";
import { openDraft } from "../editor/draft.ts";
import { useDraft } from "../remotes/own.ts";
import { canEdit } from "../screens/editor.tsx";
import { link, session } from "../state/link.ts";
import { notice } from "../state/notice.ts";
import type { Place } from "../state/route.ts";
import { leave, open, overlay, parentOf, partsOf, place, sectionOf, visit } from "../state/route.ts";
import { settings } from "../state/settings.ts";
import type { Text } from "../state/text.ts";
import { language, useText } from "../state/text.ts";
import { updating } from "../state/update.ts";
import { useValue } from "../state/value.ts";
import { lights } from "../tools/lamps.ts";
import { isAllowed, isTool, nameOf } from "../tools/tools.ts";
import { helpFor } from "./help.tsx";
import { Icon } from "./icon.tsx";
import { Star } from "./star.tsx";

/** Failures in a row before it is worth a word; a short gap heals by itself. */
const PATIENCE = 2;

function titleOf(here: Place, text: Text): string | null {
  const own = partsOf(here);
  if (own?.tool === "lights") {
    const known = lights.get() ?? [];
    return (known.length === 1 ? known[0] : known.find(({ id }) => id === own.path))?.name ?? text.tools.lights;
  }
  if (own) return own.path.split("/").at(-1) || (isTool(own.tool) ? nameOf(own.tool, text) : null);
  if (here === "remotes/ready") return text.readyRemotes;
  const [section, id] = here.split("/");
  if (section === "remote") {
    const remote = [...remotes.get(), ...ready.get()].find((remote) => remote.id === id);
    return remote ? inLanguage(remote, language(), remote.name) : id!;
  }
  if (section === "actions") return id === "add" ? text.add : ((id && actions.get()[Number(id)]?.name) || text.actions);
  if (section === "edit") return text.editRemote;
  return text[section as "mouse" | "keyboard" | "media" | "remotes" | "computers" | "settings"];
}

async function add(): Promise<void> {
  const isThere = await findReady();
  // Something else may have been pressed meanwhile.
  if (place.get() !== "remotes" || overlay.get()) return;
  if (isThere) open("add");
  else {
    openDraft();
    visit("edit");
  }
}

/** What can be done with the remote or tool that is open. */
function About({ here, name }: { here: Place; name: string }) {
  const text = useText();
  const own = partsOf(here);
  if (own) return isTool(own.tool) && !own.path && isAllowed(own.tool) ? (
      <div class="bar-more">
        <Star id={`own:${own.tool}`} name={nameOf(own.tool, text)} />
      </div>
    ) : null;
  if (here === "mouse" || here === "keyboard" || here === "media") return <Missed id={`own:${here}`} name={name} />;
  const id = here.startsWith("remote/") ? here.slice("remote/".length) : "";
  if (!remotes.get().find((remote) => remote.id === id)?.approved) return null;
  return (
    <div class="bar-more">
      {canEdit() && <Edit id={id} />}
      <Star id={id} name={name} />
    </div>
  );
}

/** They are favourites from the beginning. Who took one out can put it back here. */
function Missed({ id, name }: { id: string; name: string }) {
  if (useValue(favourites).includes(id)) return null;
  return (
    <div class="bar-more">
      <Star id={id} name={name} />
    </div>
  );
}

/** Only for a remote that this device wrote and may still change. */
function Edit({ id }: { id: string }) {
  const text = useText();
  const remote = useDraft(id);
  if (!remote) return null;
  return (
    <button
      type="button"
      class="round"
      aria-label={text.edit}
      onClick={() => {
        openDraft(remote);
        visit("edit");
      }}
    >
      <Icon name="edit" />
    </button>
  );
}

export function Bar() {
  const text = useText();
  const state = useValue(link);
  const here = useValue(place);
  const problem = useValue(notice);
  const isUpdating = useValue(updating);
  useValue(remotes);
  useValue(actions);
  useValue(lights);
  useValue(settings);
  const title = titleOf(here, text);
  const lost = state.is === "connecting" && state.attempts >= PATIENCE;
  return (
    <header class="bar">
      {parentOf(here) ? (
        <button type="button" class="round" aria-label={text.back} onClick={leave}>
          <Icon name="left" />
        </button>
      ) : (
        <button type="button" class="round menu-button" aria-label={text.menu} onClick={() => open("menu")}>
          <Icon name="list" />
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
        {lost && isUpdating && <span>{text.updating}</span>}
        {lost && !isUpdating && (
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
      {title && helpFor(here, text).length > 0 && (
        <div class="bar-more">
          <button
            type="button"
            class="round"
            aria-label={text.help}
            // The keyboard of the phone comes back with the focus.
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => open("help")}
          >
            <Icon name="question" />
          </button>
        </div>
      )}
      {title && state.is === "ready" && sectionOf(here) === "remotes" && <About key={here} here={here} name={title} />}
    </header>
  );
}
