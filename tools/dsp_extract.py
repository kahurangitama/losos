#!/usr/bin/env python3
"""Unpack the DSP patch from the unpacked stock ps.bin into build/dsp/patch.bin (local only, never committed).

Where it is (docs/GSM.md, E-010): ps.bin 0x9bda4, 0x560c bytes: a .lzma header (props 0x5a, 256 KB dictionary, 0x19990 bytes) and
Spreadtrum's LZMA variant, whose literals never use the matched mode. Unpacked: five entries (id, length in words), then the
data; entries 1 and 2 are two byte-identical copies of the patch, 26202 words each, of which we keep one.
Usage: dsp_extract.py [path/to/ps.bin]   (default ~/gigos/unpacked/ps.bin)
"""
import hashlib, os, struct, sys

AT, SIZE = 0x9bda4, 0x560c


def unpack(b):
    props = b[0]
    lc, lp, pb = props % 9, props // 9 % 5, props // 45
    size = struct.unpack_from("<Q", b, 5)[0]
    pos, code, rng = 18, int.from_bytes(b[14:18], "big"), 0xffffffff

    def probs(n):
        return [1024] * n

    def normalize():
        nonlocal rng, code, pos
        if rng < 1 << 24:
            rng = rng << 8 & 0xffffffff
            code = (code << 8 | (b[pos] if pos < len(b) else 0)) & 0xffffffff
            pos += 1

    def bit(t, i):
        nonlocal rng, code
        normalize()
        bound = (rng >> 11) * t[i]
        if code < bound:
            rng = bound
            t[i] += 2048 - t[i] >> 5
            return 0
        rng -= bound
        code -= bound
        t[i] -= t[i] >> 5
        return 1

    def direct(n):
        nonlocal rng, code
        r = 0
        for _ in range(n):
            normalize()
            rng >>= 1
            r *= 2
            if code >= rng:
                code -= rng
                r += 1
        return r

    def tree(t, n):
        m = 1
        for _ in range(n):
            m = m * 2 + bit(t, m)
        return m - (1 << n)

    def reverse_tree(t, n, o=0):
        m, r = 1, 0
        for i in range(n):
            x = bit(t, o + m)
            m = m * 2 + x
            r |= x << i
        return r

    class Length:
        def __init__(self):
            self.choice, self.high = probs(2), probs(256)
            self.low, self.mid = [probs(8) for _ in range(16)], [probs(8) for _ in range(16)]

        def read(self, ps):
            if not bit(self.choice, 0):
                return tree(self.low[ps], 3)
            if not bit(self.choice, 1):
                return 8 + tree(self.mid[ps], 3)
            return 16 + tree(self.high, 8)

    literal = [probs(0x300) for _ in range(1 << lc + lp)]
    is_match, is_rep, rep0_long = probs(192), probs(12), probs(192)
    g0, g1, g2 = probs(12), probs(12), probs(12)
    slots, special, align = [probs(64) for _ in range(4)], probs(128), probs(16)
    match_len, rep_len = Length(), Length()
    out, state, reps = bytearray(), 0, [0, 0, 0, 0]
    while len(out) < size:
        ps = len(out) & (1 << pb) - 1
        if not bit(is_match, state * 16 + ps):
            prev = out[-1] if out else 0
            t = literal[((len(out) & (1 << lp) - 1) << lc) + (prev >> 8 - lc)]
            out.append(tree(t, 8))
            state = 0 if state < 4 else state - 3 if state < 10 else state - 6
            continue
        if bit(is_rep, state):
            if not bit(g0, state):
                if not bit(rep0_long, state * 16 + ps):
                    state = 9 if state < 7 else 11
                    out.append(out[-reps[0] - 1])
                    continue
                k = 0
            else:
                k = 1 if not bit(g1, state) else 2 if not bit(g2, state) else 3
            reps.insert(0, reps.pop(k))
            n = rep_len.read(ps)
            state = 8 if state < 7 else 11
        else:
            n = match_len.read(ps)
            state = 7 if state < 7 else 10
            slot = tree(slots[min(n, 3)], 6)
            d = slot
            if slot >= 4:
                k = (slot >> 1) - 1
                d = (2 | slot & 1) << k
                if slot < 14:
                    d += reverse_tree(special, k, d - slot)
                else:
                    d += direct(k - 4) << 4
                    d += reverse_tree(align, 4)
            reps = [d] + reps[:3]
        assert reps[0] < len(out), "bad distance: wrong input or variant"
        for _ in range(n + 2):
            out.append(out[-reps[0] - 1])
    return bytes(out[:size])


def main():
    src = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/gigos/unpacked/ps.bin")
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "build", "dsp")
    if not os.path.exists(src):
        sys.exit(f"no {src}: the DSP test will say 'no image'")
    d = open(src, "rb").read()
    # the descriptor the stock loader reads
    assert struct.unpack_from("<2I", d, 0xa13b0 + 28) == (AT, SIZE), "DSP section descriptor mismatch"
    s = unpack(d[AT:AT + SIZE])
    entries = [struct.unpack_from("<2I", s, i * 8) for i in range(5)]
    start, words = 40, entries[0][1]
    first, second = s[start:start + words * 2], s[start + words * 2:start + words * 4]
    assert entries[1][1] == words and first == second, "the two copies differ"
    os.makedirs(out, exist_ok=True)
    open(os.path.join(out, "patch.bin"), "wb").write(first)
    print("patch.bin", words, "words", hashlib.sha256(first).hexdigest()[:16])


main()
