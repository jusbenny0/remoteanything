import type { Player, Request } from "../protocol/messages.ts";
import { feed, useTopic } from "../state/feed.ts";
import { computer } from "../state/link.ts";
import { sayWhy } from "../state/notice.ts";
import { useValue, Value } from "../state/value.ts";

/** The player that was chosen by hand, as long as it is there. */
const chosen = new Value<string | null>(null);

export const choosePlayer = (id: string): void => chosen.set(id);

/** What is playing; without that, what was paused. */
export function pick(players: Player[], wanted: string | null): Player | null {
  return (
    players.find((player) => player.id === wanted) ??
    players.find((player) => player.status === "playing") ??
    players.find((player) => player.status === "paused") ??
    players[0] ??
    null
  );
}

/** `prefix` narrows it to one application, for remotes that belong to one. */
export function usePlayer(prefix = ""): { player: Player | null; players: Player[] } | null {
  const all = useTopic("players");
  const wanted = useValue(chosen);
  if (!all) return null;
  const players = all.filter((player) => player.id.startsWith(prefix));
  return { player: pick(players, wanted), players };
}

/** Milliseconds into the song, counted on since the computer last told. */
export function positionOf(player: Player): number {
  const { position_ms: position, length_ms: length } = player;
  const known = feed.get("players");
  const since = player.status === "playing" && known ? performance.now() - known.at : 0;
  return Math.min((position ?? 0) + since, length ?? Infinity);
}

export function ask(request: Request): Promise<void> {
  return computer()?.do(request).catch(sayWhy) ?? Promise.resolve();
}

/** Changes a player and shows it before the computer confirms. */
export function update(player: Player, changes: Partial<Player>): void {
  const known = feed.get("players");
  if (!known) return;
  const now = { ...player, position_ms: positionOf(player), ...changes };
  feed.expect("players", known.value.map((other) => (other.id === player.id ? now : other)));
}

export function clock(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  const parts = [Math.floor(seconds / 60) % 60, seconds % 60];
  const hours = Math.floor(seconds / 3600);
  if (hours) parts.unshift(hours);
  return parts.map((part, i) => (i ? String(part).padStart(2, "0") : part)).join(":");
}
