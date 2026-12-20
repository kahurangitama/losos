#!/usr/bin/env python3
"""Camera records (os/platform/sc6531/src/camrec.rs, docs/CAMERA.md E-013).

  camrec.py show RECORD               header and sensor registers
  camrec.py diff STOCK OURS           registers that differ, header side by side

RECORD is a snap.json from `tools/e281 run snap` (our Camera frame) or a 4 MiB flash image whose sector 0x3a7000
holds the camhook record (e.g. debug-backups/<id>/before.bin read before restoring our OS).
"""
import json
import struct
import sys

MAGIC = b"CAM1"
FLASH_AT = 0x3a7000
HEADER = ("magic", "source", "dcam_status_or", "intc1_raw_or", "y_sum_start", "y_sum_end", "sensor_changed", "y_addr")
RANGES = ((0x8b000000, 208), (0x8c000000, 128), (0x20500000, 96), (0x8d200000, 48),
          (0x8a000000, 160), (0x82001400, 64), (0x20200000, 80), (0x80001000, 8))
REG_WORDS = sum(n for _, n in RANGES)
SENSOR_WORDS = 64
WORDS = len(HEADER) + REG_WORDS + SENSOR_WORDS
HEADER_ADDR, SENSOR_ADDR = 0xca000000, 0xc5000000


def address(i):
    if i < len(HEADER):
        return HEADER_ADDR + i * 4
    rest = i - len(HEADER)
    for base, n in RANGES:
        if rest < n:
            return base + rest * 4
        rest -= n
    return SENSOR_ADDR + rest * 4


def load(path):
    """Return {address: value} for a record file."""
    data = open(path, "rb").read()
    if data[:1] == b"{":
        return {int(k, 16): v for k, v in json.loads(data).items()}
    if len(data) != 4 << 20:
        raise SystemExit(f"{path}: neither snap.json nor a 4 MiB flash image")
    rec = data[FLASH_AT:FLASH_AT + WORDS * 4]
    if rec[:4] != MAGIC:
        raise SystemExit(f"{path}: no camera record at {FLASH_AT:#x} (hook did not run or the sector was not read)")
    return {address(i): v for i, v in enumerate(struct.unpack(f"<{WORDS}I", rec))}


def header(r):
    return {name: r.get(HEADER_ADDR + i * 4) for i, name in enumerate(HEADER)}


def sensor(r):
    out = bytearray()
    for k in range(SENSOR_WORDS):
        out += struct.pack("<I", r.get(SENSOR_ADDR + k * 4, 0))
    return bytes(out)


def show(path):
    r = load(path)
    for k, v in header(r).items():
        print(f"{k:16} {v:#010x}" if v is not None else f"{k:16} -")
    s = sensor(r)
    for row in range(0, 256, 16):
        print(f"sensor {row:02x}: " + " ".join(f"{b:02x}" for b in s[row:row + 16]))


def diff(stock_path, ours_path):
    a, b = load(stock_path), load(ours_path)
    print(f"{'header':16} {'stock':>10} {'ours':>10}")
    ha, hb = header(a), header(b)
    for k in HEADER:
        print(f"{k:16} {ha[k] or 0:#010x} {hb[k] or 0:#010x}")
    n = 0
    for base, words in RANGES:
        for w in range(words):
            addr = base + w * 4
            if addr in a and addr in b and a[addr] != b[addr]:
                print(f"{addr:#010x} stock {a[addr]:08x} ours {b[addr]:08x} diff {a[addr] ^ b[addr]:08x}")
                n += 1
    sa, sb = sensor(a), sensor(b)
    sd = [i for i in range(256) if sa[i] != sb[i]]
    print(f"{n} register words differ; {len(sd)} sensor registers differ")
    for i in sd:
        print(f"sensor {i:02x} stock {sa[i]:02x} ours {sb[i]:02x}")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "show":
        show(sys.argv[2])
    elif len(sys.argv) == 4 and sys.argv[1] == "diff":
        diff(sys.argv[2], sys.argv[3])
    else:
        raise SystemExit(__doc__)
