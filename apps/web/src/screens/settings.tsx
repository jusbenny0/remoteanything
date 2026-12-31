import { hasVolumeKeys } from "../media/keys.tsx";
import { canPoint, mayPoint } from "../pointer/air.ts";
import { CHOICE, COLOURS } from "../state/colours.ts";
import { canBeWhole, canStayAwake, installing, isWhole, setWhole } from "../state/device.ts";
import { say } from "../state/notice.ts";
import type { Settings as Known } from "../state/settings.ts";
import { change, setPointerSpeed, settings } from "../state/settings.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Icon } from "../ui/icon.tsx";
import { Pick } from "../ui/pick.tsx";
import { Version } from "./version.tsx";

/** What is kept on this device: the pointer, the device itself, and how it all looks. */
export function Settings() {
  const text = useText();
  const whole = useValue(isWhole);
  const prompt = useValue(installing);
  const hasDevice = "vibrate" in navigator || hasVolumeKeys || canStayAwake || canBeWhole;
  return (
    <div class="list-page bare calm">
      <Version first />
      <div class="group">
        <Slider name="pointerSpeed" label={text.pointerSpeed} max={5} onChange={setPointerSpeed} />
        <Slider name="scrollSpeed" label={text.scrollSpeed} max={3} onChange={(scrollSpeed) => change({ scrollSpeed })} />
        <Switch name="naturalScroll" label={text.naturalScroll} note={text.notes.naturalScroll} />
        <Switch name="clickButtons" label={text.mouseButtons} note={text.notes.mouseButtons} />
        {canPoint && <AirSwitch />}
      </div>
      {hasDevice && (
        <div class="group">
          {"vibrate" in navigator && <Switch name="vibration" label={text.vibration} />}
          {hasVolumeKeys && <Switch name="volumeKeys" label={text.volumeKeys} />}
          {canStayAwake && <Switch name="stayAwake" label={text.stayAwake} />}
          {canBeWhole && (
            <label class="row">
              <span>{text.wholeScreen}</span>
              <input type="checkbox" role="switch" checked={whole} onChange={() => void setWhole(!whole)} />
            </label>
          )}
        </div>
      )}
      <div class="group">
        <Choice name="theme" label={text.theme} options={{ auto: text.automatic, light: text.light, dark: text.dark }} />
        <Colours />
        <Choice name="language" label={text.language} options={{ auto: text.automatic, cs: "Čeština", en: "English" }} />
      </div>
      <Version />
      {prompt && (
        <button type="button" class="button" onClick={() => void prompt.prompt().then(() => installing.set(null))}>
          {text.install}
        </button>
      )}
    </div>
  );
}

/** The browser may ask whether the page may feel how the phone moves. */
function AirSwitch() {
  const text = useText();
  const { airMouse } = useValue(settings);
  return (
    <label class="row">
      <Named label={text.airMouse} note={text.notes.airMouse} />
      <input
        aria-label={text.airMouse}
        type="checkbox"
        role="switch"
        checked={airMouse}
        onChange={async (event) => {
          const box = event.currentTarget;
          const wanted = !airMouse && (await mayPoint());
          if (!airMouse && !wanted) say((text) => text.noSensors);
          change({ airMouse: wanted });
          box.checked = wanted;
        }}
      />
    </label>
  );
}

/** What something is called, and what it does where the name does not tell. */
function Named({ label, note }: { label: string; note?: string | undefined }) {
  return (
    <span>
      {label}
      {note && <small>{note}</small>}
    </span>
  );
}

/** The colour of everything that has none of its own. */
function Colours() {
  const text = useText();
  const { colour } = useValue(settings);
  return (
    <div class="row">
      <span aria-hidden="true">{text.colour}</span>
      <div class="swatches" role="radiogroup" aria-label={text.colour}>
        {CHOICE.map((name) => (
          <label key={name}>
            <input
              type="radio"
              name="colour"
              aria-label={text.colours[name]}
              checked={name === colour}
              onChange={() => change({ colour: name })}
            />
            <span style={{ background: COLOURS[name].deep }}>{name === colour && <Icon name="tick" />}</span>
          </label>
        ))}
      </div>
    </div>
  );
}

interface SliderProps {
  name: "pointerSpeed" | "scrollSpeed";
  label: string;
  max: number;
  onChange(value: number): void;
}

function Slider({ name, label, max, onChange }: SliderProps) {
  const value = useValue(settings)[name];
  return (
    <label class="row">
      <span>{label}</span>
      <input
        type="range"
        min="0.4"
        max={max}
        step="0.1"
        value={value}
        onInput={(event) => onChange(Number(event.currentTarget.value))}
      />
    </label>
  );
}

interface SwitchProps {
  name: "naturalScroll" | "clickButtons" | "vibration" | "volumeKeys" | "stayAwake";
  label: string;
  note?: string;
}

function Switch({ name, label, note }: SwitchProps) {
  const value = useValue(settings)[name];
  return (
    <label class="row">
      <Named label={label} note={note} />
      <input type="checkbox" role="switch" aria-label={label} checked={value} onChange={() => change({ [name]: !value })} />
    </label>
  );
}

function Choice<K extends "theme" | "language">(props: {
  name: K;
  label: string;
  options: Record<Known[K], string>;
}) {
  const value = useValue(settings)[props.name];
  return (
    <div class="row">
      <span aria-hidden="true">{props.label}</span>
      <Pick
        label={props.label}
        value={value as string}
        options={Object.entries<string>(props.options).map(([value, label]) => ({ value, label }))}
        onChange={(value) => change({ [props.name]: value })}
      />
    </div>
  );
}
