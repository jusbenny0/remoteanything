import type { Step } from "./typist.ts";
import { GUARD, Typist } from "./typist.ts";

/**
 * `done`: the computer confirmed it. `lost`: the connection ended before the
 * answer. `unsent`: there was no connection. `refused`: it said no to this, or to what came before it.
 */
export type Outcome = "done" | "lost" | "unsent" | "refused";

/** Characters of one step. What arrived is known up to the last of them. */
export const LONGEST = 300;

/** Text that is only here, or perhaps only here. */
export interface Stranded {
  text: string;
  /** Whether it is certain that nothing of it arrived. */
  sure: boolean;
}

/** A step without an answer, and what the computer has once it is done. */
interface Flight {
  step: Step;
  line: string;
  /** Length of all lines up to then. */
  lines: number;
}

/**
 * Writes what stands in the field on the computer. When the connection is lost
 * it stops and keeps the text in the field: what arrived is known up to the
 * last confirmation, and the person decides about the rest. Text that left the
 * field before its answer comes back to it if the answer is bad.
 */
export class Writer {
  /** Told when the field or what is stranded changed by itself. */
  onChange: (() => void) | null = null;
  readonly #send: (step: Step) => Promise<Outcome>;
  /** Told instead when nobody sees the field. */
  readonly #unseen: (sure: boolean) => void;
  readonly #typist = new Typist();
  /** The line as the computer confirmed it, and whole lines written since. */
  #confirmed = "";
  #lines = "";
  /** How much was taken from the front of `#lines`. */
  #before = 0;
  /** From this field, in order. */
  #flying: Flight[] = [];
  /** From before the cursor of the computer went somewhere else. */
  readonly #away = new Set<Flight>();
  #field = "";
  #stranded: { sure: boolean } | null = null;
  /** How much of the field came back after it had left. */
  #returned = 0;

  constructor(send: (step: Step) => Promise<Outcome>, unseen: (sure: boolean) => void = () => {}) {
    this.#send = send;
    this.#unseen = unseen;
  }

  get stranded(): Stranded | null {
    return this.#stranded && { sure: this.#stranded.sure, text: this.#rest() };
  }

  /** What should stand in the field now. */
  get field(): string {
    return GUARD + this.#field;
  }

  /** Follows the field. Returns its new content, `null` to leave it as it is. */
  input(value: string, composing = false): string | null {
    const whole = plain(value);
    this.#field = whole;
    if (this.#stranded) {
      this.#returned = Math.min(this.#returned, whole.length);
      // The person took out all that was left.
      if (whole === this.#confirmed) this.#stranded = null;
      return composing || value.startsWith(GUARD) ? null : this.field;
    }
    let { line } = this.#typist;
    let lines = this.#before + this.#lines.length;
    const { steps, replace } = this.#typist.follow(value, composing);
    if (replace !== null) this.#field = plain(replace);
    const ended = whole.split("\n").slice(0, -1);
    this.#lines += ended.map((each) => `${each}\n`).join("");
    for (const step of steps.flatMap(pieces)) {
      if ("key" in step && step.key === "enter") {
        lines += ended.shift()!.length + 1;
        line = "";
      } else line = replay(line, step);
      this.#write({ step, line, lines });
    }
    return replace;
  }

  #write(flight: Flight): void {
    this.#flying.push(flight);
    void this.#send(flight.step).then((outcome) => {
      if (this.#away.delete(flight)) return this.#settle(flight, outcome);
      // Thrown away, or already back in the field.
      const place = this.#flying.indexOf(flight);
      if (place < 0) return;
      this.#flying = this.#flying.filter((other) => other !== flight);
      if (outcome === "done") {
        this.#confirmed = flight.line;
        this.#lines = this.#lines.slice(flight.lines - this.#before);
        this.#before = flight.lines;
      } else if (outcome === "lost" || outcome === "unsent") {
        this.#strand(outcome === "unsent" && place === 0);
      } else {
        // What follows is on its way and may well arrive, so each has to answer for itself.
        this.#depart();
        this.#settle(flight, outcome);
      }
    });
  }

  /** Brings back what was written before the cursor went away and did not arrive. */
  #settle({ step }: Flight, outcome: Outcome): void {
    if (outcome === "done") return;
    // What is still on its way from here was written after it.
    if (!this.#stranded || this.#confirmed) this.leave();
    const known = this.#field.slice(0, this.#returned);
    const text = replay(known, step);
    if (text === known && !this.#stranded) return this.#changed();
    this.#field = text + this.#field.slice(this.#returned);
    this.#returned = text.length;
    this.#stranded = { sure: outcome !== "lost" && (this.#stranded?.sure ?? true) };
    this.#changed();
  }

  /** Sends what waited. */
  send(): void {
    if (!this.#stranded) return;
    const value = this.field;
    this.#stranded = null;
    this.#returned = 0;
    this.input(value);
    this.#changed();
  }

  /** The cursor of the computer goes somewhere else. Text that waits stays. */
  leave(): void {
    if (!this.#stranded) return this.#depart();
    const returned = this.#returned;
    this.#field = this.#rest();
    this.#begin();
    this.#returned = returned;
  }

  /** The field begins again, what is on its way is remembered. */
  #depart(): void {
    for (const flight of this.#flying) this.#away.add(flight);
    this.#flying = [];
    this.#field = "";
    this.#begin();
  }

  /** Throws away what is in the field. */
  reset(): void {
    this.#stranded = null;
    this.#flying = [];
    this.#field = "";
    this.#begin();
  }

  #begin(): void {
    this.#returned = 0;
    this.#typist.reset();
    this.#confirmed = this.#lines = "";
    this.#before = 0;
  }

  #strand(sure: boolean): void {
    this.#flying = [];
    this.#field = this.#lines + this.#field;
    this.#lines = "";
    this.#before = 0;
    this.#typist.reset(this.#confirmed);
    this.#stranded = { sure };
    this.#changed();
  }

  #changed(): void {
    if (this.onChange) this.onChange();
    else if (this.#stranded) this.#unseen(this.#stranded.sure);
  }

  /** Without the beginning that the computer has. */
  #rest(): string {
    const fresh = [...this.#field];
    const old = [...this.#confirmed];
    let same = 0;
    while (same < old.length && old[same] === fresh[same]) same++;
    return fresh.slice(same).join("");
  }
}

/** Long text in parts. */
function pieces(step: Step): Step[] {
  if (!("type" in step)) return [step];
  const characters = [...step.type];
  const parts: Step[] = [];
  for (let from = 0; from < characters.length; from += LONGEST) parts.push({ type: characters.slice(from, from + LONGEST).join("") });
  return parts;
}

/** The text that this step makes out of another. */
function replay(text: string, step: Step): string {
  if ("type" in step) return text + step.type;
  if (step.key === "enter") return text + "\n".repeat(step.times);
  return [...text].slice(0, -step.times).join("");
}

const plain = (value: string): string => value.replaceAll(GUARD, "").replaceAll("\r", "");
