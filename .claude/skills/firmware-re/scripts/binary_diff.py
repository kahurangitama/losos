#!/usr/bin/env python3
"""Read-only same-offset diff. Insertions shift offsets; no relocation inference."""
import argparse
import hashlib
import json
from pathlib import Path

BLOCK = 1 << 20

def nonnegative(s):
    n = int(s, 0)
    if n < 0:
        raise argparse.ArgumentTypeError("must be nonnegative")
    return n

def diff(a, b, limit=64):
    if limit < 0:
        raise ValueError("negative limit")
    ha, hb = hashlib.sha256(), hashlib.sha256()
    size_a = size_b = offset = changed = total_ranges = 0
    active = None
    ranges = []

    def emit(end):
        nonlocal active, total_ranges
        if active is not None:
            total_ranges += 1
            if len(ranges) < limit:
                ranges.append({"start": active, "end_exclusive": end, "length": end-active})
            active = None

    with open(a, "rb") as fa, open(b, "rb") as fb:
        while True:
            x, y = fa.read(BLOCK), fb.read(BLOCK)
            if not x and not y:
                break
            ha.update(x)
            hb.update(y)
            size_a += len(x)
            size_b += len(y)
            common = min(len(x), len(y))
            if len(x) == len(y) and x == y:
                emit(offset)
            else:
                for i, (u, v) in enumerate(zip(x, y)):
                    if u != v:
                        changed += 1
                        if active is None:
                            active = offset+i
                    elif active is not None:
                        emit(offset+i)
                if len(x) != len(y):
                    changed += abs(len(x)-len(y))
                    if active is None:
                        active = offset+common
            offset += max(len(x), len(y))
        emit(offset)
    return {"a": {"path": str(a), "size_bytes": size_a, "sha256": ha.hexdigest()},
            "b": {"path": str(b), "size_bytes": size_b, "sha256": hb.hexdigest()},
            "identical": changed == 0, "changed_bytes_same_offset": changed,
            "range_count": total_ranges, "reported_ranges": len(ranges),
            "omitted_ranges": total_ranges-len(ranges), "ranges": ranges,
            "note": "Half-open file-relative byte ranges; bytes beyond the shorter file count as changed."}

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("a", type=Path)
    p.add_argument("b", type=Path)
    p.add_argument("--limit", type=nonnegative, default=64)
    args = p.parse_args()
    try:
        print(json.dumps(diff(args.a, args.b, args.limit), indent=2))
    except (OSError, ValueError) as e:
        p.exit(2, f"{e}\n")

if __name__ == "__main__":
    main()
