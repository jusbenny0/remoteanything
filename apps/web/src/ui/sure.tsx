import { useEffect, useState } from "preact/hooks";
import type { IconName } from "./icon.tsx";
import { Icon } from "./icon.tsx";

interface Props {
  label: string;
  /** What it says after the first press. Without it one press is enough. */
  ask?: string | undefined;
  icon?: IconName;
  class: string;
  onSure(): void;
}

const THINKING = 5_000;

/** A button for things that cannot be taken back: the second press does it. */
export function Sure({ label, ask, icon, class: className, onSure }: Props) {
  const [asked, setAsked] = useState(false);
  useEffect(() => {
    if (!asked) return;
    const timer = setTimeout(() => setAsked(false), THINKING);
    return () => clearTimeout(timer);
  }, [asked]);
  return (
    <button
      type="button"
      class={asked ? `${className} asked` : className}
      onBlur={() => setAsked(false)}
      onClick={() => {
        if (ask && !asked) return setAsked(true);
        setAsked(false);
        onSure();
      }}
    >
      {icon && <Icon name={icon} />}
      {/* The new question is read out, though the focus stays. */}
      <span aria-live="polite">{asked ? ask : label}</span>
    </button>
  );
}
