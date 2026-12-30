import type { Envelope1, ErrorCode, Reply, ServerMessage } from "./schema.ts";

export type * from "./schema.ts";

export const PROTOCOL = 1;

export type Request = Envelope1;
export type RequestType = Request["type"];
export type RequestOf<T extends RequestType> = Extract<Request, { type: T }>;
export type MessageOf<T extends ServerMessage["type"]> = Extract<ServerMessage, { type: T }>;

/** `fingerprint` is for pages, which cannot see the certificate. Agents before `docs/WEB.md` lack it. */
export type Hello = MessageOf<"hello"> & { fingerprint?: string };

/** `{players: Player[]} | {volume: Volume} | …` seen as one object. */
type AllReplies = Exclude<Reply, string> extends infer R
  ? { [K in R extends unknown ? keyof R : never]: R extends Record<K, infer V> ? V : never }
  : never;
export type ReplyKey = keyof AllReplies;
export type ReplyOf<K extends ReplyKey> = AllReplies[K];

/** The computer answered with an error. */
export class Refused extends Error {
  readonly code: ErrorCode;

  constructor(code: ErrorCode, message: string) {
    super(message);
    this.name = "Refused";
    this.code = code;
  }
}
