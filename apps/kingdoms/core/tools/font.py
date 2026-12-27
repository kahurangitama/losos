"""Bakes the letters of the game, Latin and Ukrainian. Standard library only.
Usage: python3 tools/font.py <folder with DejaVuSans.ttf and DejaVuSerif-Bold.ttf, version 2.37>"""
from pathlib import Path
import struct, sys

LETTERS = 'АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯабвгґдеєжзиіїйклмнопрстуфхцчшщьюя«»–’'
FINE = 8  # samples of a pixel, each way
ROOT = Path(__file__).resolve().parents[1]


class Face:
    def __init__(self, path):
        d = self.d = path.read_bytes()
        self.t = {d[12 + 16 * i:16 + 16 * i].decode(): struct.unpack_from('>I', d, 20 + 16 * i)[0] for i in range(struct.unpack_from('>H', d, 4)[0])}
        self.em, = struct.unpack_from('>H', d, self.t['head'] + 18)
        self.long, = struct.unpack_from('>h', d, self.t['head'] + 50)
        self.metrics, = struct.unpack_from('>H', d, self.t['hhea'] + 34)
        cmap = self.t['cmap']
        for i in range(struct.unpack_from('>H', d, cmap + 2)[0]):
            at = cmap + struct.unpack_from('>I', d, cmap + 8 + 8 * i)[0]
            if struct.unpack_from('>H', d, at)[0] == 4:
                self.cmap = at

    def glyph(self, ch):
        d, at, c = self.d, self.cmap, ord(ch)
        n = struct.unpack_from('>H', d, at + 6)[0]
        for i in range(0, n, 2):
            if c <= struct.unpack_from('>H', d, at + 14 + i)[0]:
                start, = struct.unpack_from('>H', d, at + 16 + n + i)
                delta, = struct.unpack_from('>H', d, at + 16 + 2 * n + i)
                here = at + 16 + 3 * n + i
                ofs, = struct.unpack_from('>H', d, here)
                assert c >= start, ch
                g = c if not ofs else struct.unpack_from('>H', d, here + ofs + 2 * (c - start))[0]
                return (g + delta) & 0xffff
        raise KeyError(ch)

    def advance(self, g):
        return struct.unpack_from('>H', self.d, self.t['hmtx'] + 4 * min(g, self.metrics - 1))[0]

    def outline(self, g):
        """Closed contours of (x, y, on the curve)."""
        d = self.d
        size, k = ('>I', 4) if self.long else ('>H', 2)
        a, b = (struct.unpack_from(size, d, self.t['loca'] + k * (g + i))[0] * (1 if self.long else 2) for i in (0, 1))
        if a == b:
            return []
        p = self.t['glyf'] + a
        n, = struct.unpack_from('>h', d, p)
        p += 10
        if n < 0:
            out = []
            while True:
                flags, part = struct.unpack_from('>HH', d, p)
                p += 4
                assert flags & 2, 'a part placed by points'
                dx, dy = struct.unpack_from('>hh' if flags & 1 else '>bb', d, p)
                p += 4 if flags & 1 else 2
                m = [1, 0, 0, 1]
                k = 1 if flags & 8 else 2 if flags & 0x40 else 4 if flags & 0x80 else 0
                v = [x / 16384 for x in struct.unpack_from(f'>{k}h', d, p)]
                p += 2 * k
                if k:
                    m = [v[0], 0, 0, v[0]] if k == 1 else [v[0], 0, 0, v[1]] if k == 2 else v
                out += [[(x * m[0] + y * m[2] + dx, x * m[1] + y * m[3] + dy, on) for x, y, on in c] for c in self.outline(part)]
                if not flags & 0x20:
                    return out
        ends = struct.unpack_from(f'>{n}H', d, p)
        p += 2 * n
        p += 2 + struct.unpack_from('>H', d, p)[0]
        flags = []
        while len(flags) <= ends[-1]:
            f = d[p]; p += 1
            times = 1
            if f & 8:
                times += d[p]; p += 1
            flags += [f] * times
        axes = []
        for short, same in ((2, 16), (4, 32)):
            v, all_ = 0, []
            for f in flags[:ends[-1] + 1]:
                if f & short:
                    v += d[p] if f & same else -d[p]
                    p += 1
                elif not f & same:
                    v += struct.unpack_from('>h', d, p)[0]
                    p += 2
                all_.append(v)
            axes.append(all_)
        points = [(x, y, f & 1) for x, y, f in zip(*axes, flags)]
        return [points[a:b + 1] for a, b in zip((0,) + tuple(e + 1 for e in ends), ends)]


