import { useEffect, useState } from "preact/hooks";

interface Props {
  label: string;
  /** What it says after the first press. Without it one press is enough. */
  ask?: string | undefined;
  class: string;
  onSure(): void;
}

const THINKING = 5_000;

/** A button for things that cannot be taken back: the second press does it. */
export function Sure({ label, ask, class: className, onSure }: Props) {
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
      {/* The new question is read out, though the focus stays. */}
      <span aria-live="polite">{asked ? ask : label}</span>
    </button>
  );
}
