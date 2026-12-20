"""Compare a Camera frame snapshot (tools/e281 run snap) with the stock last-written register values.

Usage: camera_snapdiff.py build/debug/<id>/snap.json TRACE_DIR, where TRACE_DIR holds full-*.txt emulator write traces
(see docs/CAMERA.md E-012). Set/clear shadows (+0x1000/+0x2000 for 0x8b00xxxx and 0x2050xxxx) count as known bits."""
import json, re, sys, glob
snap = {int(k,16): v for k, v in json.load(open(sys.argv[1])).items()}
known = {}  # addr -> [mask, val, last_pc, last_t]
pat = re.compile(r"\[W(\d) ([0-9a-f]{8}) <- ([0-9a-f]{8}) pc=([0-9a-f]+) t=(\d+)us\]")
for f in sorted(glob.glob(sys.argv[2] + "/full-*.txt")):
    for line in open(f):
        m = pat.match(line)
        if not m: continue
        size, a, v, pc, t = int(m[1]), int(m[2],16), int(m[3],16), m[4], int(m[5])
        base, kind = a, "w"
        if (a >> 12) in (0x8b001, 0x20501): base, kind = a - 0x1000, "s"
        elif (a >> 12) in (0x8b002, 0x20502): base, kind = a - 0x2000, "c"
        full = 0xffffffff if size == 4 else ((1 << (8*size)) - 1) << (8*(a & 3))
        k = known.setdefault(base, [0, 0, pc, t])
        if kind == "w": k[0] |= full; k[1] = (k[1] & ~full) | (v & full)
        elif kind == "s": k[0] |= v; k[1] |= v
        else: k[0] |= v; k[1] &= ~v
        k[2], k[3] = pc, t
rows = []
for a, (mask, val, pc, t) in sorted(known.items()):
    if a not in snap: continue
    ours = snap[a]
    if (ours ^ val) & mask:
        rows.append((a, val & mask, ours & mask, mask, pc, t))
print(f"stock-written registers in snapshot: {sum(1 for a in known if a in snap)}, differing: {len(rows)}")
for a, s, o, m, pc, t in rows:
    print(f"0x{a:08x} stock {s:08x} ours {o:08x} mask {m:08x} diff {s^o:08x}  last pc={pc} t={t/1e6:.3f}s")
