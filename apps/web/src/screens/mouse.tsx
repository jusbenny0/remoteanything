import type { ComponentChildren } from "preact";
import { useState } from "preact/hooks";
import { canPoint, follow } from "../pointer/air.ts";
import { hand } from "../pointer/hand.ts";
import { Touchpad } from "../pointer/touchpad.tsx";
import type { Button, Request } from "../protocol/messages.ts";
import { act } from "../state/act.ts";
import { useHold } from "../state/letgo.ts";
import { link, session } from "../state/link.ts";
import { visit } from "../state/route.ts";
import { change, settings } from "../state/settings.ts";
import { read, write } from "../state/storage.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { useTopic } from "../state/feed.ts";
import { tick } from "../ui/feel.ts";
import type { IconName } from "../ui/icon.tsx";
import { Icon } from "../ui/icon.tsx";

export function Mouse() {
  const text = useText();
  const { clickButtons, airMouse, mediaRow } = useValue(settings);
  return (
    <div class="mouse">
      {mediaRow && <MediaRow />}
      <Hinted>
        <Touchpad />
      </Hinted>
      {airMouse && canPoint && <Air />}
      {clickButtons && (
        <div class="mouse-buttons">
          <MouseButton button="left" label={text.leftButton} />
          <MouseButton button="right" label={text.rightButton} />
        </div>
      )}
      <div class="mouse-foot">
        <button type="button" class="mouse-way" aria-label={text.keyboard} onClick={() => visit("keyboard")}>
          <Icon name="keyboard" />
        </button>
        <button
          type="button"
          class="mouse-way"
          aria-label={text.media}
          aria-pressed={mediaRow}
          onClick={() => change({ mediaRow: !mediaRow })}
        >
          <Icon name="media" />
        </button>
      </div>
    </div>
  );
}

/** What the fingers can do, until they have done something for the first time. */
function Hinted({ children }: { children: ComponentChildren }) {
  const text = useText();
  const [knows, setKnows] = useState(() => read<boolean>("knowsMouse") ?? false);
  return (
    <div
      class="mouse-surface"
      onPointerDown={() => {
        if (knows) return;
        setKnows(true);
        write("knowsMouse", true);
      }}
    >
      {children}
      {!knows && (
        <p class="mouse-hint">
          {text.gestures.map((line) => (
            <span key={line}>{line}</span>
          ))}
        </p>
      )}
    </div>
  );
}

function MediaRow() {
  const text = useText();
  const volume = useTopic("volume");
  useValue(link);
  const control = (command: "previous" | "play_pause" | "next"): Request => ({ type: "media.control", command });
  return (
    <div class="mouse-media">
      {session.allows("media") && (
        <>
          <Small icon="previous" label={text.previous} request={control("previous")} />
          <Small icon="playPause" label={text.play} request={control("play_pause")} />
          <Small icon="next" label={text.next} request={control("next")} />
        </>
      )}
      {session.allows("audio") && (
        <>
          <Small icon="muted" label={text.mute} on={!!volume?.muted} request={{ type: "volume.set", mute: "toggle" }} />
          <Small icon="volumeLow" label={text.quieter} request={{ type: "volume.set", delta: -0.05 }} />
          <Small icon="volumeHigh" label={text.louder} request={{ type: "volume.set", delta: 0.05 }} />
        </>
      )}
    </div>
  );
}

function Small({ icon, label, on, request }: { icon: IconName; label: string; on?: boolean; request: Request }) {
  return (
    <button type="button" aria-label={label} aria-pressed={on} onPointerDown={() => tick()} onClick={() => void act(request)}>
      <Icon name={icon} />
    </button>
  );
}

/** Way of the pointer for one degree, before the speed that the person chose. */
const DEGREE = 16;

/** While it is held, the pointer goes where the phone points. */
function Air() {
  const text = useText();
  const hold = useHold(() => {
    tick();
    return { end: follow((right, down) => hand.move(right * DEGREE, down * DEGREE)) };
  });
  return (
    <div class="mouse-buttons air">
      <button type="button" class="mouse-button" {...hold}>
        {text.airHold}
      </button>
    </div>
  );
}

/** Down with the finger and up with it, so that a second finger can drag. */
function MouseButton({ button, label }: { button: Button; label: string }) {
  const hold = useHold(() => {
    hand.press(button);
    return { end: () => hand.release(button) };
  });
  return (
    <button
      type="button"
      class="mouse-button"
      {...hold}
      // Without a finger: a keyboard or a screen reader.
      onClick={(event) => event.detail === 0 && hand.click(button)}
    >
      {label}
    </button>
  );
}
