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

/**
 * Pairs over a fresh connection by the secret from the QR code. Returns once the
 * person at the computer agreed; `pending` is called when they are being asked.
 */
export async function pair(
  connection: Connection,
  key: DeviceKey,
  deviceName: string,
  { fingerprint, secret }: Invitation,
  pending: () => void,
): Promise<void> {
  const clientNonce = handshake.random(32);
  connection.tell({
    type: "pair.request",
    protocol: PROTOCOL,
    method: "qr",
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
    signature: handshake.encode(key.sign(transcript)),
    proof: handshake.encode(handshake.proof(secret, transcript)),
  });
  await connection.expect("pair.pending");
  pending();
  await connection.expect("pair.done");
}

export function authenticate(
  connection: Connection,
  key: DeviceKey,
  fingerprint: Bytes,
): Promise<MessageOf<"auth.ok">> {
  const nonce = handshake.decode(connection.hello.nonce, 32);
  connection.tell({
    type: "auth",
    protocol: PROTOCOL,
    device_id: key.id,
    signature: handshake.encode(key.sign(handshake.authMessage(fingerprint, nonce, key.id))),
  });
  return connection.expect("auth.ok");
}
