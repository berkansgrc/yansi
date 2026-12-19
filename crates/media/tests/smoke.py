"""Send a generated H264/AAC or WFD-style LPCM transport stream to the actual player."""
import argparse
import pathlib
import re
import socket
import struct
import subprocess
import tempfile
import time


def crc32(data):
    crc = 0xffffffff
    for byte in data:
        crc ^= byte << 24
        for _ in range(8):
            crc = ((crc << 1) ^ (0x04c11db7 if crc & 0x80000000 else 0)) & 0xffffffff
    return crc


def length12(data, offset):
    return ((data[offset] & 15) << 8) | data[offset + 1]


def write_length(data, offset, length):
    data[offset] = (data[offset] & 0xf0) | (length >> 8)
    data[offset + 1] = length & 255


def wfd_fixture(data):
    """Convert FFmpeg's M2TS stereo 48 kHz LPCM headers into WFD equivalents."""
    assert len(data) % 192 == 0
    result = bytearray()
    pmt_count = pes_count = 0
    for off in range(0, len(data), 192):
        packet = bytearray(data[off + 4:off + 192])
        assert packet[0] == 0x47
        pid = ((packet[1] & 31) << 8) | packet[2]
        if packet[1] & 0x40:
            payload = 4 if ((packet[3] >> 4) & 3) == 1 else 5 + packet[4]
            if pid == 0x100:
                start = payload + 1 + packet[payload]
                section = bytearray(packet[start:start + 3 + length12(packet, start + 1) - 4])
                assert section[0] == 2
                desc_end = 12 + length12(section, 10)
                descriptor = section[12:desc_end]
                idx = descriptor.find(b"\x05\x04HDMV")
                assert idx >= 0
                del descriptor[idx:idx + 6]
                streams = bytearray()
                pos = desc_end
                while pos < len(section):
                    length = length12(section, pos + 3)
                    entry = section[pos:pos + 5 + length]
                    if entry[0] == 0x80:
                        entry[0] = 0x83
                        entry = entry[:5] + b"\x83\x02\x00\x00"
                        write_length(entry, 3, 4)
                    streams.extend(entry)
                    pos += length + 5
                replacement = section[:12] + descriptor + streams
                write_length(replacement, 10, len(descriptor))
                write_length(replacement, 1, len(replacement) + 4 - 3)
                replacement.extend(crc32(replacement).to_bytes(4, "big"))
                packet[start:] = replacement + b"\xff" * (188 - start - len(replacement))
                pmt_count += 1
            elif pid == 0x1100:
                assert packet[payload:payload + 4] == b"\x00\x00\x01\xbd"
                header = payload + 9 + packet[payload + 8]
                assert packet[header + 2:header + 4] == b"\x31\x40"
                packet[header:header + 4] = b"\xa0\x06\x00\x11"
                pes_count += 1
        result.extend(packet)
    assert pmt_count > 0 and pes_count > 0
    return bytes(result)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("player")
    parser.add_argument("input")
    parser.add_argument("--wfd-lpcm", action="store_true")
    parser.add_argument("--duration", type=float, default=2.0)
    parser.add_argument("--real-sinks", action="store_true",
                        help="use a configured virtual or real desktop/audio session")
    args = parser.parse_args()
    data = pathlib.Path(args.input).read_bytes()
    if args.wfd_lpcm:
        data = wfd_fixture(data)
    assert len(data) % 188 == 0
    with tempfile.TemporaryDirectory(prefix="pardus-media-smoke-") as temp:
        path = str(pathlib.Path(temp) / "media.sock")
        cmd = [args.player, "--socket", path]
        if not args.real_sinks:
            cmd.append("--headless")
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True)
        try:
            deadline = time.monotonic() + 10
            while not pathlib.Path(path).is_socket():
                if proc.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError("player did not open its socket")
                time.sleep(0.02)
            with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as sender:
                sender.connect(path)
                sender.settimeout(3)
                time.sleep(0.2)
                chunks = [data[i:i + 1316] for i in range(0, len(data), 1316)]
                start = time.monotonic()
                for i, chunk in enumerate(chunks):
                    offset = args.duration * i / len(chunks)
                    time.sleep(max(0, start + offset - time.monotonic()))
                    sender.send(struct.pack("!BBHII", 0x80, 33, i & 0xffff, int(offset * 90000), 1234) + chunk)
                time.sleep(0.5)
                sender.send(b"\x00")
            output, _ = proc.communicate(timeout=10)
            print(output, end="")
            match = re.search(r"çözülen video tamponu (\d+), ses tamponu (\d+)", output)
            if proc.returncode or not match or min(map(int, match.groups())) < 10:
                raise RuntimeError("expected both decoded video and audio buffers")
        except BaseException:
            if proc.poll() is None:
                proc.terminate()
            output, _ = proc.communicate(timeout=10)
            print(output, end="")
            raise
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.communicate(timeout=10)


if __name__ == "__main__":
    main()
