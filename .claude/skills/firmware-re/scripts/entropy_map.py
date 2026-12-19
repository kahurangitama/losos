#!/usr/bin/env python3
"""Calculate Shannon entropy for bounded overlapping or nonoverlapping file windows."""
import argparse
import collections
import json
import math
import os
from pathlib import Path

def positive(s):
    n = int(s, 0)
    if n <= 0:
        raise argparse.ArgumentTypeError("must be positive")
    return n

def nonnegative(s):
    n = int(s, 0)
    if n < 0:
        raise argparse.ArgumentTypeError("must be nonnegative")
    return n

def window_map(path, window=4096, step=4096, start=0, limit=128):
    if window <= 0 or step <= 0 or start < 0 or limit < 0:
        raise ValueError("invalid window, step, start or limit")
    rows = []
    with open(path, "rb") as f:
        size = os.fstat(f.fileno()).st_size
        if start > size:
            raise ValueError("start exceeds file size")
        total = (size-start+step-1)//step
        for i in range(min(total, limit)):
            off = start + i*step
            f.seek(off)
            b = f.read(min(window, size-off))
            if not b:
                raise ValueError("file unexpectedly truncated during scan")
            hist = collections.Counter(b)
            entropy = -sum((n/len(b))*math.log2(n/len(b)) for n in hist.values())
            rows.append({"offset": off, "end_exclusive": off+len(b),
                         "length": len(b), "partial": len(b)<window,
                         "entropy_bits_per_byte": round(entropy, 6),
                         "zero_fraction": round(hist[0]/len(b), 6),
                         "ff_fraction": round(hist[255]/len(b), 6)})
    return {"path": str(path), "size_bytes": size, "start": start, "window": window,
            "step": step, "total_windows": total, "reported_windows": len(rows),
            "omitted_windows": total-len(rows), "windows": rows,
            "note": "High entropy alone does not establish compression or encryption. Overlap may produce multiple partial windows."}

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("file", type=Path)
    p.add_argument("--window", type=positive, default=4096)
    p.add_argument("--step", type=positive, default=None, help="default: window length")
    p.add_argument("--start", type=nonnegative, default=0)
    p.add_argument("--limit", type=nonnegative, default=128, help="maximum windows to compute/report")
    a = p.parse_args()
    if a.window > 64*1024*1024:
        p.error("--window must be at most 64 MiB")
    try:
        print(json.dumps(window_map(a.file, a.window, a.step or a.window, a.start, a.limit), indent=2))
    except (OSError, ValueError) as e:
        p.exit(2, f"{e}\n")

if __name__ == "__main__":
    main()
