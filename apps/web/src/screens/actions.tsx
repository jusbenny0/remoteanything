import { useEffect, useState } from "preact/hooks";
import type { Action } from "../actions/actions.ts";
import { actions, add, LIGHTS, perform, pressesOf, pressesOfLights, remove } from "../actions/actions.ts";
import { canWriteTag, copy, writeTag } from "../actions/share.ts";
import type { Link, RemoteSummary, View } from "../protocol/messages.ts";
import { lastKnown, load, matches, refresh, remotes, sort } from "../remotes/catalogue.ts";
import { inLanguage, translated } from "../remotes/words.ts";
import { act } from "../state/act.ts";
import { reachable } from "../state/app.ts";
import { computer, link, session } from "../state/link.ts";
import { say, sayWhy } from "../state/notice.ts";
import { back, visit } from "../state/route.ts";
import { language, useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { useAnswer } from "../tools/answer.ts";
import { useLights } from "../tools/lights.tsx";
import { nameOf, offered } from "../tools/tools.ts";
import { dayOf } from "../tools/units.ts";
import { tick } from "../ui/feel.ts";
import { Disc } from "../ui/disc.tsx";
import { Sign } from "../ui/sign.tsx";
import { Icon } from "../ui/icon.tsx";
import { AddRow, Row, Search } from "../ui/list.tsx";
import { Pick } from "../ui/pick.tsx";
import { Qr } from "../ui/qr.tsx";

const DAY = 86_400;

export const canLink = (): boolean => session.has("links") && session.allows("links");

/** `path` is what follows `actions/` in the address. */
export function Actions({ path }: { path: string }) {
  const known = useValue(actions);
  if (path === "add") return <AddFrom />;
  if (path === `add/${LIGHTS}`) return <AddLight />;
  if (path.startsWith("add/")) return <AddOne remote={path.slice("add/".length)} />;
  const one = path ? known[Number(path)] : undefined;
  return one ? <One action={one} /> : <All />;
}

function All() {
  const text = useText();
  const known = useValue(actions);
  useValue(link);
  return (
    <div class="list-page bare">
      <ul class="list">
        {known.map((action, index) => (
          <Row
            key={index}
            name={action.name}
            note={action.of}
            picture={<Disc id={action.remote} />}
            onPress={() => {
              tick();
              void perform(action);
            }}
          >
            <button
              type="button"
              class="round"
              aria-label={text.change(action.name)}
              onClick={() => visit(`actions/${index}`)}
            >
              <Icon name="edit" />
            </button>
          </Row>
        ))}
        <AddRow name={text.add} onPress={() => visit("actions/add")} />
      </ul>
      {canLink() && <Links />}
    </div>
  );
}

/** Addresses that were given out. Each can be made useless. */
function Links() {
  const text = useText();
  const [links, refresh] = useAnswer({ type: "links.list" }, "links");
  const [isOpen, setOpen] = useState<string | null>(null);
  if (!links?.length) return null;
  const drop = async ({ id }: Link) => {
    setOpen(null);
    await act({ type: "links.remove", link: id });
    await refresh();
  };
  return (
    <section aria-label={text.links}>
      <h2 class="list-head">{text.links}</h2>
      <ul class="list">
        {links.map((given) => (
          <Row
            key={given.id}
            name={given.name}
            note={given.broken ? text.linkBroken : text.until(dayOf(given.valid_until))}
            picture={<Disc id={given.remote} />}
            open={isOpen === given.id}
            onPress={() => setOpen(isOpen === given.id ? null : given.id)}
          >
            {isOpen === given.id && (
              <span class="list-actions">
                <button type="button" class="button danger" onClick={() => void drop(given)}>
                  {text.remove}
                </button>
              </span>
            )}
          </Row>
        ))}
      </ul>
    </section>
  );
}

function AddFrom() {
  const text = useText();
  const known = useValue(remotes);
  const { is } = useValue(link);
  const [query, setQuery] = useState("");
  // Some may have been allowed since the list was read.
  useEffect(() => void refresh(), [is]);
  const say = (remote: RemoteSummary, text = "") => inLanguage(remote, language(), text);
  const ready = known
    .filter((remote) => {
      const { approved, name, description } = remote;
      return approved && matches(query, name, description, say(remote, name), say(remote, description));
    })
    .map((remote) => ({ id: remote.id, name: say(remote, remote.name) }));
  const lights = nameOf("lights", text);
  if (offered().includes("lights") && matches(query, lights)) ready.push({ id: LIGHTS, name: lights });
  return (
    <div class="list-page bare">
      <Search value={query} onChange={setQuery} />
      <ul class="list">
        {sort(ready, []).map(({ id, name }) => (
          <Row key={id} name={name} picture={<Disc id={id} />} onPress={() => visit(`actions/add/${id}`)} />
        ))}
      </ul>
      {ready.length === 0 && <Nothing />}
    </div>
  );
}

function AddOne({ remote: id }: { remote: string }) {
  const text = useText();
  const { is } = useValue(link);
  const [remote, setRemote] = useState<View | null>(lastKnown(id));
  useEffect(() => {
    if (is === "ready") load(id).then(setRemote, sayWhy);
  }, [id, is]);
  if (!remote) return null;
  return <Presses all={pressesOf(translated(remote, language()), text)} />;
}

function AddLight() {
  const text = useText();
  const lights = useLights();
  return lights && <Presses all={pressesOfLights(lights, text)} />;
}

function Presses({ all }: { all: Action[] }) {
  return (
    <div class="list-page bare">
      <ul class="list">
        {all.map((action) => (
          <Row
            key={`${action.control} ${action.value}`}
            name={action.name}
            onPress={() => {
              add(action);
              back(2);
            }}
          />
        ))}
      </ul>
      {all.length === 0 && <Nothing />}
    </div>
  );
}

function Nothing() {
  const text = useText();
  return <p class="nothing">{text.nothingFound}</p>;
}

function One({ action }: { action: Action }) {
  const text = useText();
  useValue(link);
  const [days, setDays] = useState(30);
  const [url, setUrl] = useState<string | null>(null);
  const [isWriting, setWriting] = useState(false);
  // Whoever has the link has no permissions of their own, so a person has to have approved the remote.
  const isReviewed = !useValue(remotes).find(({ id }) => id === action.remote)?.unreviewed;
  const mayLink = canLink() && isReviewed && action.remote !== LIGHTS;
  const create = async () => {
    const { name, remote, control, value } = action;
    try {
      const given = await computer()?.ask(
        { type: "links.create", name, remote, control, valid_s: days * DAY, ...(value !== undefined && { value }) },
        "link",
      );
      if (given?.url?.startsWith("/#run?")) setUrl(`https://${reachable()[0]}${given.url}`);
    } catch (error) {
      sayWhy(error);
    }
  };
  const tag = async () => {
    setWriting(true);
    try {
      await writeTag(url!);
      say((text) => text.tagWritten);
    } catch {
      say((text) => text.failed);
    }
    setWriting(false);
  };
  return (
    <div class="list-page bare">
      {url && <Qr text={url} label={text.qrOf(action.name)} />}
      {!url && mayLink && (
        <div class="group">
          <div class="row">
            <span aria-hidden="true">{text.validFor}</span>
            <Pick
              label={text.validFor}
              value={String(days)}
              options={([1, 7, 30, 365] as const).map((count) => ({ value: String(count), label: text.validDays[count] }))}
              onChange={(count) => setDays(Number(count))}
            />
          </div>
        </div>
      )}
      <div class="tiles">
        {!url && mayLink && (
          <button type="button" class="control" onClick={() => void create()}>
            <Sign icon="link" label={text.createLink} />
          </button>
        )}
        {url && (
          <button
            type="button"
            class="control"
            onClick={async () => say((await copy(url)) ? (text) => text.copied : (text) => text.failed)}
          >
            <Sign icon="copy" label={text.copyLink} />
          </button>
        )}
        {url && "share" in navigator && (
          <button
            type="button"
            class="control"
            onClick={() => void navigator.share({ title: action.name, url }).catch(() => {})}
          >
            <Sign icon="share" label={text.share} />
          </button>
        )}
        {url && canWriteTag && (
          <button type="button" class="control" aria-busy={isWriting} onClick={() => void tag()}>
            <Sign icon="tag" label={isWriting ? text.holdTag : text.writeTag} />
          </button>
        )}
        <button
          type="button"
          class="control"
          onClick={() => {
            remove(action);
            back();
          }}
        >
          <Sign icon="trash" label={text.removeAction} />
        </button>
      </div>
    </div>
  );
}
