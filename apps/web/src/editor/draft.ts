import type { Action, Control, Permission, Remote, Source } from "../protocol/messages.ts";
import { read, write } from "../state/storage.ts";
import { Value } from "../state/value.ts";

/** The remote that is being written. It survives leaving the page. */
export const draft = new Value<Remote | null>(read<Remote>("draft"));

export function setDraft(remote: Remote | null): void {
  draft.set(remote);
  write("draft", remote);
}

export const blank = (): Remote => ({ format: 1, id: "", name: "", rows: [] });

/** What the draft was before anybody changed it. */
let before = read<Remote>("draft-before");

const isChanged = (): boolean => JSON.stringify(draft.get()) !== JSON.stringify(before ?? blank());

/** Drafts with changes that are not saved while another one is open, by the ID of the remote. */
const waiting = (): Record<string, Remote> => read("drafts") ?? {};

/** Goes on with what was changed in this remote, else begins with it as it is saved. Without one it is a new remote. */
export function openDraft(saved: Remote = blank()): void {
  const now = draft.get();
  const others = waiting();
  if (now && isChanged()) others[now.id] = now;
  const { [saved.id]: changed, ...rest } = others;
  write("drafts", rest);
  before = saved;
  write("draft-before", saved);
  setDraft(changed ?? saved);
}

/** Forgets the changes of a remote that is saved or gone. */
export function forgetDraft(id: string): void {
  const { [id]: _, ...rest } = waiting();
  write("drafts", rest);
  if (draft.get()?.id === id) setDraft(null);
}

/** Somebody only had a look. */
export function dropUnchanged(): void {
  if (draft.get() && !isChanged()) setDraft(null);
}

export type Row = Remote["rows"][number];

/** Changes the rows. Rows that are left without a control go away. */
export function changeRows(change: (rows: Row[]) => void): void {
  const remote = draft.get();
  if (!remote) return;
  const rows = remote.rows.map((row) => ({ ...row, controls: [...row.controls] }));
  change(rows);
  setDraft({ ...remote, rows: rows.filter(({ controls }) => controls.length > 0) });
}

/** Moves a control by one place. Returns where it is then. */
export function move(row: number, column: number, to: "left" | "right" | "up" | "down"): [number, number] {
  const rows = draft.get()?.rows ?? [];
  const alone = rows[row]?.controls.length === 1;
  // Out of the first or the last row, if others stay in it, leads to a new one.
  if (!alone && ((to === "up" && row === 0) || (to === "down" && row === rows.length - 1))) {
    changeRows((rows) => {
      const [control] = rows[row]!.controls.splice(column, 1);
      rows.splice(to === "up" ? 0 : rows.length, 0, { ...rows[row]!, controls: [control!] });
    });
    return [to === "up" ? 0 : row + 1, 0];
  }
  let there: [number, number] = [row, column];
  if (to === "left") there = [row, Math.max(0, column - 1)];
  if (to === "right") there = [row, Math.min(rows[row]!.controls.length - 1, column + 1)];
  if (to === "up" && row > 0) there = [row - 1, Math.min(column, rows[row - 1]!.controls.length)];
  if (to === "down" && row < rows.length - 1) {
    // Its own row disappears if nothing else is in it.
    there = [alone ? row : row + 1, Math.min(column, rows[row + 1]!.controls.length)];
  }
  changeRows((rows) => {
    const [control] = rows[row]!.controls.splice(column, 1);
    const target = to === "down" && alone && row < rows.length - 1 ? row + 1 : there[0];
    rows[target]!.controls.splice(there[1], 0, control!);
  });
  return there;
}

/** An ID that no control of this remote has. */
export function freshId(remote: Remote): string {
  const taken = new Set(remote.rows.flatMap(({ controls }) => controls.map((control) => ("id" in control ? control.id : ""))));
  let count = 1;
  while (taken.has(`c${count}`)) count++;
  return `c${count}`;
}

