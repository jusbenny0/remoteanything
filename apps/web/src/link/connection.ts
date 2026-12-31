import type {
  Button,
  MessageOf,
  ReplyKey,
  ReplyOf,
  Request,
  ServerMessage,
} from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";

/** For everything that no person has to decide. */
const OPEN_TIMEOUT = 5_000;
const ANSWER_TIMEOUT = 15_000;
/** Bytes waiting in the browser above which movements are added up instead of queued. */
const CONGESTED = 1_024;
/** Bytes of one message that the computer accepts. */
const LONGEST = 64 * 1024;

/** While something is held, the computer ends a connection that is silent for long. */
const HOLDING = 1_000;

/** The connection ended before the answer came. */
export class Disconnected extends Error {
  constructor(reason = "disconnected") {
    super(reason);
    this.name = "Disconnected";
  }
}

/** The computer would end the connection instead of reading it. */
export class TooLong extends Error {}

interface Waiting {
  since: number;
  resolve(data: unknown): void;
  reject(error: Error): void;
}

type Motion = "pointer.move" | "pointer.scroll";

/** One WebSocket from `hello` to its end. It never reconnects; `Session` does. */
export class Connection {
  /** Settles when the connection is over, for whatever reason. */
  readonly ended: Promise<void>;
  hello!: MessageOf<"hello">;

