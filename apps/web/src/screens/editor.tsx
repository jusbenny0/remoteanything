import type { ComponentChildren } from "preact";
import { createContext } from "preact";
import { blank, changeRows, draft, finish, forgetDraft, freshId, lackOf, move, setDraft, unfinished } from "../editor/draft.ts";
import { join, split } from "../editor/words.ts";
import type { Action, Control, HttpMethod, Interpreter, MediaCommand, PowerAction, VolumeChange } from "../protocol/messages.ts";
import { refresh, remotes } from "../remotes/catalogue.ts";
import { rememberSaved, removeOwn } from "../remotes/own.ts";
import { iconFor, iconNames } from "../remotes/icons.ts";
import { act } from "../state/act.ts";
import { session } from "../state/link.ts";
import { hush, say } from "../state/notice.ts";
import { back, go, visit } from "../state/route.ts";
import { type Text, useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { useAnswer } from "../tools/answer.ts";
import { Sign } from "../ui/sign.tsx";
import type { IconName } from "../ui/icon.tsx";
import { Icon } from "../ui/icon.tsx";
import { Pick } from "../ui/pick.tsx";
import { Sure } from "../ui/sure.tsx";
import { useContext, useLayoutEffect, useRef, useState } from "preact/hooks";

export const canEdit = (): boolean => session.has("edit") && session.allows("edit");

/** Where saving found something missing: `name`, or `row/column`. */
let incomplete = "";

/** Whether empty fields are marked, which would be too early while somebody only begins. */
const Marked = createContext(false);

function focusMissing(page: HTMLElement): void {
  const first = page.querySelector<HTMLElement>(".missing");
  (first?.querySelector("input") ?? first)?.focus();
}

/** Marks what is missing if saving led here, and goes to the first of it. */
function useMarks(here: string) {
  const [isMarked] = useState(incomplete === here);
  const page = useRef<HTMLDivElement>(null);
  // Still within the touch that led here, otherwise no keyboard would come up.
  useLayoutEffect(() => {
    if (isMarked) focusMissing(page.current!);
    return () => {
      incomplete = "";
      if (isMarked) hush();
    };
  }, []);
  return { isMarked, page };
}

/** `path` is empty, or `row/column` of the control that is open. */
export function Editor({ path }: { path: string }) {
  const remote = useValue(draft) ?? blank();
  const [row = -1, column = -1] = path ? path.split("/").map(Number) : [];
  const control = remote.rows[row]?.controls[column];
  return control ? <One control={control} row={row} column={column} /> : <Whole />;
}

/** The remote as it will look. A touch opens a control instead of using it. */
function Whole() {
  const text = useText();
  const remote = useValue(draft) ?? blank();
  /** In a row of its own. The arrows take it beside others. */
  const add = () => {
    if (!draft.get()) setDraft(blank());
    const row = remote.rows.length;
    const button: Control = { type: "button", id: freshId(remote), label: "", actions: [{ do: "keys", keys: "" }] };
    changeRows((rows) => void (rows[row] = { controls: [button] }));
    visit(`edit/${row}/0`);
  };
  const name = useRef<HTMLInputElement>(null);
  const [isNameless, setNameless] = useState(false);
  const save = async () => {
    const remote = draft.get() ?? blank();
    if (!remote.name.trim()) {
      setNameless(true);
      name.current!.focus();
      return say((text) => text.nameFirst);
    }
    const place = unfinished(remote);
    if (place) {
      incomplete = `${place.row}/${place.column}`;
      visit(`edit/${incomplete}`);
      return say((text) => text.lacks[place.lack]);
    }
    const whole = finish(remote, remotes.get().map(({ id }) => id));
    if (!(await act({ type: "remotes.save", remote: whole }))) return;
    hush();
    rememberSaved(whole.id);
    forgetDraft(remote.id);
    await refresh();
    go(`remote/${whole.id}`);
  };
  return (
    <div class="tool">
      <div class="list-page editor">
        <input
          ref={name}
          type="text"
          class={isNameless && !remote.name.trim() ? "search missing" : "search"}
          aria-label={text.name}
          aria-invalid={isNameless && !remote.name.trim()}
          placeholder={text.name}
          value={remote.name}
          onInput={(event) => setDraft({ ...(draft.get() ?? blank()), name: event.currentTarget.value })}
        />
        {remote.rows.map(({ controls }, row) => (
          <div class="remote-row" key={row}>
            {controls.map((control, column) => (
              <div class="remote-cell" key={column} style={{ flexGrow: control.width ?? 1 }}>
                <button
                  type="button"
                  class="control"
                  aria-label={nameOf(control, text)}
                  onClick={() => visit(`edit/${row}/${column}`)}
                >
                  <Sign icon={"icon" in control ? iconFor(control.icon) : null} label={nameOf(control, text)} />
                </button>
              </div>
            ))}
          </div>
        ))}
        <button type="button" class="control add" aria-label={text.addControl} onClick={add}>
          <Icon name="plus" />
        </button>
        {remotes.get().find(({ id }) => id === remote.id)?.approved && (
          <Sure class="button danger" label={text.removeRemote} ask={text.removeSure} onSure={() => void removeOwn(remote.id)} />
        )}
      </div>
      <div class="tool-foot">
        <div class="tool-keys">
          <Sure
            class="control"
            label={text.discard}
            ask={text.discardSure}
            onSure={() => {
              forgetDraft(remote.id);
              go("remotes");
            }}
          />
          <button type="button" class="control primary" disabled={remote.rows.length === 0} onClick={() => void save()}>
            {text.save}
          </button>
        </div>
      </div>
    </div>
  );
}

const nameOf = (of: Control, text: Text) =>
  ("label" in of && of.label) || (of.type === "label" && of.text) || text.controls[of.type];

/** Those that can be made here. Others come from files and only change their place. */
const TYPES = ["button", "toggle", "slider", "field", "label", "touchpad", "volume", "now_playing", "keyboard"] as const;
type Type = (typeof TYPES)[number];

function make(type: Type, id: string, label: string): Control {
  const actions: Action[] = [{ do: "command", argv: [] }];
  switch (type) {
    case "button":
      return { type, id, label, actions: [{ do: "keys", keys: "" }] };
    case "toggle":
      return { type, id, label, on: actions, off: actions };
    case "slider":
      return { type, id, label, min: 0, max: 100, step: 1, actions };
    case "field":
      return { type, id, label, actions: [{ do: "text", text: "{value}" }] };
    case "label":
      return { type, text: label };
    default:
      return { type };
  }
}

const MOVES = ["left", "up", "down", "right"] as const;

const labelOf = (control: Control): string => ("label" in control ? (control.label ?? "") : control.type === "label" ? control.text : "");

/** What a control was as other kinds, the latest at the end, for somebody who only tries them. */
const earlier = new WeakMap<Control, Control[]>();

/** Some fields of whatever kind of control it is. */
type Changes = Partial<Record<"label" | "text" | "icon" | "width" | "min" | "max" | "step" | "repeat" | "on" | "off" | "actions", unknown>>;

function One({ control, row, column }: { control: Control; row: number; column: number }) {
  const text = useText();
  const remote = useValue(draft)!;
  const replace = (next: (now: Control) => Control) =>
    changeRows((rows) => {
      const { controls } = rows[row]!;
      const now = controls[column]!;
      controls[column] = next(now);
      const others = (earlier.get(now) ?? []).filter(({ type }) => type !== now.type);
      earlier.set(controls[column], [...others, now]);
    });
  /** Into what is there now, which may be newer than what is shown. */
  const put = (changes: Changes) => replace((now) => ({ ...now, ...changes }) as Control);
  const label = labelOf(control);
  const retype = (type: Type) => {
    const known = earlier.get(control) ?? [];
    const taken = remote.rows.flatMap(({ controls }) => controls.map((one) => ("id" in one ? one.id : "")));
    const ids = [control, ...known].flatMap((one) => ("id" in one ? [one.id] : []));
    const id = "id" in control ? control.id : (ids.find((id) => !taken.includes(id)) ?? freshId(remote));
    const hasLabel = "label" in control || control.type === "label";
    const words = hasLabel ? label : (known.map(labelOf).findLast(Boolean) ?? "");
    replace(({ width }) => {
      const { width: _, ...again } = known.find((one) => one.type === type) ?? make(type, id, words);
      return {
        ...again,
        ...("id" in again && { id, label: words }),
        ...(again.type === "label" && { text: words }),
        ...(width && { width }),
      } as Control;
    });
  };
  const { isMarked, page } = useMarks(`${row}/${column}`);
  const isOwn = (TYPES as readonly string[]).includes(control.type);
  return (
    <Marked.Provider value={isMarked}>
      <div class="tool" ref={page}>
        <div class="list-page bare calm">
          <div class="group">
            {isOwn && (
              <Line label={text.kind}>
                <Select label={text.kind} value={control.type as Type} options={pick(TYPES, text.controls)} onChange={(type) => type !== control.type && retype(type)} />
              </Line>
            )}
            {("label" in control || control.type === "label") && (
              <Input
                label={text.label}
                value={label}
                lacks={!label.trim()}
                onChange={(value) => put(control.type === "label" ? { text: value } : { label: value })}
              />
            )}
            {(control.type === "button" || control.type === "toggle") && (
              <Line label={text.icon}>
                <Pick
                  label={text.icon}
                  value={control.icon ?? ""}
                  options={[
                    { value: "", label: text.noIcon },
                    ...iconNames.map((name) => ({ value: name, label: text.icons[name] ?? name, icon: iconFor(name)! })),
                  ]}
                  onChange={(icon) => put({ icon: icon || undefined })}
                />
              </Line>
            )}
            {control.type === "slider" && (
              <>
                <NumberInput label={text.least} value={control.min} onChange={(min) => put({ min })} />
                <NumberInput label={text.most} value={control.max} onChange={(max) => put({ max })} />
              </>
            )}
          </div>
          {control.type === "toggle" ? (
            <>
              <Steps head={text.whenOn} steps={control.on} onChange={(on) => put({ on })} />
              <Steps head={text.whenOff} steps={control.off} onChange={(off) => put({ off })} />
            </>
          ) : (
            "actions" in control &&
            control.type !== "list" && (
              <Steps
                key={control.type}
                head={text.does}
                steps={control.actions ?? []}
                onChange={(actions) => put({ actions })}
                hasValue={control.type !== "button"}
              />
            )
          )}
          <details class="more">
            <summary>{text.moreOptions}</summary>
            <div class="group">
              <Line label={text.width}>
                <Pick
                  label={text.width}
                  value={String(control.width ?? 1)}
                  options={["1", "2", "3", "4"].map((width) => ({ value: width, label: `${width}×` }))}
                  onChange={(width) => put({ width: Number(width) })}
                />
              </Line>
              {control.type === "slider" && (
                <NumberInput label={text.step} value={control.step ?? 1} onChange={(step) => put({ step })} />
              )}
              {control.type === "button" && !control.hold && (
                <label class="row">
                  <span>{text.repeats}</span>
                  <input
                    type="checkbox"
                    role="switch"
                    checked={control.repeat ?? false}
                    onChange={() => put({ repeat: !control.repeat })}
                  />
                </label>
              )}
            </div>
          </details>
        </div>
        <div class="tool-foot">
          <div class="tool-keys">
            {MOVES.map((to) => (
              <button
                key={to}
                type="button"
                class="control"
                aria-label={text.moves[to]}
                onClick={() => go(`edit/${move(row, column, to).join("/")}` as `edit/${string}`)}
              >
                <Icon name={to satisfies IconName} />
              </button>
            ))}
          </div>
          <div class="tool-keys">
            <button
              type="button"
              class="control danger"
              onClick={() => {
                back();
                changeRows((rows) => void rows[row]!.controls.splice(column, 1));
              }}
            >
              {text.remove}
            </button>
            <button type="button" class="control primary" onClick={() => back()}>
              {text.done}
            </button>
          </div>
        </div>
      </div>
    </Marked.Provider>
  );
}

const KINDS = ["keys", "text", "launch", "focus", "media", "media_seek", "volume", "power", "command", "script", "http", "wait"] as const;

const EMPTY: { [K in Action["do"]]: Extract<Action, { do: K }> } = {
  keys: { do: "keys", keys: "" },
  text: { do: "text", text: "" },
  launch: { do: "launch", app: "" },
  focus: { do: "focus", app: "" },
  media: { do: "media", command: "play_pause" },
  media_seek: { do: "media_seek", offset_ms: 10_000 },
  volume: { do: "volume", set: { mute: "toggle" } as VolumeChange },
  power: { do: "power", action: "lock" },
  command: { do: "command", argv: [] },
  script: { do: "script", interpreter: "bash", source: "" },
  http: { do: "http", method: "GET", url: "" },
  wait: { do: "wait", ms: 500 },
};

interface StepsProps {
  head: string;
  steps: Action[];
  onChange(steps: Action[]): void;
  /** The steps may use what the person chose or wrote. */
  hasValue?: boolean;
}

let freshKey = 0;

function Steps({ head, steps, onChange, hasValue = false }: StepsProps) {
  const text = useText();
  const put = (index: number, step: Action) => onChange(steps.map((old, i) => (i === index ? step : old)));
  /** Steps have no names of their own, but their fields must not pass to a neighbour. */
  const keys = useRef<number[]>([]);
  /** What was written into a step before it became another kind. */
  const written = useRef(new Map<string, Action>());
  while (keys.current.length < steps.length) keys.current.push(freshKey++);
  return (
    <section class="steps">
      <h2 class="list-head">{head}</h2>
      <div class="group">
        {steps.map((step, index) => (
          <div class="step" key={keys.current[index]}>
            <div class="step-head">
              <Select
                label={head}
                value={step.do}
                options={pick(KINDS, text.steps)}
                onChange={(kind) => {
                  if (kind === step.do) return;
                  const key = keys.current[index];
                  written.current.set(`${key} ${step.do}`, step);
                  put(index, written.current.get(`${key} ${kind}`) ?? EMPTY[kind]);
                }}
              />
              <button
                type="button"
                class="round"
                aria-label={`${text.remove}: ${text.steps[step.do]}`}
                onClick={() => {
                  keys.current.splice(index, 1);
                  onChange(steps.filter((_, i) => i !== index));
                }}
              >
                <Icon name="close" />
              </button>
            </div>
            <Details of={step} put={(next) => put(index, next)} hasValue={hasValue} />
          </div>
        ))}
        <button type="button" class={useContext(Marked) && steps.length === 0 ? "link missing" : "link"} onClick={() => onChange([...steps, EMPTY.keys])}>
          <Icon name="plus" />
          {text.addStep}
        </button>
      </div>
    </section>
  );
}

const METHODS: HttpMethod[] = ["GET", "POST", "PUT", "PATCH", "DELETE"];
const INTERPRETERS: Interpreter[] = ["bash", "sh", "python3"];
const COMMANDS: MediaCommand[] = ["play_pause", "play", "pause", "stop", "next", "previous"];
/** In milliseconds. Phones have no minus among their digits, so this is chosen and not written. */
const JUMPS = [-60_000, -30_000, -10_000, -5_000, 5_000, 10_000, 30_000, 60_000];
const LEVELS: Record<"louder" | "quieter" | "mute", VolumeChange> = {
  louder: { delta: 0.05 } as VolumeChange,
  quieter: { delta: -0.05 } as VolumeChange,
  mute: { mute: "toggle" } as VolumeChange,
};

function Details({ of, put, hasValue }: { of: Action; put(next: Action): void; hasValue: boolean }) {
  const text = useText();
  const lacks = lackOf(of) !== null;
  switch (of.do) {
    case "keys":
      return <Bare label={text.steps.keys} example="ctrl+shift+t" lacks={lacks} value={of.keys} onChange={(keys) => put({ ...of, keys: keys.trim().toLowerCase() })} />;
    case "text":
      return <Bare label={text.steps.text} lacks={lacks} value={of.text} onChange={(value) => put({ ...of, text: value })} />;
    case "launch":
    case "focus":
      return <App lacks={lacks} value={of.app} onChange={(app) => put({ ...of, app })} />;
    case "media":
      return <Select label={text.steps.media} value={of.command} options={pick(COMMANDS, text.mediaCommands)} onChange={(command) => put({ ...of, command })} />;
    case "media_seek": {
      const jumps = [...new Set([...JUMPS, of.offset_ms])].sort((a, b) => a - b);
      return (
        <Select
          label={text.steps.media_seek}
          value={String(of.offset_ms)}
          options={jumps.map((ms) => [String(ms), text.jump(ms / 1000)])}
          onChange={(ms) => put({ ...of, offset_ms: Number(ms) })}
        />
      );
    }
    case "volume": {
      const { delta, mute } = of.set;
      const now = delta ? (delta > 0 ? "louder" : "quieter") : mute ? "mute" : "";
      const names = pick(["louder", "quieter", "mute"] as const, text.levels);
      return (
        <Select
          label={text.steps.volume}
          value={now}
          options={now ? names : [["", "–"], ...names]}
          onChange={(level) => level && put({ ...of, set: LEVELS[level] })}
        />
      );
    }
    case "power":
      return (
        <Select
          label={text.steps.power}
          value={of.action}
          options={pick(Object.keys(text.powerActions) as PowerAction[], text.powerActions)}
          onChange={(action) => put({ ...of, action })}
        />
      );
    case "command":
      return <Command argv={of.argv} lacks={lacks} hasValue={hasValue} onChange={(argv) => put({ ...of, argv })} />;
    case "script":
      return (
        <>
          <Select
            label={text.steps.script}
            value={of.interpreter}
            options={INTERPRETERS.map((name) => [name, name])}
            onChange={(interpreter) => put({ ...of, interpreter })}
          />
          <Area label={text.steps.script} lacks={lacks} value={of.source} onChange={(source) => put({ ...of, source })} />
        </>
      );
    case "http":
      return (
        <>
          <Select label={text.steps.http} value={of.method} options={METHODS.map((name) => [name, name])} onChange={(method) => put({ ...of, method })} />
          <Bare label={text.address} example="http://lamp.local/toggle" lacks={lacks} value={of.url} onChange={(url) => put({ ...of, url: url.trim() })} />
          {of.method !== "GET" && <Area label={text.body} value={of.body ?? ""} onChange={(body) => put({ ...of, body: body || undefined })} />}
        </>
      );
    case "wait":
      return <NumberInput label={text.milliseconds} value={of.ms} onChange={(ms) => put({ ...of, ms: Math.min(10_000, Math.max(0, ms)) })} />;
  }
}

/** Keeps what is written as it is; the parts would lose a space at the end. */
function Command({ argv, lacks, hasValue, onChange }: { argv: string[]; lacks: boolean; hasValue: boolean; onChange(argv: string[]): void }) {
  const text = useText();
  const [line, setLine] = useState(join(argv));
  return (
    <Bare
      label={text.steps.command}
      example={hasValue ? "brightnessctl set {value}%" : "notify-send hello"}
      lacks={lacks}
      value={line}
      onChange={(value) => {
        setLine(value);
        onChange(split(value));
      }}
    />
  );
}

interface AppProps {
  value: string;
  lacks: boolean;
  onChange(app: string): void;
}

function App(props: AppProps) {
  const canList = session.has("apps") && session.allows("launch");
  return canList ? <KnownApp {...props} /> : <AppName {...props} />;
}

function AppName(props: AppProps) {
  const text = useText();
  return <Bare label={text.application} example="org.kde.dolphin" {...props} />;
}

function KnownApp({ value, lacks, onChange }: AppProps) {
  const isMissing = useContext(Marked) && lacks;
  const text = useText();
  const [apps] = useAnswer({ type: "apps.list" }, "apps");
  // It could not be gone to before the list was there.
  useLayoutEffect(() => {
    if (apps && isMissing && document.activeElement === document.body) focusMissing(document.body);
  }, [apps !== null]);
  if (!apps) return null;
  const known = apps.map(({ id, name }): [string, string] => [id, name]);
  const missing: [string, string][] = known.some(([id]) => id === value) ? [] : [[value, value || "–"]];
  return <Select label={text.application} missing={isMissing} value={value} options={[...missing, ...known]} onChange={onChange} />;
}

const pick = <K extends string>(names: readonly K[], labels: Record<K, string>): [K, string][] =>
  names.map((name) => [name, labels[name]]);

function Select<K extends string>({ options, ...rest }: { label: string; missing?: boolean; value: K; options: [K, string][]; onChange(value: K): void }) {
  return <Pick {...rest} options={options.map(([value, label]) => ({ value, label }))} />;
}

/** What it holds carries the same words for screen readers. */
function Line({ label, children }: { label: string; children: ComponentChildren }) {
  return (
    <div class="row">
      <span aria-hidden="true">{label}</span>
      {children}
    </div>
  );
}

interface InputProps {
  label: string;
  value: string;
  example?: string;
  /** Without it the control does nothing. */
  lacks?: boolean;
  onChange(value: string): void;
}

function Input(props: InputProps) {
  return (
    <Line label={props.label}>
      <Bare {...props} />
    </Line>
  );
}

/** Its label is only for screen readers, because the line above it says the same. */
function Bare({ label, value, example, lacks = false, onChange }: InputProps) {
  const isMissing = useContext(Marked) && lacks;
  return (
    <input
      type="text"
      class={isMissing ? "missing" : undefined}
      aria-invalid={isMissing}
      aria-label={label}
      autocapitalize="off"
      autocomplete="off"
      spellcheck={false}
      placeholder={example}
      value={value}
      onInput={(event) => onChange(event.currentTarget.value)}
    />
  );
}

function NumberInput({ label, value, onChange }: { label: string; value: number; onChange(value: number): void }) {
  return (
    <Line label={label}>
      <input
        type="number"
        aria-label={label}
        value={value}
        onChange={(event) => Number.isFinite(event.currentTarget.valueAsNumber) && onChange(event.currentTarget.valueAsNumber)}
      />
    </Line>
  );
}

function Area({ label, value, lacks = false, onChange }: InputProps) {
  const isMissing = useContext(Marked) && lacks;
  return (
    <textarea
      class={isMissing ? "code missing" : "code"}
      aria-invalid={isMissing}
      rows={4}
      aria-label={label}
      autocapitalize="off"
      spellcheck={false}
      value={value}
      onInput={(event) => onChange(event.currentTarget.value)}
    />
  );
}
