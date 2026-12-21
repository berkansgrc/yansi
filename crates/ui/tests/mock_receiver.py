#!/usr/bin/python3
"""Synthetic root-side peer for an isolated GTK integration test.

This program never configures a radio or system settings. The test runner
may execute it via a narrowly scoped Polkit rule inside a disposable container.
"""
import argparse
import json
import pathlib
import socket
import struct
import time

parser = argparse.ArgumentParser()
parser.add_argument("--interface")
parser.add_argument("--name")
parser.add_argument("--media-socket", required=True)
parser.add_argument("--ui-socket", required=True)
args = parser.parse_args()

peer = "00:11:22:33:44:55"
with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as control:
    control.connect(args.ui_socket)
    control.settimeout(35)
    reader = control.makefile("rb")
    def emit(event, **fields):
        control.sendall((json.dumps({"event": event, **fields}) + "\n").encode())
    emit("starting")
    emit("ready", name=args.name)
    time.sleep(1)
    emit("request", peer=peer, name="Sentetik Android kaynağı")
    decision = json.loads(reader.readline())
    if decision != {"command": "accept", "peer": peer}:
        emit("stopped")
    else:
        emit("pairing")
        emit("group_ready")
        emit("ip_ready")
        with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as media:
            media.connect(args.media_socket)
            emit("receiving")
            fixture = pathlib.Path("/workspace/target/media-smoke/aac.ts").read_bytes()
            chunks = [fixture[i:i+1316] for i in range(0, len(fixture), 1316)]
            start = time.monotonic()
            for i, chunk in enumerate(chunks):
                offset = 3 * i / len(chunks)
                time.sleep(max(0, start + offset - time.monotonic()))
                media.send(struct.pack("!BBHII", 0x80, 33, i & 0xffff, int(offset*90000), 1234) + chunk)
            control.settimeout(20)
            command = json.loads(reader.readline())
            assert command == {"command": "stop"}, command
            media.send(b"\x00")
            emit("stopped")