const ofAction: Record<Action["do"], Permission[]> = {
  keys: ["input"],
  text: ["input"],
  media: ["media"],
  media_seek: ["media"],
  // It starts the application only for a device that has `launch` itself.
  focus: ["windows"],
  volume: ["audio"],
  power: ["power"],
  launch: ["launch"],
  command: ["command"],
  script: ["command"],
  http: ["http"],
  wait: [],
};
const ofSource: Record<Source["from"], Permission> = {
  command: "command",
  script: "command",
  http: "http",
  player: "media",
  volume: "audio",
  muted: "audio",
  brightness: "power",
};

const actionsOf = (control: Control): Action[] =>
  control.type === "toggle" ? [...control.on, ...control.off] : "actions" in control ? (control.actions ?? []) : [];

function sourcesOf(control: Control): Source[] {
  const state = "state" in control ? control.state : null;
  const items = "source" in control ? control.source : null;
  return [state, items].filter((source) => source != null);
}

function ofControl(control: Control): Permission[] {
  const own: Permission[] = [];
  if (control.type === "touchpad" || control.type === "keyboard" || (control.type === "button" && control.hold)) own.push("input");
  if (control.type === "volume") own.push("audio");
  if (control.type === "now_playing") own.push("media");
  return [
    ...own,
    ...actionsOf(control).flatMap((action) => ofAction[action.do]),
    ...sourcesOf(control).map((source) => ofSource[source.from]),
  ];
}

function hostOf(url: string): string | null {
  try {
    return new URL(url).hostname || null;
  } catch {
    return null;
  }
}

/** Complete: with an ID and with everything declared that its controls need. */
export function finish(remote: Remote, taken: readonly string[]): Remote {
  const controls = remote.rows.flatMap((row) => row.controls);
  const urls = controls.flatMap((control) => [
    ...actionsOf(control).flatMap((action) => (action.do === "http" ? [action.url] : [])),
    ...sourcesOf(control).flatMap((source) => (source.from === "http" ? [source.url] : [])),
  ]);
  const { permissions: _, http_hosts: __, ...rest } = remote;
  const hosts = [...new Set(urls.map(hostOf).filter((host) => host !== null))];
  // Something has to be visible. If only hidden rows are left, they are what the remote is about.
  const rows = remote.rows.some((row) => !row.more) ? remote.rows : remote.rows.map(({ more: _, ...row }) => row);
  return {
    ...rest,
    rows,
    name: remote.name.trim(),
    id: remote.id || slug(remote.name, taken),
    permissions: [...new Set(controls.flatMap(ofControl))],
    ...(hosts.length > 0 && { http_hosts: hosts }),
  };
}

function slug(name: string, taken: readonly string[]): string {
  const plain = name
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40);
  const base = plain || "remote";
  let id = base;
  for (let count = 2; taken.includes(id); count++) id = `${base}-${count}`;
  return id;
}

/** What a control still needs. */
export type Lack = "label" | "step" | "keys" | "text" | "app" | "command" | "script" | "address";

export function lackOf(action: Action): Lack | null {
  switch (action.do) {
    case "keys":
      return action.keys ? null : "keys";
    case "text":
      return action.text ? null : "text";
    case "launch":
    case "focus":
      return action.app ? null : "app";
    case "command":
      return action.argv.length > 0 ? null : "command";
    case "script":
      return action.source.trim() ? null : "script";
    case "http":
      return hostOf(action.url) === null ? "address" : null;
    default:
      return null;
  }
}

function lackIn(control: Control): Lack | null {
  if ("label" in control && control.type !== "value" && !control.label?.trim()) return "label";
  if (control.type === "label" && !control.text.trim()) return "label";
  if (control.type === "button" && control.hold) return null;
  const lists = control.type === "toggle" ? [control.on, control.off] : "actions" in control ? [control.actions ?? []] : [];
  for (const actions of lists) {
    if (actions.length === 0) return "step";
    const lack = actions.map(lackOf).find((lack) => lack !== null);
    if (lack) return lack;
  }
  return null;
}

/** The first control that is not finished, and what it needs. */
export function unfinished(remote: Remote): { row: number; column: number; lack: Lack } | null {
  for (const [row, { controls }] of remote.rows.entries()) {
    for (const [column, control] of controls.entries()) {
      const lack = lackIn(control);
      if (lack) return { row, column, lack };
    }
  }
  return null;
}
