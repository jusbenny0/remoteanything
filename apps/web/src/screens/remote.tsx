import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import type { ErrorCode, Face, Remote as Definition, View, ViewRow } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import { draft, setDraft } from "../editor/draft.ts";
import { lastKnown, load, refresh, remotes } from "../remotes/catalogue.ts";
import type { Panel } from "../remotes/controls.tsx";
import { ControlView } from "../remotes/controls.tsx";
import { translated } from "../remotes/words.ts";
import { useTopic } from "../state/feed.ts";
import { computer, link, session } from "../state/link.ts";
import { act } from "../state/act.ts";
import { start } from "../tools/apps.tsx";
import { go, visit } from "../state/route.ts";
import { dropWay, say, sayWhy } from "../state/notice.ts";
import { language, useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Sure } from "../ui/sure.tsx";
import { canEdit } from "./editor.tsx";
import { Icon } from "../ui/icon.tsx";

const ASK_AGAIN = 3_000;

/** A row that waits until it is wanted. */
const isExtra = (row: ViewRow) => row.more === true;

/** One remote from its definition: the last row is the closest to the thumb. */
export function Remote({ id }: { id: string }) {
  const text = useText();
  const { is } = useValue(link);
  const [loaded, setRemote] = useState<View | null>(lastKnown(id));
  const words = language();
  const remote = useMemo(() => loaded && translated(loaded, words), [loaded, words]);
  /** Why there is nothing to show. */
  const [refused, setRefused] = useState<ErrorCode | null>(null);
  const [output, setOutput] = useState("");
  const [whole, setWhole] = useState(false);
  const state = useTopic("state", id);
  useEffect(() => dropWay, [id]);

  useEffect(() => {
    if (is !== "ready") return;
    let again: ReturnType<typeof setTimeout> | undefined;
    let waited = false;
    const ask = () =>
      load(id).then(
        (loaded) => {
          setRefused(null);
          if (loaded) setRemote(loaded);
          // The list has it only now.
          if (waited) void refresh();
        },
        (error) => {
          const code = error instanceof Refused ? error.code : null;
          if (code !== "not_found" && code !== "not_approved") return sayWhy(error);
          setRefused(code);
          // Somebody may be approving it right now.
          if (code !== "not_approved") return;
          waited = true;
          again = setTimeout(ask, ASK_AGAIN);
        },
      );
    void ask();
    return () => clearTimeout(again);
  }, [id, is]);

  const panel = useMemo<Panel>(
    () => ({
      state,
      async run(control, value) {
        const request = { type: "remotes.run", remote: id, control, ...(value !== undefined && { value }) } as const;
        try {
          const report = await computer()?.ask(request, "run", 60_000);
          setOutput(report?.output ?? "");
        } catch (error) {
          // The remote is there, so it is the player that it is for which is not.
          if (error instanceof Refused && error.code === "not_found") return sayNotRunning(id);
          if (error instanceof Refused && error.code === "not_approved") await refresh();
          // Only one that waits for the computer is still in the list.
          if (remotes.get().some((remote) => remote.id === id)) return sayWhy(error);
          say((text) => text.remoteOff, { label: (text) => text.remotes, go: () => go("remotes") });
        }
      },
    }),
    [id, state],
  );

  if (refused === "not_found") return <p class="nothing">{text.remoteGone}</p>;
  if (refused) {
    return (
      <div class="nothing">
        <p>{text.approveFirst}</p>
        <p>
          <code>ractl approve {id}</code>
        </p>
        {canEdit() && <Own id={id} />}
      </div>
    );
  }
  if (!remote) return null;
  const main = mainOf(remote.rows);
  return (
    <div class="remote">
      {output && <pre class="remote-output">{output.trim()}</pre>}
      <div class="remote-rows" style={{ "--rows": remote.rows.length }}>
        {remote.rows.map((row, index) => (whole || !isExtra(row)) && <RowView key={index} row={row} panel={panel} main={main} />)}
      </div>
      {remote.rows.some(isExtra) && <Handle whole={whole} pull={setWhole} />}
    </div>
  );
}

