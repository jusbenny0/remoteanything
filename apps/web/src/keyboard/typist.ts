/** What has to happen on the computer after the text in the field changed. */
export type Step = { type: string } | { key: "backspace" | "enter"; times: number };

/**
 * Stands before the text in the field. Without it the keyboard of a phone would
 * have nothing to delete in an empty field and would not report Backspace.
 */
export const GUARD = "\u200b";

/**
 * Follows a text field that a phone types into. Phones do not report keys: they
 * replace whole words when they correct, dictate or complete. So this compares
 * the text with what the computer already has and says how to get there.
 */
export class Typist {
  /** The text of the current line as the computer has it. */
  #sent = "";
  #guarded = true;

  constructor(line = "") {
    this.#sent = line;
  }

  /**
   * `replace` is the new content of the field, `null` to leave it as it is.
   * While a word is being composed the field must not change, so the guard has
   * to wait: call this again when the word is finished.
   */
  follow(value: string, composing = false): { steps: Step[]; replace: string | null } {
    const steps: Step[] = [];
    const guarded = value.startsWith(GUARD);
    const text = value.replaceAll(GUARD, "").replaceAll("\r", "");
    if (!composing && this.#guarded && !guarded && text === this.#sent) {
      // Only the guard is gone: Backspace at the beginning of the line.
      steps.push({ key: "backspace", times: 1 });
      return { steps, replace: GUARD + text };
    }
    this.#guarded = guarded || !composing;

    const lines = text.split("\n");
    lines.forEach((line, index) => {
      steps.push(...difference(this.#sent, line));
      this.#sent = line;
      if (index === lines.length - 1) return;
      steps.push({ key: "enter", times: 1 });
      this.#sent = "";
    });
    if (lines.length === 1) return { steps, replace: guarded || composing ? null : GUARD + text };
    this.#guarded = true;
    return { steps, replace: GUARD + this.#sent };
  }

  get line(): string {
    return this.#sent;
  }

  /** Begins again, with this much of the line on the computer. */
  reset(line = ""): void {
    this.#sent = line;
    this.#guarded = true;
  }
}

function difference(before: string, after: string): Step[] {
  const old = [...before];
  const fresh = [...after];
  let same = 0;
  while (same < old.length && old[same] === fresh[same]) same++;
  const steps: Step[] = [];
  if (old.length > same) steps.push({ key: "backspace", times: old.length - same });
  if (fresh.length > same) steps.push({ type: fresh.slice(same).join("") });
  return steps;
}
