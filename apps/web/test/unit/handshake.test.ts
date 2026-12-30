/** The test vectors at the end of `docs/PROTOCOL.md`. */
import assert from "node:assert/strict";
import { test } from "node:test";
import { bytesToHex } from "@noble/hashes/utils.js";
import * as handshake from "../../src/protocol/handshake.ts";

const bytes = (value: number, length = 32) => new Uint8Array(length).fill(value);
const pairing = {
  fingerprint: bytes(1),
  deviceKey: bytes(2),
  deviceName: "Pixel",
  clientNonce: bytes(3),
  serverNonce: bytes(4),
};

test("the results match the documented vectors", () => {
  const transcript = handshake.transcript(pairing);
  const id = handshake.deviceId(pairing.deviceKey);
  assert.equal(id, "2191ffc9c7ebbe77897f3abbb0740919");
  assert.equal(
    bytesToHex(handshake.commitment(pairing.clientNonce)),
    "bfb931084f90c4f7629aa5488e591039c09d4bc5d4719c42a1850114697eff22",
  );
  assert.equal(bytesToHex(transcript), "bb77e27b945c01932a98610a517b625e7e6a8c7562dd4bc15d543a5243fcbf96");
  assert.equal(handshake.code(transcript), "214711");
  assert.equal(
    bytesToHex(handshake.proof(bytes(5, 16), transcript)),
    "3662aeb40053f7784046888f0ff2d1fa9d93c4680ca6f256b53b7be9ecb92538",
  );
  assert.equal(
    bytesToHex(handshake.authMessage(pairing.fingerprint, pairing.serverNonce, id)),
    "c7437620c45a821fd40c5f1c385d238937bd4647335114b99474343d952c418f",
  );
});

test("base64url survives a round trip and refuses anything else", () => {
  const value = handshake.random(32);
  assert.deepEqual(handshake.decode(handshake.encode(value), 32), value);
  assert.throws(() => handshake.decode(handshake.encode(value), 16));
  assert.throws(() => handshake.decode("a+b=", 2));
});

test("the browser's own Ed25519 and the bundled one agree", async () => {
  const message = handshake.random(32);
  for (const key of [await handshake.DeviceKey.create(), handshake.DeviceKey.createWithoutBrowser()]) {
    assert.ok(handshake.verify(await key.sign(message), message, key.publicKey));
  }
  assert.ok((await handshake.DeviceKey.create()).privateKey instanceof CryptoKey);
});
