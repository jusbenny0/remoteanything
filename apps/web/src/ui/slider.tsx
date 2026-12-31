import { useEffect, useRef, useState } from "preact/hooks";

interface Props {
  label: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  /** What a screen reader says instead of the number. */
  spoken?: string;
  /** While the finger moves; the next one waits until this one is done. */
  onSlide?(value: number): Promise<unknown> | void;
  /** When the finger leaves. */
  onChoose?(value: number): void;
  /** A broad bar that fills the row; only where a screen asks for it. */
  wide?: boolean;
}

/** After letting go, the computer needs a moment to report the new value. */
const SETTLES = 600;

/** A slider that belongs to the finger while it is touched, else to the computer. */
export function Slider({ label, value, min = 0, max = 1, step = 0.01, spoken, onSlide, onChoose, wide = false }: Props) {
  const [own, setOwn] = useState<number | null>(null);
  const settling = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const waiting = useRef<number | null>(null);
  const busy = useRef(false);
  useEffect(() => () => clearTimeout(settling.current), []);

  /** Back to the computer once it had time to tell the new value. */
  const settle = () => {
    clearTimeout(settling.current);
    settling.current = setTimeout(() => (busy.current ? settle() : setOwn(null)), SETTLES);
  };

  const send = async (next: number) => {
    waiting.current = next;
    if (busy.current) return;
    busy.current = true;
    try {
      while (waiting.current !== null) {
        const latest: number = waiting.current;
        waiting.current = null;
        await onSlide?.(latest);
      }
    } finally {
      busy.current = false;
    }
  };
  const shown = own ?? value;
  const share = max > min ? Math.min(1, Math.max(0, (shown - min) / (max - min))) : 0;
  return (
    <input
      type="range"
      class={wide ? "slider wide" : "slider"}
      aria-label={label}
      aria-valuetext={spoken}
      min={min}
      max={max}
      step={step}
      value={shown}
      style={{ "--share": `${share * 100}%` }}
      onInput={(event) => {
        const next = Number(event.currentTarget.value);
        clearTimeout(settling.current);
        setOwn(next);
        if (onSlide) void send(next);
      }}
      onChange={(event) => {
        onChoose?.(Number(event.currentTarget.value));
        settle();
      }}
    />
  );
}
