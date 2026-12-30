import { feed, useTopic } from "../state/feed.ts";
import { computer } from "../state/link.ts";
import { useText } from "../state/text.ts";
import { tick } from "../ui/feel.ts";
import { Icon } from "../ui/icon.tsx";
import { Slider } from "../ui/slider.tsx";
import { ask } from "./players.ts";

export function Volume() {
  const text = useText();
  const volume = useTopic("volume");
  if (!volume) return null;
  const { level, muted } = volume;
  return (
    <div class="volume">
      <button
        type="button"
        class="round"
        aria-label={text.mute}
        aria-pressed={muted}
        onPointerDown={() => tick()}
        onClick={() => {
          feed.expect("volume", { level, muted: !muted });
          void ask({ type: "volume.set", mute: muted ? "off" : "on" });
        }}
      >
        <Icon name={muted ? "muted" : level < 0.5 ? "volumeLow" : "volumeHigh"} />
      </button>
      <Slider
        label={text.volume}
        spoken={`${Math.round(level * 100)} %`}
        value={muted ? 0 : level}
        onSlide={(to) => computer()?.do({ type: "volume.set", level: to, mute: "off" }).catch(() => {})}
        onChoose={(to) => feed.expect("volume", { level: to, muted: false })}
      />
    </div>
  );
}