/** Offers to start the application, if there is no doubt which one. */
async function sayNotRunning(id: string): Promise<void> {
  const wanted = remotes.get().find((remote) => remote.id === id)?.apps;
  const installed = wanted?.length && session.allows("launch") ? await computer()?.ask({ type: "apps.list" }, "apps").catch(() => []) : [];
  const [app, another] = (installed ?? []).filter((app) => wanted?.includes(app.id));
  if (!app || another) return say((text) => text.notRunning);
  say((text) => text.notRunning, { label: (text) => text.start, go: () => start(app.id, app.name) });
}

/** For a remote that this device wrote and nobody has approved yet. */
function Own({ id }: { id: string }) {
  const text = useText();
  const remote = useDraft(id);
  const unsaved = useValue(draft);
  if (!remote) return null;
  const isMine = unsaved?.id === id;
  return (
    <p class="nothing-keys">
      <Sure
        class="button"
        label={text.edit}
        ask={unsaved && !isMine && (unsaved.name || unsaved.rows.length > 0) ? text.replaceDraft : undefined}
        onSure={() => {
          // What was changed here and not saved yet goes on.
          if (!isMine) setDraft(remote);
          visit("edit");
        }}
      />
      <Sure
        class="button danger"
        label={text.remove}
        ask={text.removeSure}
        onSure={async () => {
          if (!(await act({ type: "remotes.remove", remote: id }))) return;
          await refresh();
          go("remotes");
        }}
      />
    </p>
  );
}

/** Its definition, if this device may still change it. */
function useDraft(id: string): Definition | null {
  const [remote, setRemote] = useState<Definition | null>(null);
  useEffect(() => {
    // Refused for all remotes of others, which is no news for anybody.
    computer()?.ask({ type: "remotes.draft", remote: id }, "draft").then(setRemote, () => {});
  }, [id]);
  return remote;
}

/** Finger travel that counts as a pull and not as a tap, in px. */
const PULL = 16;

/** Pulled up or tapped it brings the other rows, pulled down or tapped again it puts them away. */
function Handle({ whole, pull }: { whole: boolean; pull(whole: boolean): void }) {
  const text = useText();
  const start = useRef(0);
  const pulled = useRef(false);
  return (
    <button
      type="button"
      class="remote-handle"
      aria-expanded={whole}
      aria-label={text.moreButtons}
      onPointerDown={(event) => {
        start.current = event.clientY;
        pulled.current = false;
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerUp={(event) => {
        const travel = event.clientY - start.current;
        if (Math.abs(travel) < PULL) return;
        pulled.current = true;
        pull(travel < 0);
      }}
      onClick={() => {
        if (!pulled.current) pull(!whole);
        pulled.current = false;
      }}
    >
      <Icon name="caretDown" />
    </button>
  );
}

/**
 * The button that is wider than all others in its row, which is how a definition says that it
 * matters most. It has to be found without looking. Closest to the thumb if there are several.
 */
function mainOf(rows: ViewRow[]): Face | null {
  for (const row of rows.filter((row) => !isExtra(row)).reverse()) {
    const [first, second] = [...row.controls].sort((a, b) => (b.width ?? 1) - (a.width ?? 1));
    if (first?.type === "button" && second && (first.width ?? 1) > (second.width ?? 1)) return first;
  }
  return null;
}

function RowView({ row, panel, main }: { row: ViewRow; panel: Panel; main: Face | null }) {
  const isMain = row.controls.some((control) => control === main);
  return (
    <div class={`remote-row ${heightOf(row)}${isMain ? " apart" : ""}`}>
      {row.controls.map((control, index) => (
        <div class="remote-cell" key={"id" in control ? control.id : index} style={{ flexGrow: control.width ?? 1 }}>
          <ControlView of={control} panel={panel} main={control === main} />
        </div>
      ))}
    </div>
  );
}

/** A touchpad takes the room that is left, text only what it needs, keys share the rest. */
function heightOf(row: ViewRow): "open" | "buttons" | "text" {
  const types = row.controls.map((control) => control.type);
  if (types.includes("touchpad")) return "open";
  return types.some((type) => ["button", "toggle", "keyboard", "list"].includes(type)) ? "buttons" : "text";
}
