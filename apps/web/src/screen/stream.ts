import type { Connection } from "../link/connection.ts";
import { ticket } from "../link/ticket.ts";

/** The desktop may ask the person first, for up to a minute. */
const START_TIMEOUT = 65_000;
/** From sharp to small, for networks that cannot carry more. */
const LEVELS = [
  { share: 1, quality: 70 },
  { share: 0.7, quality: 55 },
  { share: 0.5, quality: 40 },
];
/** A picture that travels longer than this is too large, in ms. */
const SLOW = 250;
/** So many slow ones in a row are not a coincidence. */
const PATIENCE = 3;
const RETRY = 500;

/** The computer sends one picture at a time, so only the newest may stop it. */
let newest: Stream | null = null;

/** Pictures of one monitor, one after another, each asked for when the one before was shown. */
export class Stream {
  picture: ImageBitmap | null = null;
  /** `stopped`: on the computer, or it refused. */
  state: "starting" | "running" | "stopped" = "starting";
  /** Why it was refused. */
  error: unknown = null;

  readonly #connection: Connection;
  readonly #monitor: string;
  readonly #width: number;
  readonly #listeners = new Set<() => void>();
  readonly #end = new AbortController();

  constructor(connection: Connection, monitor: string, width: number) {
    this.#connection = connection;
    this.#monitor = monitor;
    this.#width = width;
    newest = this;
    void this.#run();
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  stop(): void {
    if (this.#end.signal.aborted) return;
    this.#end.abort();
    if (newest === this) this.#connection.tell({ type: "screen.stop" });
    this.picture?.close();
    this.picture = null;
  }

  async #run(): Promise<void> {
    try {
      for (const [index, level] of LEVELS.entries()) {
        const screen = await this.#connection.ask(
          {
            type: "screen.start",
            monitor: this.#monitor,
            max_width: Math.round(this.#width * level.share),
            quality: level.quality,
          },
          "screen",
          START_TIMEOUT,
        );
        if (this.#end.signal.aborted) {
          // Left while the desktop was asking.
          if (newest === this) this.#connection.tell({ type: "screen.stop" });
          return;
        }
        const url = ticket(screen.url);
        if (!url) break;
        if (!(await this.#follow(url, screen.key, index < LEVELS.length - 1))) break;
      }
    } catch (error) {
      this.error = error;
    }
    // Without a connection there will be another stream as soon as it is back.
    if (!this.#end.signal.aborted && this.#connection.isOpen) this.#set("stopped");
  }

  /** Until it is over, or `true` when it should go on with smaller pictures. */
  async #follow(url: string, key: string, canShrink: boolean): Promise<boolean> {
    const { signal } = this.#end;
    let after = "0";
    let slow = 0;
    while (!signal.aborted) {
      let response: Response;
      let picture: ImageBitmap;
      const address = new URL(url, location.href);
      address.searchParams.set("after", after);
      try {
        response = await fetch(address, { headers: { "X-Key": key }, cache: "no-store", signal });
        if (response.status === 204) continue;
        if (!response.ok) return false;
        const began = performance.now();
        picture = await createImageBitmap(await response.blob());
        slow = performance.now() - began > SLOW ? slow + 1 : 0;
      } catch {
        // The connection beside it finds out whether the computer is still there.
        if (!signal.aborted) await new Promise((resolve) => setTimeout(resolve, RETRY));
        if (!this.#connection.isOpen) return false;
        continue;
      }
      if (signal.aborted) {
        picture.close();
        break;
      }
      after = response.headers.get("X-Frame") ?? after;
      this.picture?.close();
      this.picture = picture;
      this.#set("running");
      if (canShrink && slow >= PATIENCE) return true;
    }
    return false;
  }

  #set(state: Stream["state"]): void {
    this.state = state;
    for (const listener of this.#listeners) listener();
  }
}
