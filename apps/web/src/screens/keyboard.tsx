import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useReducer, useRef, useState } from "preact/hooks";
import type { Key } from "../keyboard/keys.ts";
import { BAR, comboOf, fullKeyboard, isModifier } from "../keyboard/keys.ts";
import { combination, isShortcut, latched, shortcut, touchKey, typeDrawn, unwritable, write } from "../keyboard/press.ts";
import { GUARD, Typist } from "../keyboard/typist.ts";
import { canListen, listen } from "../keyboard/voice.ts";
import { Writer } from "../keyboard/writer.ts";
import { Touchpad } from "../pointer/touchpad.tsx";
import { useHold, whileHeld } from "../state/letgo.ts";
import { link } from "../state/link.ts";
import { say as notify } from "../state/notice.ts";
import { change, settings } from "../state/settings.ts";
import { language, useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Icon } from "../ui/icon.tsx";

const WIDE = matchMedia("(min-width: 640px)");

/** Outlives the screen, and so does what it could not write yet. */
const writer = new Writer((step) => write(step), (sure) => notify((text) => (sure ? text.notArrived : text.maybeNotArrived)("")));

export function Keyboard() {
  const { fullKeyboard: full } = useValue(settings);
  return full ? <Full /> : <Phone last={<Toggle />}><Touchpad /></Phone>;
}

/** The keyboard of the phone, with the keys it lacks in a bar above it. `children` fill the room that is left. */
export function Phone({ last, children }: { last: ComponentChildren; children: ComponentChildren }) {
  const text = useText();
  const { is } = useValue(link);
  const field = useRef<HTMLTextAreaElement>(null);
  const [empty, setEmpty] = useState(true);
  const [, render] = useReducer((count: number) => count + 1, 0);
  const refused = useValue(unwritable);

  const show = () => {
    const area = field.current;
    if (!area) return;
    setEmpty(area.value === GUARD || area.value === "");
    // As high as the text, so that it stands right above the keys.
    area.style.height = "0";
    area.style.height = `${area.scrollHeight}px`;
  };
  const put = (value: string) => {
    const area = field.current;
    if (!area) return;
    // The cursor stays behind the same letter, though the guard may be new.
    const behind = area.value.length - area.selectionStart;
    area.value = value;
    area.selectionStart = area.selectionEnd = Math.max(1, value.length - behind);
    show();
  };
  const { stranded } = writer;
  /** The cursor on the computer goes somewhere else. */
  const leave = () => {
    writer.leave();
    put(writer.field);
  };

  useLayoutEffect(() => {
    writer.onChange = () => {
      put(writer.field);
      render(null);
    };
    put(writer.field);
    // Still within the touch that led here, otherwise no keyboard would come up.
    field.current!.focus({ preventScroll: true });
    return () => {
      writer.onChange = null;
      writer.leave();
    };
  }, []);

  const follow = (composing: boolean) => {
    const { value } = field.current!;
    if (isShortcut()) {
      const before = writer.field;
      shortcut(new Typist(before.replace(GUARD, "")).follow(value).steps);
      return leave();
    }
    const waited = writer.stranded;
    const replace = writer.input(value, composing);
    if (replace !== null) put(replace);
    else show();
    if (waited || writer.stranded) render(null);
  };

  /** Puts spoken words behind what is written. */
  const say = (words: string) => {
    const area = field.current!;
    const before = area.value.replace(GUARD, "");
    area.value = `${area.value}${/\S$/.test(before) ? " " : ""}${words}`;
    follow(false);
  };

  return (
    <div class="keyboard">
      {/* Room that is left points at the next field to write into. */}
      <div class="writing-pad" onPointerDown={leave}>
        {children}
      </div>
      {stranded && (
        <div class="stranded" role="status" onMouseDown={(event) => event.preventDefault()}>
          <p>
            {refused && `${text.errors.unsupported_text} `}
            {(stranded.sure ? text.notArrived : text.maybeNotArrived)(stranded.text.trim())}
          </p>
          <button type="button" class="button" disabled={is !== "ready"} onClick={() => writer.send()}>
            {text.send}
          </button>
          <button
            type="button"
            class="round"
            aria-label={text.discard}
            onClick={() => {
              writer.reset();
              put(writer.field);
              render(null);
            }}
          >
            <Icon name="close" />
          </button>
        </div>
      )}
      <div class="writing">
        <textarea
          ref={field}
          aria-label={text.keyboard}
          autocapitalize="off"
          autocomplete="off"
          enterkeyhint="enter"
          onInput={(event) => follow((event as InputEvent).isComposing)}
          onCompositionEnd={() => follow(false)}
          onKeyDown={(event) => {
            const combo = comboOf(event);
            if (!combo) return;
            event.preventDefault();
            combination(combo);
            leave();
          }}
        />
        {canListen && <Voice heard={say} />}
        {empty && <p class="writing-hint">{refused ? text.errors.unsupported_text : text.writeHere}</p>}
      </div>
      <div class="keys" onPointerDown={leave}>
        {BAR.map((row, index) => (
          <Row key={index} keys={row}>
            {index === BAR.length - 1 && last}
          </Row>
        ))}
      </div>
    </div>
  );
}

