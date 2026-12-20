"""Manual USB boot only. Run with UniFlash venv Python -B."""
import datetime
import json
import os
from pathlib import Path
import struct
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/debug"))
import e281
import loader

DIGEST = "b62ca474eb63cc555f942a92d90a66456a15104eda566fcb3239128e75c69053"


def page(dev, index):
    if dev.write(2, struct.pack("<cHc", b"R", index, b"!"), 2000) != 4:
        raise RuntimeError("short request")
    data = bytes(dev.read(0x83, 64, 3000))
    if index == 65535:
        if len(data) != 28 or data[:4] != b"ROM1":
            raise RuntimeError("unexpected reader")
        return struct.unpack("<6I", data[4:])
    if len(data) != 36 or data[:4] != struct.pack("<I", index):
        raise RuntimeError(f"unexpected page {index}")
    return data[4:]


def capture(dev):
    ctx = page(dev, 65535)
    print("SoC and boot context", [hex(x) for x in ctx], flush=True)
    if ctx[1] != 0x53433635 or ctx[0] >> 16 != 0x3632:
        raise RuntimeError("unexpected chip")
    scans = []
    for attempt in range(2):
        buf = bytearray()
        for i in range(88 * 32):
            buf.extend(page(dev, i))
            if i % 512 == 0:
                print(f"Pass {attempt+1}, offset {i*32:#x}", flush=True)
        scans.append(bytes(buf))
    if scans[0] != scans[1] or len(set(scans[0])) < 64:
        raise RuntimeError("inconsistent or empty IROM window")
    return ctx, scans[0]


def main():
    os.umask(0o077)
    out = ROOT / "build/bootrom"
    probe = (out / "read.bin").read_bytes()
    if loader.sha(probe) != DIGEST:
        raise RuntimeError("unreviewed reader")
    cmd, _ = loader.dependencies(e281.UF)
    if sys.argv[1:] == ["--disconnected"]:
        if e281.discover(loader.ROM) or e281.discover((0x1209, 1)):
            raise RuntimeError("disconnect handset first")
        print("Waiting for E281 BootROM", flush=True)
        return acquire(out, probe, cmd, None, None)
    console = e281.connect(5)
    port = e281.location(console.dev)
    if not port[1]:
        raise RuntimeError("missing USB path")
    print("Waiting for disconnect and manual BootROM on same port", flush=True)
    deadline = time.monotonic() + 120
    while e281.discover((console.dev.idVendor, console.dev.idProduct)):
        if time.monotonic() > deadline:
            raise RuntimeError("disconnect timeout")
        time.sleep(.1)
    acquire(out, probe, cmd, port, console.tag)


def acquire(out, probe, cmd, port, prior):
    dev = e281.discover(loader.ROM, 90)
    if dev is None or (port and e281.location(dev) != port):
        raise RuntimeError("missing handset on original port")
    print("Starting reviewed IRAM reader", flush=True)
    loader.Loader(dev, cmd, False).stage(0x40004000, probe)
    time.sleep(.5)
    ctx, data = capture(dev)
    if data[:256] == e281.STOCK.read_bytes()[:256]:
        raise RuntimeError("low alias contains NOR")
    now = datetime.datetime.now(datetime.timezone.utc)
    dest = out / now.strftime("%Y%m%dT%H%M%SZ")
    dest.mkdir(mode=0o700)
    loader.save(dest / "irom.bin", data)
    meta = dict(utc=now.isoformat(), context=list(map(hex, ctx)), passes=2,
                size=len(data), sha256=loader.sha(data), reader=DIGEST, prior=prior)
    (dest / "capture.json").write_text(json.dumps(meta, indent=2) + "\n")


if __name__ == "__main__":
    main()
