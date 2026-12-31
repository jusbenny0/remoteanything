import { useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Player, Repeat } from "../protocol/messages.ts";
import { ticket } from "../link/ticket.ts";
import { type Colours, NowPlaying } from "../media/now-playing.tsx";
import { canSet, change, choosePlayer, namesOf, usePlayer } from "../media/players.ts";
import { highlight, paint } from "../media/tint.ts";
import { Volume } from "../media/volume.tsx";
import { act } from "../state/act.ts";
import { useTopic } from "../state/feed.ts";
import { session } from "../state/link.ts";
import { visit } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { tick } from "../ui/feel.ts";
import { Icon } from "../ui/icon.tsx";
import { Pick } from "../ui/pick.tsx";
import { Sign } from "../ui/sign.tsx";

export function Media() {
  const text = useText();
  const known = usePlayer();
  const player = known?.player;
  const names = namesOf(known?.players ?? []);
  // The colours of the picture of what plays: one lies behind the whole screen, one marks what can be touched.
  const [art, setArt] = useState<{ url: string; colours: Colours | null } | null>(null);
  const url = player ? ticket(player.art_url) : null;
  const colours = url && art?.url === url ? art.colours : null;
  const day = paint(colours?.ground ?? null, false);
  const night = paint(colours?.ground ?? null, true);
  const dayMark = highlight(colours?.accent ?? null, colours?.ground ?? null, false);
  const nightMark = highlight(colours?.accent ?? null, colours?.ground ?? null, true);
  const screen = useRef<HTMLDivElement>(null);
  // The bar of the page takes the same ground and ink, so that bar and screen are one surface.
  useLayoutEffect(() => {
    const stage = screen.current?.closest<HTMLElement>(".stage");
    if (!stage) return;
    const values: Record<string, string> = {
      "--head-day": day.tint,
      "--head-day-ink": day.ink,
      "--head-night": night.tint,
      "--head-night-ink": night.ink,
    };
    for (const [name, value] of Object.entries(values)) stage.style.setProperty(name, value);
    return () => {
      for (const name of Object.keys(values)) stage.style.removeProperty(name);
    };
  }, [day.tint, day.ink, night.tint, night.ink]);
  return (
    <div
      ref={screen}
      class="media"
      style={{
        "--art-day": day.tint,
        "--art-day-ink": day.ink,
        "--art-day-soft": day.soft,
        "--art-day-accent": dayMark.fill,
        "--art-day-on": dayMark.on,
        "--art-day-well": dayMark.well,
        "--art-night": night.tint,
        "--art-night-ink": night.ink,
        "--art-night-soft": night.soft,
        "--art-night-accent": nightMark.fill,
        "--art-night-on": nightMark.on,
        "--art-night-well": nightMark.well,
      }}
    >
      {player ? (
        <>
          {known.players.length > 1 && (
            <div class="media-player">
              <Pick
                label={text.player}
                value={player.id}
                options={known.players.map(({ id }, i) => ({ value: id, label: names[i]! }))}
                onChange={choosePlayer}
              />
            </div>
          )}
          <NowPlaying player={player} wide onColour={(url, colours) => setArt({ url, colours })} />
          <Transport player={player} />
        </>
      ) : (
        known && <p class="nothing">{text.nothingPlays}</p>
      )}
      <div class="tool-keys joined">
        {player && <Order player={player} />}
        {session.has("audio") && session.allows("audio") && <Output />}
      </div>
      <Volume wide />
    </div>
  );
}

/** Where the sound goes, and the way to change that. */
function Output() {
  const text = useText();
  const output = useTopic("audio")?.outputs.find(({ active }) => active)?.name;
  return (
    <button
      type="button"
      class="control media-output"
      aria-label={output ? `${text.tools.sound}: ${output}` : undefined}
      onClick={() => visit("own/sound")}
    >
      <Sign icon="speaker" label={output ?? text.tools.sound} />
    </button>
  );
}

const NEXT_REPEAT: Record<Repeat, Repeat> = { off: "all", all: "track", track: "off" };

function Transport({ player }: { player: Player }) {
  const text = useText();
  const plays = player.status === "playing";
  const control = (command: "previous" | "play_pause" | "next") =>
    ({ type: "media.control", player: player.id, command }) as const;
  return (
    <div class="tool-keys transport">
      <button type="button" class="control" aria-label={text.previous} onClick={() => void act(control("previous"))}>
        <Icon name="previous" />
      </button>
      <button
        type="button"
        class="control main"
        aria-label={plays ? text.pause : text.play}
        onPointerDown={() => tick()}
        onClick={() => change(player, { status: plays ? "paused" : "playing" }, control("play_pause"))}
      >
        <Icon name={plays ? "pause" : "play"} />
      </button>
      <button type="button" class="control" aria-label={text.next} onClick={() => void act(control("next"))}>
        <Icon name="next" />
      </button>
    </div>
  );
}

/** In which order it plays, where the computer can change that. */
function Order({ player }: { player: Player }) {
  const text = useText();
  const { shuffle, repeat } = player;
  if (!canSet()) return null;
  return (
    <>
      {shuffle != null && (
        <button
          type="button"
          class="control"
          aria-label={text.shuffle}
          aria-pressed={shuffle}
          onClick={() => change(player, { shuffle: !shuffle }, { type: "media.set", player: player.id, shuffle: !shuffle })}
        >
          <Icon name="shuffle" />
        </button>
      )}
      {repeat != null && (
        <button
          type="button"
          class="control"
          aria-label={text.repeat[repeat]}
          aria-pressed={repeat !== "off"}
          onClick={() => {
            const next = NEXT_REPEAT[repeat];
            change(player, { repeat: next }, { type: "media.set", player: player.id, repeat: next });
          }}
        >
          <Icon name={repeat === "track" ? "repeatOne" : "repeat"} />
        </button>
      )}
    </>
  );
}
