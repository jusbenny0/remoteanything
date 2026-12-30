import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Key } from "../keyboard/keys.ts";
import { BAR, comboOf, fullKeyboard } from "../keyboard/keys.ts";
import { isShortcut, latched, shortcut, touchKey, unwritable, write } from "../keyboard/press.ts";
import { GUARD, Typist } from "../keyboard/typist.ts";
import { Touchpad } from "../pointer/touchpad.tsx";
import { computer } from "../state/link.ts";
import { change, settings } from "../state/settings.ts";
import { language, useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Icon } from "../ui/icon.tsx";

const WIDE = matchMedia("(min-width: 640px)");

export function Keyboard() {
  const { fullKeyboard: full } = useValue(settings);
  return full ? <Full /> : <Phone />;
}

/** The keyboard of the phone, with the keys it lacks in a bar above it. */
function Phone() {
  const text = useText();
  const field = useRef<HTMLTextAreaElement>(null);
  const [empty, setEmpty] = useState(true);
  const [typist] = useState(() => new Typist());
  const refused = useValue(unwritable);

  const show = (value: string) => {
    setEmpty(value === GUARD || value === "");
    const area = field.current!;
    // As high as the text, so that it stands right above the keys.
    area.style.height = "0";
    area.style.height = `${area.scrollHeight}px`;
  };
  const put = (value: string) => {
    field.current!.value = value;
    show(value);
  };
  const begin = () => put(typist.reset());

  useLayoutEffect(() => {
    begin();
    // Still within the touch that led here, otherwise no keyboard would come up.
    field.current!.focus({ preventScroll: true });
  }, []);
  useEffect(() => {
    if (refused) begin();
  }, [refused]);

  const onInput = () => {
    const { value } = field.current!;
    const { steps, replace } = typist.follow(value);
    if (!computer()) return begin();
    if (isShortcut()) {
      shortcut(steps);
      return begin();
    }
    void write(steps);
    if (replace !== null) put(replace);
    else show(value);
  };

  return (
    <div class="keyboard">
      {/* Room that is left points at the next field to write into. */}
      <div class="writing-pad" onPointerDown={begin}>
        <Touchpad />
      </div>
      <div class="writing">
        <textarea
          ref={field}
          aria-label={text.keyboard}
          autocapitalize="off"
          autocomplete="off"
          enterkeyhint="enter"
          onInput={onInput}
          onKeyDown={(event) => {
            const combo = comboOf(event);
            if (!combo) return;
            event.preventDefault();
            computer()?.tell({ type: "key.combo", keys: combo });
            begin();
          }}
        />
        {empty && <p class="writing-hint">{refused ? text.unwritable : text.writeHere}</p>}
      </div>
      <div class="keys" onPointerDown={begin}>
        {BAR.map((row, index) => (
          <Row key={index} keys={row}>
            {index === BAR.length - 1 && <Toggle />}
          </Row>
        ))}
      </div>
    </div>
  );
}

function Full() {
  const wide = useMedia(WIDE);
  const rows = fullKeyboard(wide, language() === "cs");
  useEffect(() => {
    const down = (event: KeyboardEvent) => {
      if (document.querySelector("dialog[open]")) return;
      const combo = comboOf(event);
      if (combo) computer()?.tell({ type: "key.combo", keys: combo });
      else if ([...event.key].length === 1) void write([{ type: event.key }]);
      else if (event.key === "Backspace" || event.key === "Enter") {
        void write([{ key: event.key === "Enter" ? "enter" : "backspace", times: 1 }]);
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

function Row({ keys, children }: { keys: Key[]; children?: preact.ComponentChildren }) {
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
  const lift = useRef<(() => void) | null>(null);
  const shift = on.has("shift");
  const label = shift ? (of.shifted ?? (of.label.length === 1 ? of.label.toUpperCase() : of.label)) : of.label;
  return (
    <button
      type="button"
      class={`key${of.label.length > 1 ? " word" : ""}`}
      style={{ flexGrow: of.width ?? 1 }}
      aria-label={text.keys[of.key] ?? label}
      aria-pressed={(on as ReadonlySet<string>).has(of.key) || undefined}
      // Keeps the focus in the text field, and with it the keyboard of the phone.
      onMouseDown={(event) => event.preventDefault()}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        lift.current = touchKey(of);
      }}
      onLostPointerCapture={() => {
        lift.current?.();
        lift.current = null;
      }}
      onContextMenu={(event) => event.preventDefault()}
      onClick={(event) => event.detail === 0 && touchKey(of)()}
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
