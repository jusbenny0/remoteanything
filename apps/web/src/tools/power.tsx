import { useEffect, useReducer, useState } from "preact/hooks";
import type { Request } from "../protocol/messages.ts";
import { feed, useTopic } from "../state/feed.ts";
import { computer, session } from "../state/link.ts";
import { say } from "../state/notice.ts";
import { useText } from "../state/text.ts";
import { Slider } from "../ui/slider.tsx";
import { Sure } from "../ui/sure.tsx";
import { act } from "./answer.ts";
import { percent, span } from "./units.ts";

type Action = Extract<Request, { type: "power" }>["action"];

/** In the order in which they are used, the ones that end work last. */
const ORDER: Action[] = ["lock", "screen_off", "suspend", "hibernate", "log_out", "reboot", "power_off"];
/** What an agent without the newer requests can do. */
const ALWAYS: Action[] = ["lock", "suspend", "reboot", "power_off"];
/** These lose what is not saved. */
const HARSH = new Set<Action>(["log_out", "reboot", "power_off"]);
const DELAYS = [0, 15, 30, 60, 90, 120];

export function Power() {
  const text = useText();
  const state = useTopic("power");
  const [delay, setDelay] = useState(0);
  const newer = session.has("power");
  if (newer && !state) return null;
  const actions = ORDER.filter((action) => (state?.actions ?? ALWAYS).includes(action));
  const run = async (action: Action) => {
    const request: Request = delay ? { type: "power.schedule", action, after_s: delay * 60 } : { type: "power", action };
    if (!(await act(request))) return;
    if (!newer) say((text) => text.powerActions[action]);
    if (delay) setDelay(0);
  };
  return (
    <div class="tool">
      <div class="tool-room" />
      <div class="tool-foot">
        {state?.scheduled && <Scheduled {...state.scheduled} />}
        {state?.brightness != null && (
          <div class="control-labelled">
            <span>{text.brightness}</span>
            <Slider
              label={text.brightness}
              value={state.brightness}
              min={0.01}
              spoken={percent(state.brightness)}
              onSlide={(level) => computer()?.do({ type: "brightness.set", level }).catch(() => {})}
              onChoose={(brightness) => feed.expect("power", { ...state, brightness })}
            />
          </div>
        )}
        {newer && (
          <label class="row">
            <span>{text.when}</span>
            <select value={delay} onChange={(event) => setDelay(Number(event.currentTarget.value))}>
              {DELAYS.map((minutes) => (
                <option key={minutes} value={minutes}>
                  {minutes ? text.inTime(span(minutes * 60)) : text.now}
                </option>
              ))}
            </select>
          </label>
        )}
        <div class="power-keys">
          {actions.map((action) => (
            <Sure
              key={action}
              class={HARSH.has(action) ? "control danger" : "control"}
              label={text.powerActions[action]}
              // A plan can still be cancelled.
              ask={HARSH.has(action) && !delay ? text.powerSure[action] : undefined}
              onSure={() => void run(action)}
            />
          ))}
        </div>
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
