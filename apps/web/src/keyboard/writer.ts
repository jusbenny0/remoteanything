import type { Step } from "./typist.ts";
import { GUARD, Typist } from "./typist.ts";

/**
 * `done`: the computer confirmed it. `refused`: it said no. `lost`: the
 * connection ended before the answer. `unsent`: there was no connection.
 */
export type Outcome = "done" | "refused" | "lost" | "unsent";

/** Text that is only here, or perhaps only here. */
export interface Stranded {
  text: string;
  /** Whether it is certain that nothing of it arrived. */
  sure: boolean;
}

/**
 * Writes what stands in the field on the computer. When the connection is lost
 * it stops and keeps the text in the field: what arrived is known up to the
 * last confirmation, and the person decides about the rest.
 */
export class Writer {
  readonly #send: (steps: Step[]) => Promise<Outcome>;
  readonly #changed: () => void;
  readonly #typist = new Typist();
  /** The line as the computer confirmed it, and whole lines written since. */
  #confirmed = "";
  #lines = "";
  #flying = 0;
  /** Rises whenever answers that are still to come mean nothing any more. */
  #turn = 0;
  #field = "";
  #stranded: { sure: boolean } | null = null;

  constructor(send: (steps: Step[]) => Promise<Outcome>, changed: () => void) {
    this.#send = send;
    this.#changed = changed;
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
    if (this.#stranded) return composing || value.startsWith(GUARD) ? null : this.field;
    const { steps, replace } = this.#typist.follow(value, composing);
    if (replace !== null) this.#field = plain(replace);
    this.#lines += whole.slice(0, whole.lastIndexOf("\n") + 1);
    this.#write(steps);
    return replace;
  }

  #write(steps: Step[]): void {
    if (steps.length === 0) return;
    const turn = this.#turn;
    this.#flying++;
    void this.#send(steps).then((outcome) => {
      if (turn !== this.#turn) return;
      this.#flying--;
      if (outcome === "done") {
        if (this.#flying === 0) this.#checkpoint();
      } else if (outcome === "refused") {
        this.reset();
        this.#changed();
      } else {
        this.#strand(outcome === "unsent" && this.#flying === 0);
      }
    });
  }

  /** Sends what waited. */
  send(): void {
    if (!this.#stranded) return;
    const value = this.field;
    this.#stranded = null;
    this.input(value);
    this.#changed();
  }

  /** The cursor of the computer goes somewhere else. Text that waits stays. */
  leave(): void {
    if (!this.#stranded) return this.reset();
    this.#field = this.#rest();
    this.#begin();
  }

  reset(): void {
    this.#stranded = null;
    this.#field = "";
    this.#begin();
  }

  #begin(): void {
    this.#turn++;
    this.#flying = 0;
    this.#typist.reset();
    this.#checkpoint();
  }

  #checkpoint(): void {
    this.#confirmed = this.#typist.line;
    this.#lines = "";
  }

  #strand(sure: boolean): void {
    this.#turn++;
    this.#flying = 0;
    this.#field = this.#lines + this.#field;
    this.#lines = "";
    this.#typist.reset(this.#confirmed);
    this.#stranded = { sure };
    this.#changed();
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

const plain = (value: string): string => value.replaceAll(GUARD, "").replaceAll("\r", "");
