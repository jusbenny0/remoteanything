import type { MessageOf } from "../protocol/messages.ts";
import { PROTOCOL } from "../protocol/messages.ts";
import * as handshake from "../protocol/handshake.ts";
import type { Bytes, DeviceKey } from "../protocol/handshake.ts";
import type { Connection } from "./connection.ts";

/** What the QR code on the computer says. */
export interface Invitation {
  fingerprint: Bytes;
  secret: Bytes;
}

/** Reads `#pair?v=1&fp=…&s=…`; anything else is `null`. */
export function parseInvitation(fragment: string): Invitation | null {
  const [route, query] = fragment.replace(/^#/, "").split("?", 2);
  const fields = new URLSearchParams(query);
  if (route !== "pair" || fields.get("v") !== "1") return null;
  try {
    return {
      fingerprint: handshake.decode(fields.get("fp") ?? "", 32),
      secret: handshake.decode(fields.get("s") ?? "", 16),
    };
  } catch {
    return null;
  }
}

/** The computer waits two minutes for the person. */
const DECISION = 150_000;

/** The agent does not tell pages its fingerprint yet, so digits cannot work. */
export class TooOld extends Error {}

/**
 * Pairs over a fresh connection, by QR code or, without an invitation, by six
 * digits that the person types on the computer. `pending` is called when the
 * computer is asking them, with the digits to type or to compare. Returns the
 * fingerprint once they agreed.
 */
export async function pair(
  connection: Connection,
  key: DeviceKey,
  deviceName: string,
  invitation: Invitation | null,
  pending: (code: string) => void,
): Promise<Bytes> {
  if (!invitation && !connection.hello.fingerprint) throw new TooOld();
  const fingerprint = invitation?.fingerprint ?? handshake.decode(connection.hello.fingerprint!, 32);
  const clientNonce = handshake.random(32);
  connection.tell({
    type: "pair.request",
    protocol: PROTOCOL,
    method: invitation ? "qr" : "pin",
    device_name: deviceName,
    device_key: handshake.encode(key.publicKey),
    commitment: handshake.encode(handshake.commitment(clientNonce)),
  });
  const challenge = await connection.expect("pair.challenge");
  const transcript = handshake.transcript({
    fingerprint,
    deviceKey: key.publicKey,
    deviceName,
    clientNonce,
    serverNonce: handshake.decode(challenge.nonce, 32),
  });
  connection.tell({
    type: "pair.reveal",
    nonce: handshake.encode(clientNonce),
    signature: handshake.encode(await key.sign(transcript)),
    ...(invitation && { proof: handshake.encode(handshake.proof(invitation.secret, transcript)) }),
  });
  await connection.expect("pair.pending");
  pending(handshake.code(transcript));
  await connection.expect("pair.done", DECISION);
  return fingerprint;
}

export async function authenticate(
  connection: Connection,
  key: DeviceKey,
  fingerprint: Bytes,
): Promise<MessageOf<"auth.ok">> {
  const nonce = handshake.decode(connection.hello.nonce, 32);
  connection.tell({
    type: "auth",
    protocol: PROTOCOL,
    device_id: key.id,
    signature: handshake.encode(await key.sign(handshake.authMessage(fingerprint, nonce, key.id))),
  });
  return connection.expect("auth.ok");
}
