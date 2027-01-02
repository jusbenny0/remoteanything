import { useEffect, useReducer, useRef, useState } from "preact/hooks";
import type { Request } from "../protocol/messages.ts";
import { feed, useTopic } from "../state/feed.ts";
import { session } from "../state/link.ts";
import { say } from "../state/notice.ts";
import { useText } from "../state/text.ts";
import { useCalm } from "../ui/calm.ts";
import type { IconName } from "../ui/icon.tsx";
import { Pick } from "../ui/pick.tsx";
import { Slider } from "../ui/slider.tsx";
import { Sure } from "../ui/sure.tsx";
import { act, set } from "../state/act.ts";
import { percent, span } from "./units.ts";

type Action = Extract<Request, { type: "power" }>["action"];

/** What is used every day comes first, what ends the work last. */
const SIGNS: Record<Action, IconName> = {
  lock: "lock",
  screen_off: "computer",
  suspend: "sleep",
  hibernate: "snow",
  log_out: "logOut",
  reboot: "reload",
  power_off: "power",
};
/** What an agent without the newer requests can do. */
const ALWAYS: Action[] = ["lock", "suspend", "reboot", "power_off"];
/** The most used action that takes nothing back: leaving the desk. It is shown large. */
const MAIN: Action = "lock";
const MINUTES = [0, 15, 30, 60, 90, 120];
/** Before a person has read the initial screen and reached for a button, in ms. */
const SETTLED = 150;

export function Power() {
  const text = useText();
  const state = useTopic("power");
  const [delay, setDelay] = useState(0);
  const newer = session.has("power");
  const shape = `${newer}:${state ? `${state.brightness != null}:${state.actions.join(",")}:${state.scheduled ? 1 : 0}` : ""}`;
  const [calmShape, isSudden] = useCalm(shape);
  const calm = useRef({ shape: calmShape, newer, state, guard: false, ownSchedule: false, at: performance.now() });
  if (calmShape === shape) {
    calm.current.newer = newer;
    calm.current.state = state;
  }
  if (calm.current.shape !== calmShape) {
    const onlyScheduled = calm.current.shape.replace(/:[01]$/, "") === calmShape.replace(/:[01]$/, "");
    const fastStart = calm.current.shape.endsWith(":") && performance.now() - calm.current.at < SETTLED;
    calm.current.guard = !(fastStart || (onlyScheduled && calm.current.ownSchedule));
    calm.current.ownSchedule = false;
    calm.current.shape = calmShape;
  }
  const shown = calmShape === shape ? { newer, state } : calm.current;
  const known = shown.state?.actions ?? ALWAYS;
  const actions = (Object.keys(SIGNS) as Action[]).filter((action) => known.includes(action));
  const main = actions.includes(MAIN) ? MAIN : undefined;
  const run = async (action: Action) => {
    if (delay) calm.current.ownSchedule = true;
    const request: Request = delay ? { type: "power.schedule", action, after_s: delay * 60 } : { type: "power", action };
    if (!(await act(request))) {
      calm.current.ownSchedule = false;
      return;
    }
    if (!shown.newer) say((text) => text.powerActions[action]);
    if (delay) setDelay(0);
  };
  return (
    <div class="list-page power" onClickCapture={(event) => event.detail > 0 && calm.current.guard && isSudden() && event.stopPropagation()}>
      {shown.newer && (
        <div class="group">
          {shown.state?.scheduled && <Scheduled {...shown.state.scheduled} />}
          {shown.state?.brightness != null && (
            <div class="row">
              <span aria-hidden="true">{text.brightness}</span>
              <Slider
                label={text.brightness}
                value={shown.state.brightness}
                min={0.01}
                spoken={percent(shown.state.brightness)}
                onSlide={(level) => set({ type: "brightness.set", level }, "power_state", "power")}
              />
            </div>
          )}
          <div class="row">
            <span aria-hidden="true">{text.when}</span>
            <Pick
              label={text.when}
              value={String(delay)}
              options={MINUTES.map((minutes) => ({
                value: String(minutes),
                label: minutes ? text.inTime(span(minutes * 60)) : text.now,
              }))}
              onChange={(minutes) => setDelay(Number(minutes))}
            />
          </div>
        </div>
      )}
      {main && (
        <Sure
          class="power-main"
          icon={SIGNS[main]}
          label={text.powerActions[main]}
          ask={text.powerSure[main]}
          onSure={() => void run(main)}
        />
      )}
      <div class="power-list tiles">
        {actions
          .filter((action) => action !== main)
          .map((action) => (
            <Sure
              key={action}
              class={action === "power_off" ? "control power-row harm" : "control power-row"}
              icon={SIGNS[action]}
              label={text.powerActions[action]}
              ask={text.powerSure[action]}
              onSure={() => void run(action)}
            />
          ))}
      </div>
    </div>
  );
}

/** Counts down between reports, which come only when the plan changes. */
function Scheduled({ action, in_s: seconds }: { action: Action; in_s: number }) {
  const text = useText();
  const [, tick] = useReducer((count: number) => count + 1, 0);
  useEffect(() => {
    const timer = setInterval(() => tick(null), 5_000);
    return () => clearInterval(timer);
  }, []);
  const since = (performance.now() - (feed.get("power")?.at ?? performance.now())) / 1000;
  return (
    <div class="row scheduled">
      <span>
        {text.powerActions[action]} {text.inTime(span(seconds - since))}
      </span>
      <button type="button" class="button" onClick={() => void act({ type: "power.cancel" })}>
        {text.cancel}
      </button>
    </div>
  );
}
