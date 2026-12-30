#!/usr/bin/env python3
"""A pretended light of the Tuya kind, to check the agent against somebody else's
reading of the protocol: every message is packed and unpacked by tinytuya.

    bulb.py VERSION KEY

Prints the port it listens on, on loopback only, then every change it was asked
for as one line of JSON.
"""
import hashlib
import hmac
import json
import os
import socket
import sys

from tinytuya.core import command_types as CT
from tinytuya.core import header as H
from tinytuya.core.crypto_helper import AESCipher
from tinytuya.core.message_helper import TuyaMessage, pack_message, parse_header, unpack_message

version, real_key = sys.argv[1], sys.argv[2].encode()
points = {"20": False, "21": "white", "22": 1000, "23": 0, "24": "000003e803e8", "26": 0}
head = version.encode() + 12 * b"\0"
new = version == "3.5"


def serve(peer):
    key, theirs, ours = real_key, b"", b""

    def send(command, text, number=1):
        with_head = command == CT.STATUS and text
        code = b"\0\0\0\0"
        if new:
            text = code + (head if with_head else b"") + text
            message = TuyaMessage(number, command, None, text, 0, True, H.PREFIX_6699_VALUE, os.urandom(12))
            peer.sendall(pack_message(message, hmac_key=key))
            return
        if version == "3.4":
            text = (head if with_head else b"") + text
        text = AESCipher(key).encrypt(text, False) if text or version == "3.4" else b""
        if version == "3.3" and with_head:
            text = head + text
        message = TuyaMessage(number, command, 0, code + text, 0, True, H.PREFIX_55AA_VALUE, None)
        peer.sendall(pack_message(message, hmac_key=None if version == "3.3" else key))

    def exactly(length):
        data = b""
        while len(data) < length:
            part = peer.recv(length - len(data))
            if not part:
                raise ConnectionError
            data += part
        return data

    while True:
        start = exactly(18 if new else 16)
        header = parse_header(start)
        data = start + exactly(header.total_length - len(start))
        message = unpack_message(data, hmac_key=None if version == "3.3" else key, header=header, no_retcode=True)
        if not message.crc_good:
            raise ConnectionError
        text = message.payload
        if version == "3.3" and text.startswith(b"3.3"):
            text = text[15:]
        if not new:
            text = AESCipher(key).decrypt(text, False, decode_text=False)
        if text.startswith(version.encode()):
            text = text[15:]
        if message.cmd == CT.SESS_KEY_NEG_START:
            theirs, ours = text, os.urandom(16)
            proof = hmac.new(key, theirs, hashlib.sha256).digest()
            send(CT.SESS_KEY_NEG_RESP, ours + proof)
        elif message.cmd == CT.SESS_KEY_NEG_FINISH:
            if text != hmac.new(key, ours, hashlib.sha256).digest():
                raise ConnectionError
            mixed = bytes(a ^ b for a, b in zip(theirs, ours))
            if new:
                key = AESCipher(key).encrypt(mixed, False, pad=False, iv=theirs[:12])[12:28]
            else:
                key = AESCipher(key).encrypt(mixed, False, pad=False)
        elif message.cmd in (CT.DP_QUERY, CT.DP_QUERY_NEW):
            # A value that changed by itself comes in between.
            send(CT.STATUS, json.dumps({"dps": {"26": 0}}).encode(), 0)
            send(message.cmd, json.dumps({"dps": points}).encode(), message.seqno)
        elif message.cmd in (CT.CONTROL, CT.CONTROL_NEW):
            asked = json.loads(text)
            change = asked["dps"] if version == "3.3" else asked["data"]["dps"]
            points.update(change)
            print(json.dumps(change), flush=True)
            send(message.cmd, b"", message.seqno)
            send(CT.STATUS, json.dumps({"dps": change}).encode(), 0)


listener = socket.create_server(("127.0.0.1", 0), backlog=1)
print(listener.getsockname()[1], flush=True)
while True:
    connection = listener.accept()[0]
    try:
        serve(connection)
    except (ConnectionError, ValueError):
        pass
    connection.close()
