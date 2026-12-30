import type { ReplyOf } from "../protocol/messages.ts";
import { feed } from "../state/feed.ts";
import { computer, session } from "../state/link.ts";
import { sayWhy } from "../state/notice.ts";
import { settings } from "../state/settings.ts";
import { useText } from "../state/text.ts";
import { useValue, Value } from "../state/value.ts";
import { percent } from "../tools/units.ts";
import { Icon } from "../ui/icon.tsx";
import { Presses } from "./presses.ts";

/** What the Android app puts into the page, see docs/WEB.md. */
interface App {
  postMessage(message: string): void;
  onmessage: ((event: { data: string }) => void) | null;
}
const { remoteAnythingApp: app, remoteAnythingAppHas: has } = globalThis as {
  remoteAnythingApp?: App;
  remoteAnythingAppHas?: readonly string[];
};

/** Only the app gives away the buttons on the side of the phone. */
export const hasVolumeKeys = app !== undefined && has?.includes("volume-keys") === true;

const loudness = new Value<ReplyOf<"volume"> | null>(null);
const STAYS = 1_500;
let timer: ReturnType<typeof setTimeout> | undefined;

async function change(delta: number): Promise<void> {
  try {
    // Louder is meant to be heard.
    const volume = await computer()?.ask({ type: "volume.set", delta, ...(delta > 0 && { mute: "off" }) }, "volume");
    if (!volume) return;
    feed.expect("volume", volume);
    loudness.set(volume);
    clearTimeout(timer);
    timer = setTimeout(() => loudness.set(null), STAYS);
  } catch (error) {
    sayWhy(error);
  }
}

/** Asks for the buttons only while they can do something. Otherwise they belong to the phone. */
export function startVolumeKeys(): void {
  if (!app || !hasVolumeKeys) return;
  const presses = new Presses(change);
  app.onmessage = ({ data }) => {
    const message = JSON.parse(data) as { type: string; way: 1 | -1; held: boolean };
    if (message.type === "volume-key") presses.press(message.way, message.held);
  };
  let told: boolean | undefined;
  const tell = () => {
    const wanted = settings.get().volumeKeys && session.state.is === "ready" && session.allows("audio");
    if (wanted === told) return;
    told = wanted;
    app.postMessage(JSON.stringify({ type: "volume-keys", wanted }));
  };
  settings.subscribe(tell);
  session.subscribe(tell);
  tell();
}

/** How loud the computer is now, for a moment after a button was pressed. */
export function Loudness() {
  const text = useText();
  const volume = useValue(loudness);
  if (!volume) return null;
  const level = volume.muted ? 0 : volume.level;
  return (
    <div class="loudness" role="status" aria-label={`${text.volume}: ${percent(level)}`}>
      <Icon name={volume.muted ? "muted" : level < 0.5 ? "volumeLow" : "volumeHigh"} />
      <progress max={1} value={level} />
    </div>
  );
}
