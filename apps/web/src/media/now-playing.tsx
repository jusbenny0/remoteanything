import { useEffect, useReducer, useState } from "preact/hooks";
import type { Player } from "../protocol/messages.ts";
import { useText } from "../state/text.ts";
import { Slider } from "../ui/slider.tsx";
import { ticket } from "../link/ticket.ts";
import { canSet, change, clock, positionOf } from "./players.ts";
import { counterpoint, dominant, type RGB } from "./tint.ts";

/** What the screen takes from a picture: the ground, and what stands on it. */
export interface Colours {
  ground: RGB;
  accent: RGB | null;
}

/** Title and position, with the picture where there is room for it. */
export function NowPlaying({
  player,
  plain = false,
  wide = false,
  onColour,
}: {
  player: Player;
  plain?: boolean;
  /** The playback bar is a broad one that fills the row. */
  wide?: boolean;
  /** The colours the picture has, once it is loaded; null when it cannot be read. */
  onColour?: (url: string, colours: Colours | null) => void;
}) {
  return (
    <section class="now">
      {!plain && <Picture url={ticket(player.art_url)} onColour={onColour} />}
      <div class="now-title">
        <h2>{player.title || player.name}</h2>
        {player.artists && player.artists.length > 0 && <p>{player.artists.join(", ")}</p>}
      </div>
      {player.position_ms != null && player.length_ms ? <Position player={player} length={player.length_ms} wide={wide} /> : null}
    </section>
  );
}

function Picture({ url, onColour }: { url?: string | null | undefined; onColour?: (url: string, colours: Colours | null) => void }) {
  const [broken, setBroken] = useState<string | null>(null);
  if (!url || broken === url) return null;
  return (
    <div class="now-picture">
      <img
        src={url}
        alt=""
        onLoad={(event) => onColour?.(url, coloursOf(event.currentTarget))}
        onError={() => {
          setBroken(url);
          onColour?.(url, null);
        }}
      />
    </div>
  );
}

/** The colours of the picture as it is drawn, from 16 by 16 points. Null when the page does not allow to read it. */
function coloursOf(image: HTMLImageElement): Colours | null {
  try {
    const canvas = document.createElement("canvas");
    canvas.width = 16;
    canvas.height = 16;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) return null;
    context.drawImage(image, 0, 0, 16, 16);
    const { data } = context.getImageData(0, 0, 16, 16);
    const ground = dominant(data);
    return ground && { ground, accent: counterpoint(data) };
  } catch {
    return null;
  }
}

function Position({ player, length, wide }: { player: Player; length: number; wide: boolean }) {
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
          wide={wide}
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
