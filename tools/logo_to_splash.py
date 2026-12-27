#!/usr/bin/env python3
"""Turn the OS logo (PNG on a black background) into the boot splash the firmware embeds (os/gfx/assets/splash.bin).

Usage: tools/logo_to_splash.py <logo.png> [out.bin] [preview.ppm] [--edge] [--pad 0.22]   (standard library only)

A logo on a light background is cut out first, from the borders inwards up to its dark outline; light parts inside stay. `--edge` draws a
thin light line around it, for a logo whose own outline is black like the screen.

The background colour (taken from the top-left corner) is subtracted so it comes out pure black, the margins are cropped; the logo is scaled so that it keeps PAD (22%) of the 240 px screen width as black padding on
each side (the picture is therefore 240 * (1 - 2 * 0.22) = 134 px wide and the firmware centres it), with an area average,
dithered (ordered, 4x4; pure black stays pure black) and stored as RGB565 with run-length coding:
  file   = u16 width, u16 height (little-endian), then packets until width*height pixels are produced
  packet = control byte c: c >= 0x80: repeat the next u16 (c & 0x7f) + 1 times;  c < 0x80: c + 1 literal u16 follow
The decoder is os/gfx/src/splash.rs.
"""
import struct, sys, zlib

SCREEN_W = 240
PAD = 0.22  # of the screen width, on each side
MARGIN = 0
CUT_Y = 0  # source rows from here down are left out (the old logo had a tagline there); 0 = keep everything
BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]


