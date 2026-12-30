import { canPoint, mayPoint } from "../pointer/air.ts";
import { canBeWhole, canStayAwake, installing, isWhole, setWhole } from "../state/device.ts";
import { say } from "../state/notice.ts";
import type { Settings as Known } from "../state/settings.ts";
import { change, settings } from "../state/settings.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Pick } from "../ui/pick.tsx";

/** What is kept on this device: the pointer, the device itself, and how it all looks. */
export function Settings() {
  const text = useText();
  const whole = useValue(isWhole);
  const prompt = useValue(installing);
  const hasDevice = "vibrate" in navigator || canStayAwake || canBeWhole;
  return (
    <div class="list-page">
      <div class="group">
        <Slider name="pointerSpeed" label={text.pointerSpeed} />
        <Slider name="scrollSpeed" label={text.scrollSpeed} />
        <Switch name="naturalScroll" label={text.naturalScroll} />
        <Switch name="clickButtons" label={text.mouseButtons} />
        {canPoint && <AirSwitch />}
      </div>
      {hasDevice && (
        <div class="group">
          {"vibrate" in navigator && <Switch name="vibration" label={text.vibration} />}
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
        <Choice name="language" label={text.language} options={{ auto: text.automatic, cs: "Čeština", en: "English" }} />
      </div>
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
      <span>{text.airMouse}</span>
      <input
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

function Slider({ name, label }: { name: "pointerSpeed" | "scrollSpeed"; label: string }) {
  const value = useValue(settings)[name];
  return (
    <label class="row">
      <span>{label}</span>
      <input
        type="range"
        min="0.4"
        max="3"
        step="0.1"
        value={value}
        onInput={(event) => change({ [name]: Number(event.currentTarget.value) })}
      />
    </label>
  );
}

function Switch({ name, label }: { name: "naturalScroll" | "clickButtons" | "vibration" | "stayAwake"; label: string }) {
  const value = useValue(settings)[name];
  return (
    <label class="row">
      <span>{label}</span>
      <input type="checkbox" role="switch" checked={value} onChange={() => change({ [name]: !value })} />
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
