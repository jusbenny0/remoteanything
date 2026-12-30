import type { Colour } from "../state/colours.ts";
import type { IconName } from "../ui/icon.tsx";
import { iconFor } from "./icons.ts";
import { colourFor, known } from "./paint.ts";

/** The sign of a remote and what is behind it. */
export const lookOf = (id: string, icon?: string | null): { icon: IconName; colour: Colour } => ({
  icon: iconFor(icon) ?? known.get(id)?.icon ?? "remotes",
  colour: colourFor(id),
});
