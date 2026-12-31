import type { Permission } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import type { DeviceKey } from "../protocol/handshake.ts";
import { Connection } from "./connection.ts";
import type { Invitation } from "./login.ts";
import { authenticate, pair, TooOld } from "./login.ts";
import type { Computer } from "./store.ts";

export type PairingProblem =
  /** The computer is not waiting for a device. */
  | "closed"
  | "rejected"
  | "unreachable"
  /** The page came through, the connection did not: the browser objects to the certificate. */
  | "blocked"
  | "version";

export type State =
  /** No computer is stored. */
  | { is: "unpaired" }
  /** With `code` the person has to do something on the computer: compare it, or type it there. */
  | { is: "pairing"; code: string | null; compare: boolean }
  | { is: "pairing-failed"; reason: PairingProblem }
  /** `attempts` that failed since the last success. */
  | { is: "connecting"; attempts: number }
  | { is: "ready"; connection: Connection; permissions: ReadonlySet<Permission>; features: ReadonlySet<string>; addresses: readonly string[] }
  /** The computer does not know this device any more. */
  | { is: "revoked" }
  /** Another computer answers at this address now. */
  | { is: "replaced"; name: string }
  /** Client and agent speak different versions; the page has to be reloaded. */
  | { is: "outdated" };

export interface Options {
  url: string;
  deviceName: string;
  createKey(): Promise<DeviceKey>;
  computer: Computer | null;
  save(computer: Computer | null): void;
}

/** Pauses in ms after 0, 1, 2, … failures in a row. */
const RETRY = [100, 500, 1_000, 2_000, 4_000, 5_000];
const BLOCKED = 20_000;
/** A try older than this gives way to a new one. */
const STALE = 1_000;
const CHECK_EVERY = 10_000;

/**
 * Keeps one connection to the computer while the page is visible. Everything
 * the person does goes through `connection`, which is `null` in between.
 */
export class Session {
  state: State;
  computer: Computer | null;

  readonly #options: Options;
  readonly #listeners = new Set<() => void>();
  #visible = true;
  /** Rises whenever the running loop has to give up. */
  #run = 0;
  #wake: (() => void) | null = null;
  #opening: Connection | null = null;
  #openedAt = 0;

  constructor(options: Options) {
    this.#options = options;
    this.computer = options.computer;
    this.state = this.computer ? { is: "connecting", attempts: 0 } : { is: "unpaired" };
  }

  get connection(): Connection | null {
    return this.state.is === "ready" ? this.state.connection : null;
  }

  allows(permission: Permission): boolean {
    return this.state.is === "ready" && this.state.permissions.has(permission);
  }

