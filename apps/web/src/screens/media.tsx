import type { Player, Repeat } from "../protocol/messages.ts";
import { NowPlaying } from "../media/now-playing.tsx";
import { canSet, change, choosePlayer, namesOf, usePlayer } from "../media/players.ts";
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
  return (
    <div class="media">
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
          <NowPlaying player={player} />
          <Transport player={player} />
        </>
      ) : (
        known && <p class="nothing">{text.nothingPlays}</p>
      )}
      <div class="tool-keys joined">
        {player && <Order player={player} />}
        {session.has("audio") && session.allows("audio") && <Output />}
      </div>
      <Volume />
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
