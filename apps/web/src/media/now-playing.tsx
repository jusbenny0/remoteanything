import { useEffect, useReducer, useState } from "preact/hooks";
import type { Player } from "../protocol/messages.ts";
import { useText } from "../state/text.ts";
import { Slider } from "../ui/slider.tsx";
import { ticket } from "../link/ticket.ts";
import { canSet, change, clock, positionOf } from "./players.ts";

/** Title and position, with the picture where there is room for it. */
export function NowPlaying({ player, plain = false }: { player: Player; plain?: boolean }) {
  return (
    <section class="now">
      {!plain && <Picture url={ticket(player.art_url)} />}
      <div class="now-title">
        <h2>{player.title || player.name}</h2>
        {player.artists && player.artists.length > 0 && <p>{player.artists.join(", ")}</p>}
      </div>
      {player.position_ms != null && player.length_ms ? <Position player={player} length={player.length_ms} /> : null}
    </section>
  );
}

function Picture({ url }: { url?: string | null | undefined }) {
  const [broken, setBroken] = useState<string | null>(null);
  if (!url || broken === url) return null;
  return (
    <div class="now-picture">
      <img src={url} alt="" onError={() => setBroken(url)} />
    </div>
  );
}

function Position({ player, length }: { player: Player; length: number }) {
  const text = useText();
  const [, tick] = useReducer((count: number) => count + 1, 0);
  const runs = player.status === "playing";
  useEffect(() => {
    if (!runs) return;
    const timer = setInterval(() => tick(null), 500);
    return () => clearInterval(timer);
  }, [runs]);
  const position = positionOf(player);
  const spoken = `${clock(position)} / ${clock(length)}`;
  return (
    <div class="now-position">
      {player.can_seek && canSet() ? (
        <Slider
          label={text.position}
          spoken={spoken}
          value={position}
          max={length}
          step={1000}
          onChoose={(to) => {
            const position_ms = Math.round(to);
            change(player, { position_ms }, { type: "media.set", player: player.id, position_ms });
          }}
        />
      ) : (
        <progress aria-label={text.position} max={length} value={position} />
      )}
      <div class="now-times" aria-hidden="true">
        <span>{clock(position)}</span>
        <span>{clock(length)}</span>
      </div>
    </div>
  );
}