  /** Whether this agent already knows a group of requests, see the protocol. */
  has(feature: string): boolean {
    return this.state.is === "ready" && this.state.features.has(feature);
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  start(): void {
    if (this.computer) void this.#keepConnected(++this.#run);
  }

  stop(): void {
    this.#run++;
    this.#drop();
  }

  /** A hidden page must not hold keys, and its timers sleep anyway. */
  setVisible(visible: boolean): void {
    if (this.#visible === visible) return;
    this.#visible = visible;
    if (visible) this.retryNow();
    else if (this.state.is === "ready" || this.state.is === "connecting") this.#drop();
  }

  /** Something changed, such as the network: no point in waiting any longer. */
  retryNow(): void {
    if (this.#wake) return this.#wake();
    // A try that has been waiting for a while may belong to the network before.
    if (this.state.is === "connecting" && performance.now() - this.#openedAt > STALE) this.#opening?.close();
  }

  forget(): void {
    this.stop();
    this.computer = null;
    this.#options.save(null);
    this.#set({ is: "unpaired" });
  }

  /** Decides whether a key that the browser cannot guard is stored. */
  keep(keep: boolean): void {
    if (!this.computer) return;
    this.computer = { ...this.computer, keep };
    this.#options.save(this.computer);
    this.#set(this.state);
  }

  /** Pairs by QR code, or by six digits without one, and stays connected. */
  async pair(invitation: Invitation | null): Promise<void> {
    this.stop();
    const run = ++this.#run;
    const compare = invitation !== null;
    this.#set({ is: "pairing", code: null, compare });
    let connection: Connection | null = null;
    try {
      connection = await this.#open();
      const key = await this.#options.createKey();
      const fingerprint = await pair(connection, key, this.#options.deviceName, invitation, (code) => {
        if (run === this.#run) this.#set({ is: "pairing", code, compare });
      });
      if (run !== this.#run) return connection.close();
      const { server_name: name, server_id: serverId } = connection.hello;
      this.computer = { name, serverId, fingerprint, key };
      this.#options.save(this.computer);
    } catch (error) {
      connection?.close();
      const reason = await reasonOf(error, this.#options.url.replace(/^ws/, "http"));
      if (run === this.#run) this.#set({ is: "pairing-failed", reason });
      return;
    }
    await this.#keepConnected(run, connection);
  }

  async #keepConnected(run: number, paired: Connection | null = null): Promise<void> {
    let attempts = 0;
    let fresh = paired;
    while (run === this.#run && this.computer) {
      if (this.state.is !== "connecting" || this.state.attempts !== attempts) {
        this.#set({ is: "connecting", attempts });
      }
      while (!this.#visible && run === this.#run) await this.#sleep(Infinity);
      if (run !== this.#run) break;
      let pause = RETRY[Math.min(attempts, RETRY.length - 1)]!;
      try {
        const connection = fresh ?? (await this.#open());
        fresh = null;
        this.#opening = connection;
        const { server_id, server_name } = connection.hello;
        if (server_id !== this.computer.serverId) {
          connection.close();
          return this.#set({ is: "replaced", name: server_name });
        }
        const { permissions, features = [], addresses } = await authenticate(connection, this.computer.key, this.computer.fingerprint);
        if (run !== this.#run || !this.#visible) {
          connection.close();
          continue;
        }
        attempts = 0;
        this.#rename(server_name);
        this.#set({ is: "ready", connection, permissions: new Set(permissions), features: new Set(features), addresses });
        await this.#watch(connection);
        // At once, so that nothing goes on as if it were still there.
        if (run === this.#run) this.#set({ is: "connecting", attempts });
      } catch (error) {
        this.#opening?.close();
        if (run !== this.#run) break;
        const code = error instanceof Refused ? error.code : null;
        if (code === "unauthorized") return this.#set({ is: "revoked" });
        if (code === "unsupported_protocol") return this.#set({ is: "outdated" });
        if (code === "rate_limited") pause = BLOCKED;
        attempts++;
      }
      this.#opening = null;
      if (run === this.#run && this.#visible && pause > 0) await this.#sleep(pause);
    }
  }

  #open(): Promise<Connection> {
    this.#openedAt = performance.now();
    return Connection.open(this.#options.url, (connection) => (this.#opening = connection));
  }

  /** Until the connection ends, or the computer stops answering. */
  async #watch(connection: Connection): Promise<void> {
    const timer = setInterval(async () => {
      if (!(await connection.alive())) connection.close();
    }, CHECK_EVERY);
    this.#wake = async () => {
      if (!(await connection.alive(1_500))) connection.close();
    };
    await connection.ended;
    this.#wake = null;
    clearInterval(timer);
  }

  #sleep(ms: number): Promise<void> {
    return new Promise((resolve) => {
      const timer = ms === Infinity ? undefined : setTimeout(() => wake(), ms);
      const wake = this.#wake = () => {
        clearTimeout(timer);
        this.#wake = null;
        resolve();
      };
    });
  }

  #drop(): void {
    if (this.state.is === "ready") this.state.connection.close();
    this.#opening?.close();
    this.#opening = null;
    this.#wake?.();
  }

  #rename(name: string): void {
    if (!this.computer || this.computer.name === name) return;
    this.computer = { ...this.computer, name };
    this.#options.save(this.computer);
  }

  #set(state: State): void {
    this.state = state;
    for (const listener of this.#listeners) listener();
  }
}

async function reasonOf(error: unknown, page: string): Promise<PairingProblem> {
  if (error instanceof TooOld) return "version";
  if (!(error instanceof Refused)) {
    // The browser does not tell a script why a connection failed.
    const answers = await fetch(page, { cache: "no-store" }).then(() => true, () => false);
    return answers ? "blocked" : "unreachable";
  }
  if (error.code === "pairing_closed") return "closed";
  if (error.code === "unsupported_protocol") return "version";
  return "rejected";
}
