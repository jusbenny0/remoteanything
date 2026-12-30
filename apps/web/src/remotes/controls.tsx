import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { NowPlaying } from "../media/now-playing.tsx";
import { usePlayer } from "../media/players.ts";
import { Volume } from "../media/volume.tsx";
import { Touchpad } from "../pointer/touchpad.tsx";
import type { Face, RemoteState, Value } from "../protocol/messages.ts";
import { computer } from "../state/link.ts";
import { whileHeld } from "../state/letgo.ts";
import { go } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { tick } from "../ui/feel.ts";
import { Icon } from "../ui/icon.tsx";
import { Slider } from "../ui/slider.tsx";
import { iconFor } from "./icons.ts";
import { isOn } from "./value.ts";

type Of<T extends Face["type"]> = Extract<Face, { type: T }>;

export interface Panel {
  /** Performs a control; `null` while the computer is away. */
  run(control: string, value?: Value): Promise<void>;
  state: RemoteState | null;
}

const FIRST_REPEAT = 420;
/** The computer takes at most ten in a second. */
const REPEAT = 100;
/** Up to so many items are shown at once, more of them as a menu. */
const CHOICES = 4;

/** Draws any control. Everything it knows comes from the definition. */
export function ControlView({ of, panel }: { of: Face; panel: Panel }) {
  switch (of.type) {
    case "button":
      return of.hold ? <HoldButton of={of} hold={of.hold} /> : <Button of={of} panel={panel} />;
    case "toggle":
      return <Toggle of={of} panel={panel} />;
    case "slider":
      return (
        <Labelled label={of.label}>
          <Slider
            label={of.label}
            value={Number(panel.state?.values[of.id] ?? of.min)}
            min={of.min}
            max={of.max}
            step={of.step}
            onSlide={(value) => panel.run(of.id, value)}
          />
        </Labelled>
      );
    case "list":
      return <Choice of={of} panel={panel} />;
    case "field":
      return <Field of={of} panel={panel} />;
    case "value":
      return <Shown of={of} panel={panel} />;
    case "label":
      return <p class="control-label">{of.text}</p>;
    case "volume":
      return <Volume />;
    case "touchpad":
      return (
        <div class="control-touchpad">
          <Touchpad />
        </div>
      );
    case "keyboard":
      return <OpenKeyboard />;
    case "now_playing":
      return <Playing prefix={of.player ?? ""} />;
    default:
      // A newer agent may know controls that this page does not.
      return null;
  }
}

function Sign({ icon, label }: { icon?: string | null | undefined; label: string }) {
  const name = iconFor(icon);
  return name ? <Icon name={name} /> : <span>{label}</span>;
}

function Button({ of, panel }: { of: Of<"button">; panel: Panel }) {
  const [busy, setBusy] = useState(false);
  const pressed = useRef(false);
  const press = async () => {
    const slow = setTimeout(() => setBusy(true), 300);
    await panel.run(of.id);
    clearTimeout(slow);
    setBusy(false);
  };
  const hold = async () => {
    pressed.current = true;
    const ended = whileHeld(release);
    await press();
    await pause(FIRST_REPEAT);
    while (pressed.current) {
      await panel.run(of.id);
      await pause(REPEAT);
    }
    ended();
  };
  const release = () => void (pressed.current = false);
  useEffect(() => release, []);
  return (
    <button
      type="button"
      class="control"
      aria-label={of.label}
      aria-busy={busy}
      onPointerDown={(event) => {
        tick();
        if (!of.repeat) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        void hold();
      }}
      onLostPointerCapture={release}
      onContextMenu={(event) => event.preventDefault()}
      onClick={(event) => (!of.repeat || event.detail === 0) && void press()}
    >
      <Sign icon={of.icon} label={of.label} />
    </button>
  );
}

function HoldButton({ of, hold }: { of: Of<"button">; hold: string }) {
  return (
    <button
      type="button"
      class="control"
      aria-label={of.label}
      onPointerDown={(event) => {
        tick();
        event.currentTarget.setPointerCapture(event.pointerId);
        computer()?.keyDown(hold);
      }}
      onLostPointerCapture={() => computer()?.keyUp(hold)}
      onContextMenu={(event) => event.preventDefault()}
      onClick={(event) => event.detail === 0 && computer()?.tell({ type: "key.event", key: hold, action: "click" })}
    >
      <Sign icon={of.icon} label={of.label} />
    </button>
  );
}

function Toggle({ of, panel }: { of: Of<"toggle">; panel: Panel }) {
  const known = isOn(panel.state?.values[of.id]);
  // Without a state the last press is all that is known.
  const [guess, setGuess] = useState<boolean | null>(null);
  useEffect(() => setGuess(null), [panel.state]);
  const on = guess ?? known ?? false;
  return (
    <button
      type="button"
      class="control"
      aria-label={of.label}
      aria-pressed={on}
      onPointerDown={() => tick()}
      onClick={() => {
        setGuess(!on);
        void panel.run(of.id, !on);
      }}
    >
      <Sign icon={of.icon} label={of.label} />
    </button>
  );
}

function Choice({ of, panel }: { of: Of<"list">; panel: Panel }) {
  const items = panel.state?.items?.[of.id] ?? of.items ?? [];
  const chosen = panel.state?.values[of.id];
  const current = chosen === undefined ? "" : String(chosen);
  if (items.length <= CHOICES) {
    return (
      <div class="control-choices" role="group" aria-label={of.label}>
        {items.map(({ value, label }) => (
          <button
            key={value}
            type="button"
            class="control"
            aria-pressed={value === current}
            onPointerDown={() => tick()}
            onClick={() => void panel.run(of.id, value)}
          >
            {label}
          </button>
        ))}
      </div>
    );
  }
  return (
    <Labelled label={of.label}>
      <select
        aria-label={of.label}
        value={current}
        onChange={(event) => event.currentTarget.value && void panel.run(of.id, event.currentTarget.value)}
      >
        {!items.some((item) => item.value === current) && <option value="">–</option>}
        {items.map(({ value, label }) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </select>
    </Labelled>
  );
}

function Field({ of, panel }: { of: Of<"field">; panel: Panel }) {
  const text = useText();
  return (
    <form
      class="control-field"
      onSubmit={(event) => {
        event.preventDefault();
        const input = event.currentTarget.elements[0] as HTMLInputElement;
        void panel.run(of.id, input.value);
        input.select();
      }}
    >
      <input type="text" aria-label={of.label} placeholder={of.label} enterkeyhint="send" />
      <button type="submit" class="round" aria-label={text.send}>
        <Icon name="send" />
      </button>
    </form>
  );
}

function Shown({ of, panel }: { of: Of<"value">; panel: Panel }) {
  const value = panel.state?.values[of.id];
  return (
    <p class="control-value">
      {of.label && <span>{of.label}</span>}
      <output>{value === undefined ? "–" : String(value)}</output>
    </p>
  );
}

function OpenKeyboard() {
  const text = useText();
  return (
    <button type="button" class="control" aria-label={text.keyboard} onClick={() => go("keyboard")}>
      <Icon name="keyboard" />
    </button>
  );
}

function Playing({ prefix }: { prefix: string }) {
  const text = useText();
  const known = usePlayer(prefix);
  if (!known) return null;
  return known.player ? <NowPlaying player={known.player} /> : <p class="nothing">{text.nothingPlays}</p>;
}

function Labelled({ label, children }: { label: string; children: ComponentChildren }) {
  return (
    <div class="control-labelled">
      <span aria-hidden="true">{label}</span>
      {children}
    </div>
  );
}

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