  readonly #socket: WebSocket;
  readonly #requests = new Map<number, Waiting>();
  /** Messages of the handshake, which have no `id`, and who waits for the next one. */
  readonly #inbox: ServerMessage[] = [];
  #reader: ((message: ServerMessage | Error) => void) | null = null;
  #listener: (data: Record<string, unknown>) => void = () => {};
  #lastId = 0;
  /** How long the last answers took. */
  #times: number[] = [];
  #over = false;
  #settleEnded!: () => void;
  readonly #held = new Map<string, Request>();
  #holding: ReturnType<typeof setInterval> | undefined;
  readonly #motion: Record<Motion, [number, number]> = {
    "pointer.move": [0, 0],
    "pointer.scroll": [0, 0],
  };
  /** Where the pointer has to be; only the last place counts. */
  #place: Extract<Request, { type: "pointer.move_to" }> | null = null;
  #flushTimer: ReturnType<typeof setTimeout> | undefined;

  private constructor(socket: WebSocket) {
    this.#socket = socket;
    socket.onmessage = (event) => this.#receive(JSON.parse(String(event.data)) as ServerMessage);
    socket.onclose = () => this.#end();
    this.ended = new Promise((resolve) => {
      this.#settleEnded = resolve;
    });
  }

  /** `created` gets it before it is open, to be able to give it up. */
  static async open(url: string, created?: (connection: Connection) => void): Promise<Connection> {
    const connection = new Connection(new WebSocket(url));
    created?.(connection);
    connection.hello = await connection.expect("hello");
    return connection;
  }

  get isOpen(): boolean {
    return !this.#over && this.#socket.readyState === WebSocket.OPEN;
  }

  /** Milliseconds to an answer, without what the computer did for longer ones. */
  get distance(): number {
    return this.#times.length > 0 ? Math.min(...this.#times) : 0;
  }

  close(): void {
    if (this.isOpen) this.release();
    this.#socket.close();
    // A socket on a dead network takes a minute to report that it is closed.
    this.#end();
  }

  /** The next message of the handshake, which has to be of this type and come in time. */
  async expect<T extends ServerMessage["type"]>(type: T, timeout = OPEN_TIMEOUT): Promise<MessageOf<T>> {
    const timer = setTimeout(() => this.close(), timeout);
    let message: ServerMessage;
    try {
      message = this.#inbox.shift() ?? (await this.#nextMessage());
    } finally {
      clearTimeout(timer);
    }
    if (message.type === "error") throw new Refused(message.code, message.message);
    if (message.type !== type) throw new Error(`expected ${type}, got ${message.type}`);
    return message as MessageOf<T>;
  }

  /** Sends without asking for an answer. Dropped when the connection is over. */
  tell(request: Request): void {
    if (!this.isOpen) return;
    // Whatever moved before a click has to arrive before it.
    this.#flush();
    this.#socket.send(JSON.stringify(request));
  }

  /** Sends and waits until it was done. */
  async do(request: Request): Promise<void> {
    await this.#ask(request, ANSWER_TIMEOUT);
  }

  /** Sends and waits for this part of the answer. */
  async ask<K extends ReplyKey>(request: Request, key: K, timeout = ANSWER_TIMEOUT): Promise<ReplyOf<K>> {
    const data = (await this.#ask(request, timeout)) as Record<K, ReplyOf<K>> | undefined;
    if (data?.[key] === undefined) throw new Error(`no ${key} in the answer to ${request.type}`);
    return data[key];
  }

  /** The whole answer, for a caller that does not know the type of the request. */
  async askAny(request: Request): Promise<Record<string, unknown>> {
    return ((await this.#ask(request, ANSWER_TIMEOUT)) ?? {}) as Record<string, unknown>;
  }

  /** What the computer reports by itself after `watch`. */
  onEvent(listener: (data: Record<string, unknown>) => void): void {
    this.#listener = listener;
  }

  /** Whether the computer still answers. A dead network does not close a socket. */
  async alive(timeout = 3_000): Promise<boolean> {
    try {
      await this.#ask({ type: "ping" }, timeout);
      return true;
    } catch {
      return false;
    }
  }

  move(dx: number, dy: number): void {
    this.#add("pointer.move", dx, dy);
  }

  scroll(dx: number, dy: number): void {
    this.#add("pointer.scroll", dx, dy);
  }

  /** Puts the pointer to a place on a monitor, both 0 to 1. */
  moveTo(monitor: string, x: number, y: number): void {
    const exact = (value: number) => Math.round(value * 1e5) / 1e5;
    this.#place = { type: "pointer.move_to", monitor, x: exact(x), y: exact(y) };
    this.#flushSoon();
  }

  /** Presses a button until `up`, or until `release` if that never comes. */
  buttonDown(button: Button): void {
    this.#hold(button, { type: "pointer.button", button, action: "up" });
    this.tell({ type: "pointer.button", button, action: "down" });
  }

  buttonUp(button: Button): void {
    this.#let(button);
  }

  keyDown(key: string): void {
    this.#hold(`key ${key}`, { type: "key.event", key, action: "up" });
    this.tell({ type: "key.event", key, action: "down" });
  }

  keyUp(key: string): void {
    this.#let(`key ${key}`);
  }

  /** Lets go of everything, for when the page can no longer see the fingers. */
  release(): void {
    for (const name of [...this.#held.keys()]) this.#let(name);
  }

  #hold(name: string, up: Request): void {
    if (!this.isOpen) return;
    this.#held.set(name, up);
    // From a timer of the page, so that it stops when the page is frozen.
    this.#holding ??= setInterval(() => void this.alive(), HOLDING);
  }

  #let(name: string): void {
    const up = this.#held.get(name);
    if (this.#held.delete(name) && up) this.tell(up);
    if (this.#held.size === 0) this.#stopHolding();
  }

  #stopHolding(): void {
    clearInterval(this.#holding);
    this.#holding = undefined;
  }

  #ask(request: Request, timeout: number): Promise<unknown> {
    if (!this.isOpen) return Promise.reject(new Disconnected());
    const id = ++this.#lastId;
    const message = JSON.stringify({ id, ...request });
    if (new TextEncoder().encode(message).length > LONGEST) return Promise.reject(new TooLong());
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.#requests.delete(id);
        reject(new Disconnected("no answer"));
      }, timeout);
      const settle =
        <T>(done: (value: T) => void) =>
        (value: T) => {
          clearTimeout(timer);
          done(value);
        };
      this.#requests.set(id, { since: performance.now(), resolve: settle(resolve), reject: settle(reject) });
      this.#flush();
      this.#socket.send(message);
    });
  }

  #add(type: Motion, dx: number, dy: number): void {
    const sum = this.#motion[type];
    sum[0] += dx;
    sum[1] += dy;
    this.#flushSoon();
  }

  #flushSoon(): void {
    if (this.#socket.bufferedAmount < CONGESTED) this.#flush();
    else this.#flushTimer ??= setTimeout(() => this.#flush(), 8);
  }

  #flush(): void {
    clearTimeout(this.#flushTimer);
    this.#flushTimer = undefined;
    if (this.#place && this.isOpen) this.#socket.send(JSON.stringify(this.#place));
    this.#place = null;
    for (const type of ["pointer.move", "pointer.scroll"] as const) {
      const sum = this.#motion[type];
      const [dx, dy] = sum;
      if (dx === 0 && dy === 0) continue;
      sum[0] = sum[1] = 0;
      if (this.isOpen) this.#socket.send(JSON.stringify({ type, dx: round(dx), dy: round(dy) }));
    }
  }

  #receive(message: ServerMessage): void {
    if (message.type === "result") {
      this.#take(message.id)?.resolve(message.data);
    } else if (message.type === "error" && message.id != null) {
      this.#take(message.id)?.reject(new Refused(message.code, message.message));
    } else if (message.type === "event") {
      this.#listener(message.data as Record<string, unknown>);
    } else if (this.#reader) {
      this.#reader(message);
      this.#reader = null;
    } else if (this.#inbox.length < 8) {
      // Afterwards only errors of messages without an ID end up here.
      this.#inbox.push(message);
    }
  }

  #take(id: number): Waiting | undefined {
    const waiting = this.#requests.get(id);
    this.#requests.delete(id);
    if (waiting) this.#times = [...this.#times.slice(-3), performance.now() - waiting.since];
    return waiting;
  }

  #nextMessage(): Promise<ServerMessage> {
    if (this.#over) return Promise.reject(new Disconnected());
    return new Promise((resolve, reject) => {
      this.#reader = (message) => (message instanceof Error ? reject(message) : resolve(message));
    });
  }

  #end(): void {
    if (this.#over) return;
    this.#over = true;
    clearTimeout(this.#flushTimer);
    this.#held.clear();
    this.#stopHolding();
    this.#reader?.(new Disconnected());
    this.#reader = null;
    for (const { reject } of this.#requests.values()) reject(new Disconnected());
    this.#requests.clear();
    this.#settleEnded();
  }
}

const round = (value: number): number => Math.round(value * 100) / 100;
