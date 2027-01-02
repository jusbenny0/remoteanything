/**
 * A small stand-in for the agent: speaks the protocol, checks every signature,
 * and records what it was asked to do instead of doing it.
 */
import { readFile } from "node:fs/promises";
import type { IncomingMessage, Server, ServerResponse } from "node:http";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { extname, join, normalize } from "node:path";
import type { WebSocket } from "ws";
import { WebSocketServer } from "ws";
import * as handshake from "../../src/protocol/handshake.ts";
import type { ErrorCode, Permission, Reply, Request, ServerMessage, Topic } from "../../src/protocol/messages.ts";
import { PROTOCOL } from "../../src/protocol/messages.ts";
import { desktop } from "./desktop.ts";
import { REMOTES } from "./remotes.ts";
import { World } from "./world.ts";

const DIST = join(import.meta.dirname, "../../dist");
const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".webmanifest": "application/manifest+json",
};
/** Icons of this computer, when it has any of these. */
const ICONS = ["Papirus/48x48/apps", "breeze/apps/48", "hicolor/scalable/apps"].map((path) => join("/usr/share/icons", path));
const PICTURE = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300"><path fill="#27435e" d="M0 0h300v300H0z"/>
<circle cx="205" cy="92" r="38" fill="#f0c987"/><path fill="#8a5a3b" d="M0 190l90-60 70 50 60-34 80 56v98H0z"/>
<path fill="#e9dfca" d="M0 236l120-30 180 40v54H0z"/><path stroke="#27435e" stroke-width="5" d="M20 268l260-16"/></svg>`;
const ALL: Permission[] = ["input", "media", "audio", "power", "launch", "command", "http", "windows", "processes", "files", "clipboard", "screen", "wake", "links", "lights", "edit", "update"];

/** Thrown while handling a request, sent as an `error`. */
export class Failure extends Error {
  readonly code: ErrorCode;

  constructor(code: ErrorCode, message: string = code) {
    super(message);
    this.code = code;
  }
}

interface Device {
  publicKey: Uint8Array;
  permissions: Permission[];
}

/** Asked by the page itself; the log is about what the person did. */
const QUIET = new Set(["ping", "watch", "remotes.list", "catalogue.list", "processes.list", "update.get"]);

export class Agent {
  readonly world: World;
  readonly fingerprint = handshake.random(32);
  readonly devices = new Map<string, Device>();
  /** Every request in the order it came, without the handshake. */
  readonly log: Request[] = [];
  /** Decides like the person at the computer. */
  accept: (deviceName: string, code: string) => Promise<boolean> = async () => true;
  /** Milliseconds before a request is looked at, to imitate a slow network. */
  delay = 0;
  /** Milliseconds for each character of a text. */
  typing = 0;
  /** Until this is done no request is looked at. */
  hold: Promise<void> | null = null;
  /** Milliseconds from a request to its answer on the way. Unlike `delay`, many can be on their way at once. */
  lag = 0;
  protocol = PROTOCOL;
  serverId = "stand-in";
  permissions = ALL;
  /** Where else it can be reached. */
  addresses: string[] = [];

  #secret: Uint8Array | null = null;
  #typed: Promise<string> | null = null;
  #server: Server | null = null;
  #sockets = new Set<WebSocket>();

  /** Groups of newer requests. Without `watch` the client has to ask again and again. */
  features = ["watch", "windows", "player", "controls", "apps", "processes", "files", "clipboard", "audio", "power", "screen", "point", "wake", "links", "lights", "edit", "catalogue", "update"];
  /** Requests that it refuses, and with what. */
  readonly refuses = new Map<Request["type"], ErrorCode>();
  /** Topics it cannot report though it can report others. */
  unreported = new Set<Topic>();
  /** Topics whose watch events are held back for now. */
  readonly withheld = new Set<Topic>();
  /** Milliseconds to read power/brightness state (watch event and state-returning power requests). */
  powerDelay = 0;
  /** Requests that it never answers, as if the network had died. */
  readonly ignores = new Set<Request["type"]>();
  /** Pointer, key and text messages of one connection that may wait, as in the real one. */
  places = 256;
  /** Goes behind the script of the page, as in another version of it. */
  addition = "";
  /** How long a device that holds something may be silent. */
  patience = 5_000;
  readonly #watching = new Map<WebSocket, () => void>();

  constructor(remotes = REMOTES) {
    this.world = new World(structuredClone(remotes));
  }

  /** Reports what changed in the world without the client. */
  changed(): void {
    for (const report of this.#watching.values()) report();
  }

  async listen(port = 0): Promise<string> {
    const server = createServer((request, response) => void this.#serve(request, response));
    const sockets = new WebSocketServer({ server });
    sockets.on("connection", (socket) => this.#converse(socket));
    await new Promise<void>((resolve) => server.listen(port, "127.0.0.1", resolve));
    this.#server = server;
    return `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  }

  async stop(): Promise<void> {
    this.disconnect();
    const server = this.#server;
    this.#server = null;
    server?.closeAllConnections();
    await new Promise((resolve) => (server ? server.close(resolve) : resolve(null)));
  }

  disconnect(): void {
    for (const socket of this.#sockets) socket.terminate();
  }

  /** Opens the pairing window; the result goes behind the address. */
  invite(): string {
    this.#secret = handshake.random(16);
    return `#pair?v=1&fp=${handshake.encode(this.fingerprint)}&s=${handshake.encode(this.#secret)}`;
  }

  /** Opens it for pairing by code. `typed` is what the person types. */
  inviteByCode(typed: Promise<string>): void {
    this.#typed = typed;
  }

  async #serve(request: IncomingMessage, response: ServerResponse): Promise<void> {
    if (request.url === "/t/picture.svg") {
      response.writeHead(200, { "Content-Type": "image/svg+xml" }).end(PICTURE);
      return;
    }
    const [, icon] = /^\/t\/icon\/([a-z-]+)$/.exec(request.url ?? "") ?? [];
    if (icon) {
      const found = await Promise.any(ICONS.map((path) => readFile(join(path, `${icon}.svg`)))).catch(() => null);
      return void response.writeHead(found ? 200 : 404, { "Content-Type": "image/svg+xml" }).end(found);
    }
    if (request.url === "/run") return this.#run(request, response);
    if (request.url?.startsWith("/t/screen")) return this.#show(request, response);
    const [, direction, name = ""] = /^\/t\/(up|down)\/(.+)$/.exec(request.url ?? "") ?? [];
    if (direction) {
      const path = decodeURIComponent(name);
      if (direction === "down") {
        response.writeHead(200, { "Content-Disposition": "attachment" }).end(this.world.computer.contents[path] ?? "");
        return;
      }
      const parts: Buffer[] = [];
      for await (const part of request) parts.push(part as Buffer);
      this.world.computer.store(path, Buffer.concat(parts));
      response.writeHead(204).end();
      return;
    }
    const path = normalize(new URL(request.url ?? "/", "http://x").pathname);
    const file = join(DIST, path === "/" ? "index.html" : path);
    try {
      const found = await readFile(file);
      const body = extname(file) === ".js" ? Buffer.concat([found, Buffer.from(this.addition)]) : found;
      response.writeHead(200, {
        "Content-Type": TYPES[extname(file)] ?? "application/octet-stream",
        "Content-Security-Policy":
          "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; media-src blob:; " +
          "connect-src 'self'; manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        "Cache-Control": "no-cache",
      });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  }

  /** One press by whoever has the link. */
  async #run(request: IncomingMessage, response: ServerResponse): Promise<void> {
    const parts: Buffer[] = [];
    for await (const part of request) parts.push(part as Buffer);
    const { secret, press } = JSON.parse(Buffer.concat(parts).toString()) as { secret: string; press?: boolean };
    const given = this.world.computer.links.find((link) => link.url === `/#run?s=${secret}`);
    if (!given || given.broken) return void response.writeHead(404).end();
    if (press) this.world.computer.pressed.push(given.name);
    response.writeHead(200, { "Content-Type": "application/json" });
    response.end(JSON.stringify({ name: given.name, valid_until: given.valid_until }));
  }

  /** Waits for a newer picture like the real one, though not for as long. */
  async #show(request: IncomingMessage, response: ServerResponse): Promise<void> {
    const { computer } = this.world;
    const after = Number(new URL(request.url!, "http://x").searchParams.get("after"));
    for (let waited = 0; waited < 1_000; waited += 20) {
      const { screen } = computer;
      if (!screen || request.headers["x-key"] !== screen.key) return void response.writeHead(404).end();
      if (computer.frame > after) {
        const headers = { "Content-Type": "image/png", "X-Frame": computer.frame };
        const height = Math.round((screen.width * 9) / 16);
        response.writeHead(200, headers).end(desktop(screen.width, height, computer.pointer));
        return;
      }
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    response.writeHead(204).end();
  }

  #watch(socket: WebSocket, send: (message: ServerMessage) => void, topics: Topic[], remote: string): void {
    const told = new Map<Topic, string>();
    this.#watching.set(socket, () => {
      for (const topic of topics) {
        if (this.withheld.has(topic)) continue;
        const data: Reply | null = this.world.report(topic, remote);
        if (!data || told.get(topic) === JSON.stringify(data)) continue;
        told.set(topic, JSON.stringify(data));
        if (topic === "power" && this.powerDelay > 0) {
          setTimeout(() => {
            if (socket.readyState === socket.OPEN && this.#watching.has(socket)) send({ type: "event", data });
          }, this.powerDelay);
        } else {
          send({ type: "event", data });
        }
      }
    });
  }

  #converse(socket: WebSocket): void {
    this.#sockets.add(socket);
    const nonce = handshake.random(32);
    /** After half of the way there and back. */
    const travel = (arrive: () => void) => void (this.lag ? setTimeout(arrive, this.lag / 2) : arrive());
    const send = (message: ServerMessage) => travel(() => socket.send(JSON.stringify(message)));
    send({
      type: "hello",
      protocol: this.protocol,
      server_id: this.serverId,
      server_name: this.world.name,
      fingerprint: handshake.encode(this.fingerprint),
      nonce: handshake.encode(nonce),
    });
    let device: Device | null = null;
    let pairing: { request: Extract<Request, { type: "pair.request" }>; nonce: Uint8Array } | null = null;
    const held = new Set<string>();

    const handle = async (request: Request & { id?: number | null }): Promise<ServerMessage | null> => {
      switch (request.type) {
        case "pair.request": {
          if (request.protocol !== this.protocol) throw new Failure("unsupported_protocol");
          const open = request.method === "qr" ? this.#secret : this.#typed;
          if (!open) throw new Failure("pairing_closed");
          pairing = { request, nonce: handshake.random(32) };
          return { type: "pair.challenge", nonce: handshake.encode(pairing.nonce) };
        }
        case "pair.reveal": {
          if (!pairing) throw new Failure("bad_request");
          const clientNonce = handshake.decode(request.nonce, 32);
          const publicKey = handshake.decode(pairing.request.device_key, 32);
          const transcript = handshake.transcript({
            fingerprint: this.fingerprint,
            deviceKey: publicKey,
            deviceName: pairing.request.device_name,
            clientNonce,
            serverNonce: pairing.nonce,
          });
          const byCode = pairing.request.method === "pin";
          const honest =
            pairing.request.commitment === handshake.encode(handshake.commitment(clientNonce)) &&
            (byCode || request.proof === handshake.encode(handshake.proof(this.#secret!, transcript))) &&
            handshake.verify(handshake.decode(request.signature, 64), transcript, publicKey);
          if (!byCode) this.#secret = null;
          if (!honest) throw new Failure("pairing_rejected");
          send({ type: "pair.pending" });
          const agreed = byCode
            ? (await this.#typed) === handshake.code(transcript)
            : await this.accept(pairing.request.device_name, handshake.code(transcript));
          this.#typed = null;
          if (!agreed) throw new Failure("pairing_rejected");
          const id = handshake.deviceId(publicKey);
          this.devices.set(id, { publicKey, permissions: this.permissions });
          return { type: "pair.done", device_id: id, permissions: this.permissions };
        }
        case "auth": {
          if (request.protocol !== this.protocol) throw new Failure("unsupported_protocol");
          const known = this.devices.get(request.device_id);
          const message = handshake.authMessage(this.fingerprint, nonce, request.device_id);
          if (!known || !handshake.verify(handshake.decode(request.signature, 64), message, known.publicKey)) {
            throw new Failure("unauthorized");
          }
          device = known;
          return { type: "auth.ok", device_id: request.device_id, permissions: known.permissions, addresses: this.addresses, features: this.features };
        }
      }
      if (!device) throw new Failure("unauthorized");
      if (!QUIET.has(request.type)) this.log.push(request);
      if (request.type === "pointer.button" || request.type === "key.event") {
        const name = request.type === "key.event" ? request.key : request.button;
        if (request.action === "down") held.add(name);
        if (request.action === "up") held.delete(name);
      }
      const refusal = this.refuses.get(request.type);
      if (refusal) throw new Failure(refusal);
      if (request.type === "update.install" && !device.permissions.includes("update")) throw new Failure("forbidden");
      if (request.type === "watch" && request.topics.some((topic) => this.unreported.has(topic))) {
        throw new Failure("unavailable");
      }
      if (request.type === "watch") this.#watch(socket, send, request.topics, request.remote ?? "");
      const data = this.world.perform(request);
      this.changed();
      if (request.id == null) return null;
      return data ? { type: "result", id: request.id, data } : { type: "result", id: request.id };
    };

    let turn = Promise.resolve();
    let silence: NodeJS.Timeout | undefined;
    const listenOn = () => {
      clearTimeout(silence);
      if (held.size > 0) silence = setTimeout(() => socket.terminate(), this.patience);
    };
    let waiting = 0;
    const hear = (raw: unknown) => {
      const request = JSON.parse(String(raw)) as Request & { id?: number | null };
      const isInput = /^(pointer|key|text)\./.test(request.type);
      if (isInput && waiting >= this.places) {
        return send({ type: "error", id: request.id ?? undefined, code: "rate_limited", message: "too much input is waiting" });
      }
      if (isInput) waiting++;
      turn = turn.then(async () => {
        if (isInput) waiting--;
        if (this.ignores.has(request.type)) return;
        await this.hold;
        const work = this.delay + (request.type === "text.type" ? this.typing * request.text.length : 0);
        if (work) await new Promise((resolve) => setTimeout(resolve, work));
        try {
          const answer = await handle(request);
          if (answer) {
            if (this.powerDelay > 0 && (request.type === "power.get" || request.type === "power.schedule" || request.type === "brightness.set")) {
              setTimeout(() => socket.readyState === socket.OPEN && send(answer), this.powerDelay);
            } else {
              send(answer);
            }
          }
        } catch (error) {
          const code = error instanceof Failure ? error.code : "failed";
          send({ type: "error", id: request.id ?? undefined, code, message: String(error) });
          if (!device) socket.close();
        }
        listenOn();
      });
    };
    socket.on("message", (raw) => travel(() => hear(raw)));
    socket.on("close", () => {
      clearTimeout(silence);
      this.#sockets.delete(socket);
      this.#watching.delete(socket);
      // The page that was opened again may already have a picture of its own.
      if (!this.#sockets.size) this.world.computer.screen = null;
      this.world.heldAtEnd = [...held];
    });
  }
}
