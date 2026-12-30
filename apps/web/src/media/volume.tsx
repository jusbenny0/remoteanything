import { feed, useTopic } from "../state/feed.ts";
import { act, set } from "../state/act.ts";
import { useText } from "../state/text.ts";
import { percent } from "../tools/units.ts";
import { tick } from "../ui/feel.ts";
import { Icon } from "../ui/icon.tsx";
import { Slider } from "../ui/slider.tsx";

export function Volume({ wide = false }: { wide?: boolean }) {
  const text = useText();
  const volume = useTopic("volume");
  if (!volume) return null;
  return (
    <Level
      wide={wide}
      name={text.volume}
      {...volume}
      mute={(muted) => {
        const undo = feed.expect("volume", { ...volume, muted });
        void act({ type: "volume.set", mute: muted ? "on" : "off" }).then((done) => done || undo());
      }}
      slide={(level) => set({ type: "volume.set", level, mute: "off" }, "volume", "volume")}
    />
  );
}

interface LevelProps {
  name: string;
  level: number;
  muted: boolean;
  mute(muted: boolean): void;
  slide(level: number): Promise<unknown>;
  wide?: boolean;
}

/** How loud something is, and a button that silences it. */
export function Level({ name, level, muted, mute, slide, wide = false }: LevelProps) {
  const text = useText();
  return (
    <div class="volume">
      <button
        type="button"
        class="mute"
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
        wide={wide}
      />
    </div>
  );
}
