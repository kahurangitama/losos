#!/usr/bin/env python3
"""Read-only binary inventory; signature hits are candidates, not identification."""
import argparse
import collections
import hashlib
import json
import math
from pathlib import Path

BLOCK = 1 << 20
SIGNATURES = {
    "elf": b"\x7fELF",
    "png": b"\x89PNG\r\n\x1a\n",
    "jpeg_soi": b"\xff\xd8\xff",
    "gzip": b"\x1f\x8b\x08",
    "zip_local": b"PK\x03\x04",
    "id3_marker": b"ID3",
    "riff_marker": b"RIFF",
    "bmp_marker": b"BM",
}

def nonnegative(s):
    n = int(s, 0)
    if n < 0:
        raise argparse.ArgumentTypeError("must be nonnegative")
    return n

def inspect(path, sample=64, limit=16):
    digest = hashlib.sha256()
    hist = collections.Counter()
    hits = {name: {"count": 0, "offsets": []} for name in SIGNATURES}
    carry = b""
    max_carry = max(map(len, SIGNATURES.values())) - 1
    total = 0
    head, tail = b"", b""
    with open(path, "rb") as f:
        while True:
            block = f.read(BLOCK)
            if not block:
                break
            digest.update(block)
            hist.update(block)
            head += block[:max(0, sample - len(head))]
            tail = (tail + block)[-sample:] if sample else b""
            window = carry + block
            start = total - len(carry)
            for name, magic in SIGNATURES.items():
                i = max(0, len(carry) - len(magic) + 1)
                while True:
                    i = window.find(magic, i)
                    if i < 0:
                        break
                    hits[name]["count"] += 1
                    if len(hits[name]["offsets"]) < limit:
                        hits[name]["offsets"].append(start + i)
                    i += 1
            total += len(block)
            carry = window[-max_carry:]
    entropy = -sum((n/total)*math.log2(n/total) for n in hist.values()) if total else 0.0
    return {
        "path": str(path), "size_bytes": total, "sha256": digest.hexdigest(),
        "entropy_bits_per_byte": round(entropy, 6),
        "zero_bytes": hist[0], "ff_bytes": hist[255],
        "head_hex": head.hex(" "), "tail_hex": tail.hex(" "),
        "byte_histogram": {f"{i:02x}": hist[i] for i in range(256)},
        "signature_candidates": {k: v for k, v in hits.items() if v["count"]},
        "note": "Candidates only; validate format, bounds, and structure independently. Offsets are file-relative bytes.",
    }

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("file", type=Path)
    p.add_argument("--sample", type=nonnegative, default=64, help="head/tail sample length in bytes (max 4096)")
    p.add_argument("--limit", type=nonnegative, default=16, help="maximum reported offsets per signature")
    a = p.parse_args()
    if a.sample > 4096:
        p.error("--sample must be at most 4096")
    try:
        print(json.dumps(inspect(a.file, a.sample, a.limit), indent=2))
    except OSError as e:
        p.exit(2, f"{e}\n")

if __name__ == "__main__":
    main()