/** Writes what is said, until it is pressed again or nobody speaks. */
function Voice({ heard }: { heard(words: string): void }) {
  const text = useText();
  const stop = useRef<(() => void) | null>(null);
  const [isOn, setOn] = useState(false);
  // The words belong into the field as it is when they come.
  const latest = useRef(heard);
  latest.current = heard;
  const end = () => {
    stop.current?.();
    stop.current = null;
    setOn(false);
  };
  useEffect(() => whileHeld(end), []);
  useEffect(() => end, []);
  const start = () => {
    stop.current = listen(
      (words) => latest.current(words),
      (error) => {
        stop.current = null;
        setOn(false);
        if (error) notify((text) => (error === "not-allowed" ? text.noMicrophone : text.failed));
      },
    );
    setOn(true);
  };
  return (
    <button
      type="button"
      class="round voice"
      aria-label={text.voice}
      aria-pressed={isOn}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => (isOn ? end() : start())}
    >
      <Icon name="microphone" />
    </button>
  );
}

function Full() {
  const wide = useMedia(WIDE);
  const rows = fullKeyboard(wide, language() === "cs");
  useEffect(() => {
    const down = (event: KeyboardEvent) => {
      if (document.querySelector("dialog[open]")) return;
      const combo = comboOf(event);
      if (combo) combination(combo);
      // Space and Enter press the button that was reached with Tab.
      else if (/^( |Enter)$/.test(event.key) && document.querySelector("button:focus-visible")) return;
      else if ([...event.key].length === 1) typeDrawn([{ type: event.key }]);
      else if (event.key === "Backspace" || event.key === "Enter") {
        typeDrawn([{ key: event.key === "Enter" ? "enter" : "backspace", times: 1 }]);
      } else return;
      event.preventDefault();
    };
    addEventListener("keydown", down);
    return () => removeEventListener("keydown", down);
  }, []);
  return (
    <div class="keyboard">
      <div class="keys full">
        {rows.map((row, index) => (
          <Row key={index} keys={row}>
            {index === rows.length - 1 && <Toggle />}
          </Row>
        ))}
      </div>
    </div>
  );
}

function Row({ keys, children }: { keys: Key[]; children?: ComponentChildren }) {
  return (
    <div class="key-row">
      {keys.map((key) => (
        <DrawnKey key={key.key} of={key} />
      ))}
      {children}
    </div>
  );
}

function DrawnKey({ of }: { of: Key }) {
  const text = useText();
  const on = useValue(latched);
  const hold = useHold(() => touchKey(of));
  const shift = on.has("shift");
  const label = shift ? (of.shifted ?? (of.label.length === 1 ? of.label.toUpperCase() : of.label)) : of.label;
  return (
    <button
      type="button"
      class={`key${of.label.length > 1 ? " word" : ""}`}
      style={{ flexGrow: of.width ?? 1 }}
      aria-label={text.keys[of.key] ?? label}
      aria-pressed={isModifier(of.key) ? on.has(of.key) : undefined}
      {...hold}
      // Keeps the focus in the text field, and with it the keyboard of the phone.
      onMouseDown={(event) => event.preventDefault()}
      onClick={(event) => {
        if (event.detail !== 0) return;
        const touch = touchKey(of);
        touch.lift?.();
        touch.end?.();
      }}
    >
      {label}
    </button>
  );
}

/** Between the keyboard of the phone and the whole one. */
function Toggle() {
  const text = useText();
  const { fullKeyboard: full } = useValue(settings);
  return (
    <button
      type="button"
      class="key"
      aria-label={full ? text.phoneKeyboard : text.wholeKeyboard}
      onClick={() => change({ fullKeyboard: !full })}
    >
      <Icon name={full ? "phone" : "keyboard"} />
    </button>
  );
}

function useMedia(query: MediaQueryList): boolean {
  const [matches, setMatches] = useState(query.matches);
  useEffect(() => {
    const update = () => setMatches(query.matches);
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, [query]);
  return matches;
}
