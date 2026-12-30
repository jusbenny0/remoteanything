import type { Bytes } from "../protocol/handshake.ts";
import { DeviceKey, decode, encode } from "../protocol/handshake.ts";

/** The computer that serves this page, once this browser is paired with it. */
export interface Computer {
  name: string;
  fingerprint: Bytes;
  key: DeviceKey;
}

const COMPUTER = "computer";

/** Reads a JSON value; anything missing or damaged is `null`. */
export function read<T>(name: string): T | null {
  try {
    return JSON.parse(localStorage.getItem(name) ?? "null") as T | null;
  } catch {
    return null;
  }
}

export function write(name: string, value: unknown): void {
  try {
    if (value === null) localStorage.removeItem(name);
    else localStorage.setItem(name, JSON.stringify(value));
  } catch {
    // Private windows may refuse to store. The app works until it is closed.
  }
}

export function loadComputer(): Computer | null {
  const saved = read<{ name: string; fingerprint: string; seed: string }>(COMPUTER);
  if (!saved) return null;
  try {
    return {
      name: saved.name,
      fingerprint: decode(saved.fingerprint, 32),
      key: new DeviceKey(decode(saved.seed, 32)),
    };
  } catch {
    return null;
  }
}

export function saveComputer(computer: Computer | null): void {
  write(
    COMPUTER,
    computer && {
      name: computer.name,
      fingerprint: encode(computer.fingerprint),
      seed: encode(computer.key.seed),
    },
  );
}
