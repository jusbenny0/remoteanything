/**
 * Pairing and authentication maths, see `docs/PROTOCOL.md`.
 *
 * In plain JavaScript on purpose: `crypto.subtle` does not exist on a page that
 * the browser does not consider secure, `crypto.getRandomValues` always does.
 */
import { ed25519 } from "@noble/curves/ed25519.js";
import { hmac } from "@noble/hashes/hmac.js";
import { sha256 } from "@noble/hashes/sha2.js";
import { bytesToHex, concatBytes, utf8ToBytes } from "@noble/hashes/utils.js";

export type Bytes = Uint8Array;

export const random = (length: number): Bytes => crypto.getRandomValues(new Uint8Array(length));

/** base64url without padding. */
export function encode(bytes: Bytes): string {
  return btoa(String.fromCharCode(...bytes))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replaceAll("=", "");
}

export function decode(text: string, length: number): Bytes {
  if (!/^[\w-]*$/.test(text)) throw new Error("not base64url");
  const bytes = Uint8Array.from(atob(text.replaceAll("-", "+").replaceAll("_", "/")), (c) => c.charCodeAt(0));
  if (bytes.length !== length) throw new Error(`expected ${length} bytes, got ${bytes.length}`);
  return bytes;
}

/** SHA-256 over the label and all fields, each preceded by its length. */
export function hash(label: string, ...fields: Bytes[]): Bytes {
  const parts = [utf8ToBytes(label), ...fields].flatMap((field) => {
    const length = new Uint8Array(4);
    new DataView(length.buffer).setUint32(0, field.length);
    return [length, field];
  });
  return sha256(concatBytes(...parts));
}

export const commitment = (nonce: Bytes): Bytes => hash("remoteanything/1 commit", nonce);

export const deviceId = (deviceKey: Bytes): string =>
  bytesToHex(hash("remoteanything/1 device", deviceKey).slice(0, 16));

export interface Pairing {
  fingerprint: Bytes;
  deviceKey: Bytes;
  deviceName: string;
  clientNonce: Bytes;
  serverNonce: Bytes;
}

export const transcript = (p: Pairing): Bytes =>
  hash(
    "remoteanything/1 pair",
    p.fingerprint,
    p.deviceKey,
    utf8ToBytes(p.deviceName),
    p.clientNonce,
    p.serverNonce,
  );

/** The six digits the person compares. */
export function code(transcript: Bytes): string {
  const digest = hash("remoteanything/1 code", transcript);
  const number = new DataView(digest.buffer, digest.byteOffset).getBigUint64(0);
  return String(number % 1_000_000n).padStart(6, "0");
}

export const proof = (secret: Bytes, transcript: Bytes): Bytes => hmac(sha256, secret, transcript);

export const authMessage = (fingerprint: Bytes, serverNonce: Bytes, id: string): Bytes =>
  hash("remoteanything/1 auth", fingerprint, serverNonce, utf8ToBytes(id));

/** The key pair that stands for this browser on one computer. */
export class DeviceKey {
  readonly seed: Bytes;
  readonly publicKey: Bytes;
  readonly id: string;

  constructor(seed: Bytes = random(32)) {
    this.seed = seed;
    this.publicKey = ed25519.getPublicKey(seed);
    this.id = deviceId(this.publicKey);
  }

  sign(message: Bytes): Bytes {
    return ed25519.sign(message, this.seed);
  }
}

export const verify = (signature: Bytes, message: Bytes, publicKey: Bytes): boolean =>
  ed25519.verify(signature, message, publicKey);
