import { lookOf } from "../remotes/look.ts";
import { COLOURS } from "../state/colours.ts";
import { Icon } from "./icon.tsx";

/** The sign of a remote, which is the same wherever it is listed. */
export function Disc({ id, icon }: { id: string; icon?: string | null | undefined }) {
  const look = lookOf(id, icon);
  return (
    <span class="disc" style={{ background: COLOURS[look.colour].deep }}>
      <Icon name={look.icon} />
    </span>
  );
}
