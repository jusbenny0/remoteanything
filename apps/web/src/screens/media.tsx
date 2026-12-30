import type { Player, Repeat } from "../protocol/messages.ts";
import { NowPlaying } from "../media/now-playing.tsx";
import { canSet, change, choosePlayer, usePlayer } from "../media/players.ts";
import { Volume } from "../media/volume.tsx";
import { act } from "../state/act.ts";
import { session } from "../state/link.ts";
import { visit } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { tick } from "../ui/feel.ts";
import { Icon } from "../ui/icon.tsx";
import { Pick } from "../ui/pick.tsx";

export function Media() {
  const text = useText();
  const known = usePlayer();
  const player = known?.player;
  return (
    <div class="media">
      {player ? (
        <>
          {known.players.length > 1 && (
            <div class="media-player">
              <Pick
                label={text.player}
                value={player.id}
                options={known.players.map(({ id, name }) => ({ value: id, label: name }))}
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
      <div class="tool-keys">
        {player && <Order player={player} />}
        {session.has("audio") && session.allows("audio") && (
          <button type="button" class="control" aria-label={text.tools.sound} onClick={() => visit("own/sound")}>
            <Icon name="speaker" />
          </button>
        )}
      </div>
      <Volume />
    </div>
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
