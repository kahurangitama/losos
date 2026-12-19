#!/usr/bin/env python3
"""Pack the icons of the OS's own launcher tiles (Phone, Contacts, Messages, Settings) into raw files the shell embeds.

Usage: tools/icons_to_bin.py <icon-pack-dir> [outdir]    (default outdir os/shell/assets/icons)

Same layout as the icons of a .sexy (docs/SEXY.md): side*side RGB565 little-endian, then side*side alpha bytes.
Only 32, 48 and 64 are embedded (flash is tight); the 128 px tile is made from the 64 px one at run time.
Standard library only.
"""
import os, struct, sys, zlib

TILES = {"phone": "call_log", "contacts": "contacts", "messages": "messages", "settings": "settings"}
SIDES = (32, 48, 64)


def read_rgba(path):
    d = open(path, "rb").read()
    assert d[:8] == b"\x89PNG\r\n\x1a\n", path
    p, idat = 8, b""
    while p < len(d):
        n, t = struct.unpack(">I4s", d[p:p + 8])
        c = d[p + 8:p + 8 + n]
        p += 12 + n
        if t == b"IHDR":
            w, h, depth, ct = struct.unpack(">IIBB", c[:10])
            assert depth == 8 and ct == 6, f"{path}: need 8-bit RGBA"
        elif t == b"IDAT":
            idat += c
    raw, st, prev, q, rows = zlib.decompress(idat), w * 4, bytearray(w * 4), 0, []
    for _ in range(h):
        ft = raw[q]; q += 1
        l = bytearray(raw[q:q + st]); q += st
        for i in range(st):
            a = l[i - 4] if i >= 4 else 0
            b = prev[i]
            c2 = prev[i - 4] if i >= 4 else 0
            if ft == 1: l[i] = (l[i] + a) & 255
            elif ft == 2: l[i] = (l[i] + b) & 255
            elif ft == 3: l[i] = (l[i] + (a + b) // 2) & 255
            elif ft == 4:
                pa, pb, pc = abs(b - c2), abs(a - c2), abs(a + b - 2 * c2)
                l[i] = (l[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c2)) & 255
        rows.append(l)
        prev = l
    return w, h, rows


def pack(path):
    w, h, rows = read_rgba(path)
    rgb, alpha = bytearray(), bytearray()
    for r in rows:
        for x in range(w):
            R, G, B, A = r[x * 4:x * 4 + 4]
            c = 0 if A == 0 else ((R & 0xF8) << 8) | ((G & 0xFC) << 3) | (B >> 3)
            rgb += struct.pack("<H", c)
            alpha.append(A)
    return bytes(rgb + alpha)


if __name__ == "__main__":
    src = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(__file__), "..", "os", "shell", "assets", "icons")
    os.makedirs(out, exist_ok=True)
    for name, pack_dir in TILES.items():
        for s in SIDES:
            data = pack(os.path.join(src, pack_dir, f"{s}x{s}.png"))
            assert len(data) == s * s * 3
            open(os.path.join(out, f"{name}_{s}.bin"), "wb").write(data)
    print("wrote", len(TILES) * len(SIDES), "files to", out)