def line(contour):
    full = []
    for i, p in enumerate(contour):
        q = contour[(i + 1) % len(contour)]
        full.append(p)
        if not p[2] and not q[2]:
            full.append(((p[0] + q[0]) / 2, (p[1] + q[1]) / 2, 1))
    k = next(i for i, p in enumerate(full) if p[2])
    full = full[k:] + full[:k + 1]
    at, i, out = full[0][:2], 1, [full[0][:2]]
    while i < len(full):
        if full[i][2]:
            out.append(full[i][:2]); i += 1
        else:
            c, to = full[i][:2], full[i + 1][:2]
            out += [tuple((1 - t) ** 2 * a + 2 * t * (1 - t) * b + t * t * e for a, b, e in zip(at, c, to)) for t in (j / 8 for j in range(1, 9))]
            i += 2
        at = out[-1]
    return out


def draw(face, ch, px, width, height):
    """Rows of 0..15."""
    k = px / face.em
    return fill([[(x * k, height - 2 - y * k) for x, y in line(c)] for c in face.outline(face.glyph(ch))], width, height)


def fill(shapes, width, height):
    """Rows of 0..15 of closed lines of points, in pixels."""
    hits = [[] for _ in range(height * FINE)]
    for c in shapes:
        for (x0, y0), (x1, y1) in zip(c, c[1:] + c[:1]):
            x0, x1, y0, y1 = x0 * FINE, x1 * FINE, y0 * FINE, y1 * FINE
            if y0 == y1:
                continue
            way = 1 if y1 > y0 else -1
            for y in range(max(0, int(min(y0, y1)) - 1), min(len(hits), int(max(y0, y1)) + 2)):
                if min(y0, y1) <= y + .5 < max(y0, y1):
                    hits[y].append((x0 + (y + .5 - y0) * (x1 - x0) / (y1 - y0), way))
    sums = [[0] * width for _ in range(height)]
    for y, row in enumerate(hits):
        wind, row = 0, sorted(row)
        for (x, way), (to, _) in zip(row, row[1:]):
            wind += way
            if wind:
                for s in range(max(0, round(x)), min(width * FINE, round(to))):
                    sums[y // FINE][s // FINE] += 1
    return [[round(v * 15 / FINE ** 2) for v in row] for row in sums]


def bake(folder, letters, sizes, name, module, head):
    atlas, fonts = bytearray(), []
    for file, px, height, width in sizes:
        face = Face(folder / file)
        stride, start, adv = (width + 1) // 2, len(atlas), []
        for c in letters:
            for row in draw(face, c, px, width, height):
                atlas += pack(row)
            adv.append(round(face.advance(face.glyph(c)) * px / face.em))
        assert max(adv) <= width, (file, px, max(adv))
        fonts.append((width, height, stride, start, adv))
    (ROOT / 'assets' / name).write_bytes(atlas)
    n = len(letters)
    (ROOT / 'src' / module).write_text(
        '// Generated by tools/font.py; see assets/FONT-LICENSE.txt.\n' + head +
        f'pub const FONTS: [(usize, usize, usize, usize, [u8; {n}]); 3] = [\n' + ''.join(f'    {f},\n' for f in fonts) + '];\n')
    print(name, len(atlas), 'bytes')


def pack(row):
    row = row + [0] * (len(row) % 2)
    return bytes(a | b << 4 for a, b in zip(row[::2], row[1::2]))


def main():
    folder = Path(sys.argv[1])
    text, title = 'DejaVuSans.ttf', 'DejaVuSerif-Bold.ttf'
    bake(folder, ''.join(map(chr, range(32, 127))), [(text, 11, 14, 13), (title, 13, 17, 15), (title, 17, 22, 20)], 'ui-font.a4', 'ui_font.rs', '')
    listed = ', '.join(repr(c) for c in LETTERS)
    bake(folder, LETTERS, [(text, 11, 14, 14), (title, 13, 17, 18), (title, 17, 22, 24)], 'ui-font-uk.a4', 'ui_font_uk.rs',
         f'pub const LETTERS: [char; {len(LETTERS)}] = [{listed}];\n')


if __name__ == '__main__':
    main()
