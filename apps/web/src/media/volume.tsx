import { feed, useTopic } from "../state/feed.ts";
import { computer } from "../state/link.ts";
import { useText } from "../state/text.ts";
import { percent } from "../tools/units.ts";
import { tick } from "../ui/feel.ts";
import { Icon } from "../ui/icon.tsx";
import { Slider } from "../ui/slider.tsx";
import { ask } from "./players.ts";

export function Volume() {
  const text = useText();
  const volume = useTopic("volume");
  if (!volume) return null;
  return (
    <Level
      name={text.volume}
      {...volume}
      mute={(muted) => {
        feed.expect("volume", { ...volume, muted });
        void ask({ type: "volume.set", mute: muted ? "on" : "off" });
      }}
      slide={(level) => computer()?.do({ type: "volume.set", level, mute: "off" }).catch(() => {})}
      choose={(level) => feed.expect("volume", { level, muted: false })}
    />
  );
}

interface LevelProps {
  name: string;
  level: number;
  muted: boolean;
  mute(muted: boolean): void;
  slide(level: number): Promise<unknown> | void;
  choose(level: number): void;
}

/** How loud something is, and a button that silences it. */
export function Level({ name, level, muted, mute, slide, choose }: LevelProps) {
  const text = useText();
  return (
    <div class="volume">
      <button
        type="button"
        class="round"
        aria-label={`${text.mute}, ${name}`}
        aria-pressed={muted}
        onPointerDown={() => tick()}
        onClick={() => mute(!muted)}
      >
        <Icon name={muted ? "muted" : level < 0.5 ? "volumeLow" : "volumeHigh"} />
      </button>
      <Slider
        label={name}
        spoken={percent(level)}
        value={muted ? 0 : level}
        onSlide={slide}
        onChoose={choose}
      />
    </div>
  );
}
