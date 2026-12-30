import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import { openDraft } from "../editor/draft.ts";
import { canPoint, mayPoint } from "../pointer/air.ts";
import { canBeWhole, canStayAwake, installing, isWhole, setWhole } from "../state/device.ts";
import { computer, link, session } from "../state/link.ts";
import { say } from "../state/notice.ts";
import { close, go } from "../state/route.ts";
import type { Settings } from "../state/settings.ts";
import { change, settings } from "../state/settings.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { useAnswer } from "../tools/answer.ts";
import { Sheet } from "../ui/dialog.tsx";
import { Icon } from "../ui/icon.tsx";
import { Pick, PickSheet } from "../ui/pick.tsx";
import { Sure } from "../ui/sure.tsx";

export function Sheets() {
  const text = useText();
  return (
    <>
      <Sheet name="computer" label={session.computer?.name ?? text.computer}>
        <ComputerSheet />
      </Sheet>
      <Sheet name="settings" label={text.settings}>
        <SettingsSheet />
      </Sheet>
      <Sheet name="add" label={text.newRemote}>
        <button type="button" class="menu-entry" onClick={() => go("remotes/ready")}>
          <Icon name="remotes" />
          {text.readyRemotes}
        </button>
        <button type="button" class="menu-entry" onClick={() => {
            openDraft();
            go("edit");
          }}
        >
          <Icon name="edit" />
          {text.ownRemote}
        </button>
      </Sheet>
      <PickSheet />
    </>
  );
}

/** What there is to know about the connection, and the way to end it for good. */
function ComputerSheet() {
  const text = useText();
  const state = useValue(link);
  const delay = useDelay();
  return (
    <>
      <Fact label={text.status}>{state.is === "ready" ? text.connected : text.notConnected}</Fact>
      <Fact label={text.address}>{location.host}</Fact>
      <Fact label={text.delay}>{delay === null ? "–" : `${delay}\u00a0ms`}</Fact>
      {session.has("wake") && session.allows("wake") && <OwnMac />}
      {state.is === "ready" && (
        <Fact label={text.permissions}>
          {[...state.permissions].map((name) => text.permission[name] ?? name).join(", ")}
        </Fact>
      )}
      <Sure
        class="button danger"
        label={text.forget}
        ask={text.forgetSure}
        onSure={() => {
          close();
          session.forget();
        }}
      />
    </>
  );
}

/** For another computer that should be able to wake this one. */
function OwnMac() {
  const text = useText();
  const [wake] = useAnswer({ type: "wake.list" }, "wake");
  return wake?.own.length ? <Fact label={text.mac}>{wake.own.join(", ")}</Fact> : null;
}

/** Time to the computer and back, measured every second. */
function useDelay(): number | null {
  const [delay, setDelay] = useState<number | null>(null);
  useEffect(() => {
    const measure = async () => {
      const began = performance.now();
      const answered = await computer()?.alive();
      setDelay(answered ? Math.round(performance.now() - began) : null);
    };
    void measure();
    const timer = setInterval(measure, 1_000);
    return () => clearInterval(timer);
  }, []);
  return delay;
}

function Fact({ label, children }: { label: string; children: ComponentChildren }) {
  return (
    <dl class="row">
      <dt>{label}</dt>
      <dd>{children}</dd>
    </dl>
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

function SettingsSheet() {
  const text = useText();
  const whole = useValue(isWhole);
  const prompt = useValue(installing);
  return (
    <>
      <Slider name="pointerSpeed" label={text.pointerSpeed} />
      <Slider name="scrollSpeed" label={text.scrollSpeed} />
      <Switch name="naturalScroll" label={text.naturalScroll} />
      <Switch name="clickButtons" label={text.mouseButtons} />
      {"vibrate" in navigator && <Switch name="vibration" label={text.vibration} />}
      {canPoint && <AirSwitch />}
      {canStayAwake && <Switch name="stayAwake" label={text.stayAwake} />}
      {canBeWhole && (
        <label class="row">
          <span>{text.wholeScreen}</span>
          <input type="checkbox" role="switch" checked={whole} onChange={() => void setWhole(!whole)} />
        </label>
      )}
      <Choice
        name="theme"
        label={text.theme}
        options={{ auto: text.automatic, light: text.light, dark: text.dark }}
      />
      <Choice
        name="language"
        label={text.language}
        options={{ auto: text.automatic, cs: "Čeština", en: "English" }}
      />
      {prompt && (
        <button type="button" class="button" onClick={() => void prompt.prompt().then(() => installing.set(null))}>
          {text.install}
        </button>
      )}
    </>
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
  options: Record<Settings[K], string>;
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
