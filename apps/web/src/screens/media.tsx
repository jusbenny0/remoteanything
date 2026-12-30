import type { Player, Repeat } from "../protocol/messages.ts";
import { NowPlaying } from "../media/now-playing.tsx";
import { ask, choosePlayer, update, usePlayer } from "../media/players.ts";
import { Volume } from "../media/volume.tsx";
import { session } from "../state/link.ts";
import { visit } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { tick } from "../ui/feel.ts";
import type { IconName } from "../ui/icon.tsx";
import { Icon } from "../ui/icon.tsx";

export function Media() {
  const text = useText();
  const known = usePlayer();
  const player = known?.player;
  return (
    <div class="media">
      {player ? (
        <>
          {known.players.length > 1 && (
            <select
              class="media-player"
              aria-label={text.player}
              value={player.id}
              onChange={(event) => choosePlayer(event.currentTarget.value)}
            >
              {known.players.map(({ id, name }) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
          )}
          <NowPlaying player={player} />
          <Transport player={player} />
        </>
      ) : (
        known && <p class="nothing">{text.nothingPlays}</p>
      )}
      <div class="media-volume">
        <Volume />
        {session.has("audio") && session.allows("audio") && (
          <button type="button" class="round" aria-label={text.tools.sound} onClick={() => visit("own/sound")}>
            <Icon name="speaker" />
          </button>
        )}
      </div>
    </div>
  );
}

const NEXT_REPEAT: Record<Repeat, Repeat> = { off: "all", all: "track", track: "off" };

function Transport({ player }: { player: Player }) {
  const text = useText();
  const { shuffle, repeat } = player;
  const plays = player.status === "playing";
  const control = (command: "previous" | "play_pause" | "next") =>
    void ask({ type: "media.control", player: player.id, command });
  return (
    <div class="transport">
      {shuffle != null && (
        <Small
          icon="shuffle"
          label={text.shuffle}
          on={shuffle}
          press={() => {
            update(player, { shuffle: !shuffle });
            void ask({ type: "media.set", player: player.id, shuffle: !shuffle });
          }}
        />
      )}
      <button type="button" class="transport-step" aria-label={text.previous} onClick={() => control("previous")}>
        <Icon name="previous" />
      </button>
      <button
        type="button"
        class="transport-play"
        aria-label={plays ? text.pause : text.play}
        onPointerDown={() => tick()}
        onClick={() => {
          update(player, { status: plays ? "paused" : "playing" });
          control("play_pause");
        }}
      >
        <Icon name={plays ? "pause" : "play"} />
      </button>
      <button type="button" class="transport-step" aria-label={text.next} onClick={() => control("next")}>
        <Icon name="next" />
      </button>
      {repeat != null && (
        <Small
          icon={repeat === "track" ? "repeatOne" : "repeat"}
          label={text.repeat[repeat]}
          on={repeat !== "off"}
          press={() => {
            update(player, { repeat: NEXT_REPEAT[repeat] });
            void ask({ type: "media.set", player: player.id, repeat: NEXT_REPEAT[repeat] });
          }}
        />
      )}
    </div>
  );
}

function Small({ icon, label, on, press }: { icon: IconName; label: string; on: boolean; press(): void }) {
  return (
    <button type="button" class="round" aria-label={label} aria-pressed={on} onClick={press}>
      <Icon name={icon} />
    </button>
  );
}
