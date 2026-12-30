import type { Step } from "./typist.ts";
import { GUARD, Typist } from "./typist.ts";

/**
 * `done`: the computer confirmed it. `lost`: the connection ended before the
 * answer. `unsent`: there was no connection. `refused`: it said no to this text.
 */
export type Outcome = "done" | "lost" | "unsent" | { refused: string };

/** Text that is only here, or perhaps only here. */
export interface Stranded {
  text: string;
  /** Whether it is certain that nothing of it arrived. */
  sure: boolean;
}

/** Steps without an answer, and what the computer has once they are done. */
interface Flight {
  steps: Step[];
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
  readonly #send: (steps: Step[]) => Promise<Outcome>;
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

  constructor(send: (steps: Step[]) => Promise<Outcome>, unseen: (sure: boolean) => void = () => {}) {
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
    const { steps, replace } = this.#typist.follow(value, composing);
    if (replace !== null) this.#field = plain(replace);
    this.#lines += whole.slice(0, whole.lastIndexOf("\n") + 1);
    this.#write(steps);
    return replace;
  }

  #write(steps: Step[]): void {
    if (steps.length === 0) return;
    const flight = { steps, line: this.#typist.line, lines: this.#before + this.#lines.length };
    this.#flying.push(flight);
    void this.#send(steps).then((outcome) => {
      if (this.#away.delete(flight)) return this.#settle(flight, outcome);
      // Thrown away, or already back in the field.
      if (!this.#flying.includes(flight)) return;
      this.#flying = this.#flying.filter((other) => other !== flight);
      if (outcome === "done") {
        this.#confirmed = flight.line;
        this.#lines = this.#lines.slice(flight.lines - this.#before);
        this.#before = flight.lines;
      } else if (outcome === "lost" || outcome === "unsent") {
        this.#strand(outcome === "unsent" && this.#flying.length === 0);
      } else {
        // What follows is on its way and may well arrive, so each has to answer for itself.
        this.#depart();
        this.#settle(flight, outcome);
      }
    });
  }

  /** Brings back what was written before the cursor went away and did not arrive. */
  #settle({ steps }: Flight, outcome: Outcome): void {
    if (outcome === "done") return;
    // What is still on its way from here was written after it.
    if (!this.#stranded || this.#confirmed) this.leave();
    const known = this.#field.slice(0, this.#returned);
    const text = typeof outcome === "object" ? known + outcome.refused : replay(known, steps);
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

/** The text that these steps make out of another. */
function replay(text: string, steps: Step[]): string {
  let characters = [...text];
  for (const step of steps) {
    if ("type" in step) characters.push(...step.type);
    else if (step.key === "enter") characters.push(..."\n".repeat(step.times));
    else characters = characters.slice(0, Math.max(0, characters.length - step.times));
  }
  return characters.join("");
}

const plain = (value: string): string => value.replaceAll(GUARD, "").replaceAll("\r", "");
