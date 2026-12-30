import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import { NowPlaying } from "../media/now-playing.tsx";
import { usePlayer } from "../media/players.ts";
import { Volume } from "../media/volume.tsx";
import { Touchpad } from "../pointer/touchpad.tsx";
import type { Face, RemoteState, Value } from "../protocol/messages.ts";
import { computer } from "../state/link.ts";
import { useHold } from "../state/letgo.ts";
import { visit } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { tick } from "../ui/feel.ts";
import { Sign } from "../ui/sign.tsx";
import { Icon } from "../ui/icon.tsx";
import { BESIDE, Pick } from "../ui/pick.tsx";
import { Slider } from "../ui/slider.tsx";
import { iconFor } from "./icons.ts";
import { isOn } from "./value.ts";

type Of<T extends Face["type"]> = Extract<Face, { type: T }>;

export interface Panel {
  /** Performs a control; `null` while the computer is away. */
  run(control: string, value?: Value): Promise<void>;
  state: RemoteState | null;
  /** The keyboard is about to open from this remote. */
  keyboard(): void;
}

/** Only what is started or ended has a colour, the rest stays calm. */
function toneOf(icon: string | null | undefined): string {
  if (icon === "close" || icon === "power") return " harm";
  return icon === "play" || icon === "play-pause" ? " play" : "";
}

const FIRST_REPEAT = 420;
/** The computer takes at most ten in a second. */
const REPEAT = 100;

/** Draws any control. Everything it knows comes from the definition. */
export function ControlView({ of, panel, main = false }: { of: Face; panel: Panel; main?: boolean }) {
  switch (of.type) {
    case "button":
      return of.hold ? <HoldButton of={of} hold={of.hold} /> : <Button of={of} panel={panel} main={main} />;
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
      return <OpenKeyboard panel={panel} />;
    case "now_playing":
      return <Playing prefix={of.player ?? ""} />;
    default:
      // A newer agent may know controls that this page does not.
      return null;
  }
}

function Button({ of, panel, main }: { of: Of<"button">; panel: Panel; main: boolean }) {
  const [busy, setBusy] = useState(false);
  const press = async () => {
    const slow = setTimeout(() => setBusy(true), 300);
    await panel.run(of.id);
    clearTimeout(slow);
    setBusy(false);
  };
  const hold = useHold(() => {
    tick();
    if (!of.repeat) return {};
    // Each touch has its own, so that a new one does not wake the one before.
    let going = true;
    void (async () => {
      await press();
      await pause(FIRST_REPEAT);
      while (going) {
        await panel.run(of.id);
        await pause(REPEAT);
      }
    })();
    return { end: () => (going = false) };
  });
  return (
    <button
      type="button"
      class={`control${main ? " main" : toneOf(of.icon)}`}
      aria-label={of.label}
      aria-busy={busy}
      {...hold}
      onClick={(event) => (!of.repeat || event.detail === 0) && void press()}
    >
      <Sign icon={iconFor(of.icon)} label={of.label} />
    </button>
  );
}

function HoldButton({ of, hold: key }: { of: Of<"button">; hold: string }) {
  const hold = useHold(() => {
    tick();
    const connection = computer();
    connection?.keyDown(key);
    return { end: () => connection?.keyUp(key) };
  });
  return (
    <button
      type="button"
      class="control"
      aria-label={of.label}
      {...hold}
      onClick={(event) => event.detail === 0 && computer()?.tell({ type: "key.event", key, action: "click" })}
    >
      <Sign icon={iconFor(of.icon)} label={of.label} />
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
      <Sign icon={iconFor(of.icon)} label={of.label} />
    </button>
  );
}

function Choice({ of, panel }: { of: Of<"list">; panel: Panel }) {
  const items = panel.state?.items?.[of.id] ?? of.items ?? [];
  const chosen = panel.state?.values[of.id];
  const current = chosen === undefined ? "" : String(chosen);
  if (items.length <= BESIDE) {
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
      <Pick label={of.label} value={current} options={items} onChange={(value) => void panel.run(of.id, value)} />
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

function OpenKeyboard({ panel }: { panel: Panel }) {
  const text = useText();
  return (
    <button type="button" class="control" aria-label={text.keyboard} onClick={() => {
      visit("keyboard");
      panel.keyboard();
    }}>
      <Sign icon="keyboard" label={text.keyboard} />
    </button>
  );
}

function Playing({ prefix }: { prefix: string }) {
  const text = useText();
  const known = usePlayer(prefix);
  if (!known) return null;
  return known.player ? <NowPlaying player={known.player} plain /> : <p class="nothing">{text.nothingPlays}</p>;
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

