import type { IconName } from "./icon.tsx";
import { Icon } from "./icon.tsx";

/** A number stays with its unit. */
const kept = (label: string) => label.replace(/(\d) (?=\p{L}{1,3}\b)/gu, "$1\u00a0");

/** What stands on a button of a grid: a sign, and below it what it does. */
export function Sign({ icon, label }: { icon?: IconName | null | undefined; label: string }) {
  return (
    <>
      {icon && <Icon name={icon} />}
      {/* A digit or F5 is a sign itself. */}
      <span class={!icon && (label.length === 1 || (label.length <= 3 && /\d/.test(label))) ? "short" : undefined}>{kept(label)}</span>
    </>
  );
}