def read_png(path):
    d = open(path, "rb").read()
    assert d[:8] == b"\x89PNG\r\n\x1a\n"
    p, idat = 8, b""
    while p < len(d):
        n, t = struct.unpack(">I4s", d[p:p + 8])
        c = d[p + 8:p + 8 + n]
        p += 12 + n
        if t == b"IHDR":
            w, h, depth, ct = struct.unpack(">IIBB", c[:10])
            assert depth == 8 and ct in (2, 6), "need 8-bit RGB or RGBA"
            bpp = 3 if ct == 2 else 4
        elif t == b"IDAT":
            idat += c
    raw, st, prev, q, rows = zlib.decompress(idat), w * bpp, bytearray(w * bpp), 0, []
    for _ in range(h):
        ft = raw[q]; q += 1
        l = bytearray(raw[q:q + st]); q += st
        for i in range(st):
            a = l[i - bpp] if i >= bpp else 0
            b = prev[i]
            c2 = prev[i - bpp] if i >= bpp else 0
            if ft == 1: l[i] = (l[i] + a) & 255
            elif ft == 2: l[i] = (l[i] + b) & 255
            elif ft == 3: l[i] = (l[i] + (a + b) // 2) & 255
            elif ft == 4:
                pa, pb, pc = abs(b - c2), abs(a - c2), abs(a + b - 2 * c2)
                l[i] = (l[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c2)) & 255
        rows.append(bytes(l))
        prev = l
    return w, h, bpp, rows


EDGE = (236, 230, 218)
EDGE_W = 1.6  # screen pixels


def cut_out(w, h, bpp, rows, edge, w_out):
    """Make everything outside the outline black; `edge`: a light line around what is left."""
    px = [bytearray(r) for r in rows]
    dark = lambda x, y: max(px[y][x * bpp:x * bpp + 3]) < 48
    out = [bytearray(w) for _ in range(h)]
    todo = [(x, y) for x in range(w) for y in (0, h - 1)] + [(x, y) for y in range(h) for x in (0, w - 1)]
    while todo:
        x, y = todo.pop()
        if 0 <= x < w and 0 <= y < h and not out[y][x] and not dark(x, y):
            out[y][x] = 1
            todo += [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
    inside = [x for r in out for x in range(w) if not r[x]]
    n = round(EDGE_W * (max(inside) - min(inside)) / w_out) if edge else 0
    disc = [(dx, dy) for dx in range(-n, n + 1) for dy in range(-n, n + 1) if dx * dx + dy * dy <= n * n]
    line = [bytearray(w) for _ in range(h)]
    for y in range(1, h - 1):
        for x in range(1, w - 1):
            if n and not out[y][x] and (out[y][x - 1] or out[y][x + 1] or out[y - 1][x] or out[y + 1][x]):
                for dx, dy in disc:
                    if 0 <= x + dx < w and 0 <= y + dy < h:
                        line[y + dy][x + dx] = 1
    for y in range(h):
        for x in range(w):
            if out[y][x]:
                px[y][x * bpp:x * bpp + 3] = bytes(EDGE if line[y][x] else (0, 0, 0))
    return [bytes(r) for r in px]


def main():
    args = sys.argv[1:]
    edge = "--edge" in args
    pad = float(args[args.index("--pad") + 1]) if "--pad" in args else PAD
    args = [a for i, a in enumerate(args) if not a.startswith("--") and (i == 0 or args[i - 1] != "--pad")]
    src, W_OUT = args[0], round(SCREEN_W * (1 - 2 * pad))
    out = args[1] if len(args) > 1 else "os/gfx/assets/splash.bin"
    w, h, bpp, rows = read_png(src)
    if min(rows[2][2 * bpp:2 * bpp + 3]) > 200:
        rows = cut_out(w, h, bpp, rows, edge, W_OUT)
    if CUT_Y:
        h = min(h, CUT_Y)
        rows = rows[:h]
    # the artwork may sit on a dark non-black background: take the corner colour as background and subtract it, so that
    # the background becomes pure black on the panel (and the crop below finds the logo)
    bg = rows[2][2 * bpp:2 * bpp + 3]
    rows = [bytes(max(0, row[i] - bg[i % bpp if i % bpp < 3 else 0]) if i % bpp < 3 else row[i] for i in range(len(row))) for row in rows]
    px = lambda x, y: rows[y][x * bpp:x * bpp + 3]
    live = [(x, y) for y in range(h) for x in range(0, w, 2) if max(px(x, y)) > 12]
    x0, x1 = max(0, min(x for x, _ in live) - MARGIN), min(w, max(x for x, _ in live) + MARGIN)
    y0, y1 = max(0, min(y for _, y in live) - MARGIN), min(h, max(y for _, y in live) + MARGIN)
    cw, ch = x1 - x0, y1 - y0
    ow, oh = W_OUT, round(ch * W_OUT / cw)
    sx, sy = cw / ow, ch / oh
    pix = []
    for oy in range(oh):
        ya, yb = y0 + oy * sy, y0 + (oy + 1) * sy
        for ox in range(ow):
            xa, xb = x0 + ox * sx, x0 + (ox + 1) * sx
            acc, wsum = [0.0, 0.0, 0.0], 0.0
            for yy in range(int(ya), min(h, int(yb) + 1)):
                wy = min(yb, yy + 1) - max(ya, yy)
                if wy <= 0: continue
                row = rows[yy]
                for xx in range(int(xa), min(w, int(xb) + 1)):
                    wx = min(xb, xx + 1) - max(xa, xx)
                    if wx <= 0: continue
                    k = wx * wy
                    o = xx * bpp
                    acc[0] += row[o] * k; acc[1] += row[o + 1] * k; acc[2] += row[o + 2] * k
                    wsum += k
            r, g, b = (a / wsum for a in acc)
            t = BAYER[oy & 3][ox & 3] / 16.0
            # 5/6/5 with the dither added before truncation, so 0 stays 0
            r5 = min(31, int(r / 8 + t)); g6 = min(63, int(g / 4 + t)); b5 = min(31, int(b / 8 + t))
            pix.append((r5 << 11) | (g6 << 5) | b5)
    data = bytearray(struct.pack("<HH", ow, oh))
    i = 0
    while i < len(pix):
        j = i
        while j + 1 < len(pix) and pix[j + 1] == pix[i] and j - i < 127: j += 1
        if j - i >= 2:  # a run of 3 or more
            data += bytes([0x80 | (j - i)]) + struct.pack("<H", pix[i]); i = j + 1; continue
        k = i
        while k < len(pix) and k - i < 128:
            if k + 2 < len(pix) and pix[k] == pix[k + 1] == pix[k + 2]: break
            k += 1
        k = max(k, i + 1)
        data += bytes([k - i - 1]) + b"".join(struct.pack("<H", p) for p in pix[i:k]); i = k
    open(out, "wb").write(data)
    print(f"crop {cw}x{ch} -> {ow}x{oh}, {len(data)} bytes (raw {ow*oh*2})")
    if len(args) > 2:
        with open(args[2], "wb") as f:
            f.write(b"P6\n%d %d\n255\n" % (ow, oh))
            for p in pix:
                r, g, b = (p >> 11) & 31, (p >> 5) & 63, p & 31
                f.write(bytes([r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]))


main()
