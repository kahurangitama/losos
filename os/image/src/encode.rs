//! Baseline JPEG encoder (4:2:0, standard Huffman tables) for RGB565 frames: what the Camera app saves.
//! No allocation, integer maths only. The output buffer must be big enough (a 640x480 frame at quality 85 is about 40-90 KB).

const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29,
    22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const Q_LUMA: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103,
    77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const Q_CHROMA: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

// Annex K.3 Huffman tables: code counts per length, then the symbols in code order.
const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const AC_LUMA_VALS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42,
    0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35,
    0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67,
    0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98,
    0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
    0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4,
    0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];
const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const AC_CHROMA_VALS: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1,
    0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a,
    0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66,
    0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96,
    0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
    0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4,
    0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// 8x8 DCT basis, orthonormal, scaled by 2^13.
const DCT: [[i32; 8]; 8] = [
    [2896, 2896, 2896, 2896, 2896, 2896, 2896, 2896],
    [4017, 3406, 2276, 799, -799, -2276, -3406, -4017],
    [3784, 1567, -1567, -3784, -3784, -1567, 1567, 3784],
    [3406, -799, -4017, -2276, 2276, 4017, 799, -3406],
    [2896, -2896, -2896, 2896, 2896, -2896, -2896, 2896],
    [2276, -4017, 799, 3406, -3406, -799, 4017, -2276],
    [1567, -3784, 3784, -1567, -1567, 3784, -3784, 1567],
    [799, -2276, 3406, -4017, 4017, -3406, 2276, -799],
];

/// Code (value, length) of every symbol of one Huffman table.
struct Huff {
    code: [u16; 256],
    len: [u8; 256],
}

impl Huff {
    fn new(bits: &[u8; 16], vals: &[u8]) -> Huff {
        let mut h = Huff { code: [0; 256], len: [0; 256] };
        let (mut code, mut k) = (0u16, 0usize);
        for l in 1..=16 {
            for _ in 0..bits[l - 1] {
                h.code[vals[k] as usize] = code;
                h.len[vals[k] as usize] = l as u8;
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        h
    }
}

struct Out<'a> {
    buf: &'a mut [u8],
    n: usize,
    acc: u32,
    bits: u32,
    ok: bool,
}

impl Out<'_> {
    fn byte(&mut self, b: u8) {
        if self.n < self.buf.len() {
            self.buf[self.n] = b;
            self.n += 1;
        } else {
            self.ok = false;
        }
    }

    fn word(&mut self, w: u16) {
        self.byte((w >> 8) as u8);
        self.byte(w as u8);
    }

    fn put(&mut self, code: u32, len: u32) {
        self.acc = (self.acc << len) | (code & ((1 << len) - 1));
        self.bits += len;
        while self.bits >= 8 {
            let b = (self.acc >> (self.bits - 8)) as u8;
            self.byte(b);
            if b == 0xff {
                self.byte(0);
            }
            self.bits -= 8;
        }
    }

    fn flush(&mut self) {
        if self.bits > 0 {
            let pad = 8 - self.bits;
            self.put((1 << pad) - 1, pad);
        }
    }

    fn marker_table(&mut self, class_id: u8, bits: &[u8; 16], vals: &[u8]) {
        self.word(0xffc4);
        self.word(2 + 1 + 16 + vals.len() as u16);
        self.byte(class_id);
        for &b in bits {
            self.byte(b);
        }
        for &v in vals {
            self.byte(v);
        }
    }
}

fn scaled(base: &[u8; 64], quality: u32) -> [u8; 64] {
    let q = quality.clamp(1, 100);
    let s = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let mut t = [0u8; 64];
    for i in 0..64 {
        t[i] = ((base[i] as u32 * s + 50) / 100).clamp(1, 255) as u8;
    }
    t
}

/// Forward DCT and quantisation of one 8x8 block of samples (level shifted); `out` is in zig-zag order.
fn block(x: &[i32; 64], q: &[u8; 64], out: &mut [i32; 64]) {
    let mut t = [0i32; 64];
    for r in 0..8 {
        for k in 0..8 {
            let mut s = 0;
            for n in 0..8 {
                s += DCT[k][n] * x[r * 8 + n];
            }
            t[r * 8 + k] = s >> 9;
        }
    }
    let mut f = [0i32; 64];
    for c in 0..8 {
        for k in 0..8 {
            let mut s = 0;
            for n in 0..8 {
                s += DCT[k][n] * t[n * 8 + c];
            }
            f[k * 8 + c] = s;
        }
    }
    for i in 0..64 {
        let z = ZIGZAG[i] as usize;
        let d = q[z] as i32 * (1 << 17);
        // round half away from zero
        let v = f[z];
        out[i] = if v >= 0 { (v + d / 2) / d } else { -((-v + d / 2) / d) };
    }
}

fn magnitude(v: i32) -> (u32, u32) {
    let a = v.unsigned_abs();
    let n = 32 - a.leading_zeros();
    let bits = if v < 0 { (v - 1) as u32 & ((1 << n) - 1) } else { v as u32 };
    (n, bits)
}

fn emit(o: &mut Out, blk: &[i32; 64], prev_dc: &mut i32, dc: &Huff, ac: &Huff) {
    let diff = blk[0] - *prev_dc;
    *prev_dc = blk[0];
    let (n, bits) = magnitude(diff);
    o.put(dc.code[n as usize] as u32, dc.len[n as usize] as u32);
    if n > 0 {
        o.put(bits, n);
    }
    let mut run = 0;
    for i in 1..64 {
        if blk[i] == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            o.put(ac.code[0xf0] as u32, ac.len[0xf0] as u32);
            run -= 16;
        }
        let (n, bits) = magnitude(blk[i]);
        let sym = (run << 4 | n) as usize;
        o.put(ac.code[sym] as u32, ac.len[sym] as u32);
        o.put(bits, n);
        run = 0;
    }
    if run > 0 {
        o.put(ac.code[0] as u32, ac.len[0] as u32);
    }
}

fn expand(p: u16) -> (i32, i32, i32) {
    let (r, g, b) = ((p >> 11) as i32, ((p >> 5) & 63) as i32, (p & 31) as i32);
    ((r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2))
}

/// `sampling` of [`header`]: chroma halved both ways (the software's), or only across (the hardware's).
pub const S420: u8 = 0x22;
pub const S422: u8 = 0x21;

/// Everything before the coded data, and the quantisation tables (luma, chroma) it names. The data starts where
/// `(address of out + n) % align == 0`.
pub fn header(w: usize, h: usize, quality: u32, sampling: u8, align: usize, out: &mut [u8]) -> Option<(usize, [[u8; 64]; 2])> {
    if w == 0 || h == 0 || w % 16 != 0 || h % 16 != 0 || w > 65528 || h > 65528 {
        return None;
    }
    let (ql, qc) = (scaled(&Q_LUMA, quality), scaled(&Q_CHROMA, quality));
    let start = out.as_ptr() as usize;
    let mut o = Out { buf: out, n: 0, acc: 0, bits: 0, ok: true };

    o.word(0xffd8);
    // JFIF header
    o.word(0xffe0);
    o.word(16);
    for b in *b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0" {
        o.byte(b);
    }
    for (id, t) in [(0u8, &ql), (1u8, &qc)] {
        o.word(0xffdb);
        o.word(67);
        o.byte(id);
        for i in 0..64 {
            o.byte(t[ZIGZAG[i] as usize]);
        }
    }
    o.word(0xffc0);
    o.word(17);
    o.byte(8);
    o.word(h as u16);
    o.word(w as u16);
    o.byte(3);
    for (id, samp, tq) in [(1u8, sampling, 0u8), (2, 0x11, 1), (3, 0x11, 1)] {
        o.byte(id);
        o.byte(samp);
        o.byte(tq);
    }
    o.marker_table(0x00, &DC_LUMA_BITS, &DC_VALS);
    o.marker_table(0x10, &AC_LUMA_BITS, &AC_LUMA_VALS);
    o.marker_table(0x01, &DC_CHROMA_BITS, &DC_VALS);
    o.marker_table(0x11, &AC_CHROMA_BITS, &AC_CHROMA_VALS);
    // a comment as filling: 14 bytes follow
    let over = (start + o.n + 14) % align;
    if over != 0 {
        let fill = align - over + if align - over < 4 { align } else { 0 };
        o.word(0xfffe);
        o.word(fill as u16 - 2);
        (4..fill).for_each(|_| o.byte(b' '));
    }
    o.word(0xffda);
    o.word(12);
    o.byte(3);
    for (id, tbl) in [(1u8, 0x00u8), (2, 0x11), (3, 0x11)] {
        o.byte(id);
        o.byte(tbl);
    }
    o.byte(0);
    o.byte(63);
    o.byte(0);
    o.ok.then_some((o.n, [ql, qc]))
}

/// Encode `w` x `h` RGB565 pixels (`w` and `h` multiples of 16) as a JPEG into `out`; returns its length, or None if the
/// size is not supported or `out` is too small. `quality` 1..100.
pub fn encode_rgb565(px: &[u16], w: usize, h: usize, quality: u32, out: &mut [u8]) -> Option<usize> {
    let (n, [ql, qc]) = header(w, h, quality, S420, 1, out)?;
    if px.len() < w * h {
        return None;
    }
    let (dcl, dcc) = (Huff::new(&DC_LUMA_BITS, &DC_VALS), Huff::new(&DC_CHROMA_BITS, &DC_VALS));
    let (acl, acc) = (Huff::new(&AC_LUMA_BITS, &AC_LUMA_VALS), Huff::new(&AC_CHROMA_BITS, &AC_CHROMA_VALS));
    let mut o = Out { buf: out, n, acc: 0, bits: 0, ok: true };

    let (mut dy, mut dcb, mut dcr) = (0i32, 0i32, 0i32);
    let mut blk = [0i32; 64];
    for my in (0..h).step_by(16) {
        for mx in (0..w).step_by(16) {
            let mut yb = [[0i32; 64]; 4];
            let (mut cbb, mut crb) = ([0i32; 64], [0i32; 64]);
            for j in 0..16 {
                for i in 0..16 {
                    let (r, g, b) = expand(px[(my + j) * w + mx + i]);
                    let y = (77 * r + 150 * g + 29 * b) >> 8;
                    yb[(j / 8) * 2 + i / 8][(j % 8) * 8 + i % 8] = y - 128;
                    // chroma: average of each 2x2, accumulated (summed here, divided below)
                    let k = (j / 2) * 8 + i / 2;
                    cbb[k] += ((-43 * r - 85 * g + 128 * b) >> 8) as i32;
                    crb[k] += ((128 * r - 107 * g - 21 * b) >> 8) as i32;
                }
            }
            for k in 0..64 {
                cbb[k] = cbb[k] / 4;
                crb[k] = crb[k] / 4;
            }
            for b in &yb {
                block(b, &ql, &mut blk);
                emit(&mut o, &blk, &mut dy, &dcl, &acl);
            }
            block(&cbb, &qc, &mut blk);
            emit(&mut o, &blk, &mut dcb, &dcc, &acc);
            block(&crb, &qc, &mut blk);
            emit(&mut o, &blk, &mut dcr, &dcc, &acc);
            if !o.ok {
                return None;
            }
        }
    }
    o.flush();
    o.word(0xffd9);
    o.ok.then_some(o.n)
}

/// Rows of `w` pixels as luma and, for every second pixel of every row, Cb, Cr pairs (4:2:2).
pub fn to_planes(px: &[u16], luma: &mut [u8], chroma: &mut [u8]) {
    for (two, (y, c)) in px.chunks_exact(2).zip(luma.chunks_exact_mut(2).zip(chroma.chunks_exact_mut(2))) {
        let (mut r, mut g, mut b) = (0, 0, 0);
        for (p, y) in two.iter().zip(y) {
            let (pr, pg, pb) = expand(*p);
            *y = ((77 * pr + 150 * pg + 29 * pb) >> 8) as u8;
            (r, g, b) = (r + pr, g + pg, b + pb);
        }
        c[0] = (((-43 * r - 85 * g + 128 * b) >> 9) + 128) as u8;
        c[1] = (((128 * r - 107 * g - 21 * b) >> 9) + 128) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode_to, Mode, Scratch};

    fn scene(w: usize, h: usize) -> Vec<u16> {
        let mut v = vec![0u16; w * h];
        for y in 0..h {
            for x in 0..w {
                let (mut r, mut g, mut b) = ((x * 255 / w) as i32, (y * 255 / h) as i32, 128);
                // a disc and a bar so there are edges and flat areas
                let (dx, dy) = (x as i32 - w as i32 / 2, y as i32 - h as i32 / 2);
                if dx * dx + dy * dy < (h as i32 / 4).pow(2) {
                    (r, g, b) = (230, 40, 40);
                }
                if y > h * 4 / 5 {
                    (r, g, b) = (20, 200, 60);
                }
                v[y * w + x] = crate::rgb(r as u8, g as u8, b as u8);
            }
        }
        v
    }

    fn psnr(a: &[u16], b: &[u16]) -> f64 {
        let mut se = 0f64;
        for (p, q) in a.iter().zip(b) {
            let (ra, ga, ba) = expand(*p);
            let (rb, gb, bb) = expand(*q);
            se += ((ra - rb).pow(2) + (ga - gb).pow(2) + (ba - bb).pow(2)) as f64;
        }
        10.0 * (255.0f64 * 255.0 / (se / (a.len() as f64 * 3.0))).log10()
    }

    #[test]
    fn huffman_tables_are_complete() {
        for (bits, vals) in [(&DC_LUMA_BITS, &DC_VALS[..]), (&DC_CHROMA_BITS, &DC_VALS[..]), (&AC_LUMA_BITS, &AC_LUMA_VALS[..]), (&AC_CHROMA_BITS, &AC_CHROMA_VALS[..])] {
            assert_eq!(bits.iter().map(|&b| b as usize).sum::<usize>(), vals.len());
            let h = Huff::new(bits, vals);
            // every symbol the encoder can emit has a code
            if vals.len() == 162 {
                for run in 0..16u8 {
                    for size in 1..=10u8 {
                        assert!(h.len[(run << 4 | size) as usize] > 0, "{run:x}{size:x}");
                    }
                }
                assert!(h.len[0] > 0 && h.len[0xf0] > 0);
            } else {
                assert!((0..12).all(|s| h.len[s] > 0));
            }
        }
    }

    #[test]
    fn dct_of_a_flat_block_is_only_dc() {
        let mut out = [0i32; 64];
        block(&[40; 64], &[1; 64], &mut out);
        assert_eq!(out[0], 40 * 8);
        assert!(out[1..].iter().all(|&c| c == 0));
    }

    #[test]
    fn roundtrip_through_our_decoder_at_both_camera_sizes() {
        for (w, h, q, min_psnr, max_bytes) in [(640usize, 480usize, 85u32, 30.0, 90_000usize), (320, 240, 85, 29.0, 30_000), (240, 320, 60, 28.0, 30_000)] {
            let px = scene(w, h);
            let mut buf = vec![0u8; 200_000];
            let n = encode_rgb565(&px, w, h, q, &mut buf).expect("encode");
            assert!(n < max_bytes, "{w}x{h}: {n} bytes");
            if let (Ok(dir), true) = (std::env::var("JPEG_OUT"), w == 640) {
                std::fs::write(format!("{dir}/enc_{w}x{h}.jpg"), &buf[..n]).unwrap();
            }
            assert_eq!(&buf[..2], &[0xff, 0xd8]);
            assert_eq!(&buf[n - 2..n], &[0xff, 0xd9]);
            let mut back = vec![0u16; w * h];
            let mut scratch = Box::new(Scratch::new());
            let mut src: &[u8] = &buf[..n];
            assert!(decode_to(&mut src, Mode::Contain, w, h, &mut back, &mut scratch), "decoder rejects {w}x{h}");
            let p = psnr(&px, &back);
            assert!(p > min_psnr, "{w}x{h} q{q}: PSNR {p:.1} dB");
        }
    }

    #[test]
    fn header_ends_where_the_hardware_can_start() {
        let mut b = vec![0u8; 4096];
        let (n, q) = header(320, 240, 85, S420, 256, &mut b).unwrap();
        assert_eq!((b.as_ptr() as usize + n) % 256, 0);
        assert_eq!(&b[n - 14..n - 12], &[0xff, 0xda]);
        assert_eq!((q[0][0], q[1][0]), (5, 5));
        assert!(header(320, 240, 85, S420, 256, &mut b[..600]).is_none());
        // and the filling does not disturb a reader
        let px = scene(320, 240);
        let mut whole = vec![0u8; 100_000];
        let plain = encode_rgb565(&px, 320, 240, 85, &mut whole).unwrap();
        let at = header(320, 240, 85, S420, 1, &mut vec![0; 4096]).unwrap().0;
        let mut file = b[..n].to_vec();
        file.extend(&whole[at..plain]);
        let mut back = vec![0u16; 320 * 240];
        assert!(decode_to(&mut &file[..], Mode::Contain, 320, 240, &mut back, &mut Box::new(Scratch::new())));
        assert!(psnr(&px, &back) > 29.0);
    }

    #[test]
    fn planes_of_plain_colours() {
        for (p, want) in [(0xffff, (255, 128, 128)), (0, (0, 128, 128)), (0xf800, (76, 85, 255)), (0x001f, (28, 255, 107))] {
            let (mut y, mut c) = ([0u8; 32 * 16], [0u8; 32 * 16]);
            to_planes(&[p; 32 * 16], &mut y, &mut c);
            assert!(y.iter().all(|&v| v.abs_diff(want.0) < 2) && c.chunks(2).all(|c| c[0].abs_diff(want.1) < 2 && c[1].abs_diff(want.2) < 2), "{p:x} {} {:?}", y[0], &c[..2]);
        }
    }

    #[test]
    fn lower_quality_is_smaller_and_bad_input_is_refused() {
        let px = scene(320, 240);
        let mut big = vec![0u8; 100_000];
        let (a, b) = (encode_rgb565(&px, 320, 240, 90, &mut big).unwrap(), encode_rgb565(&px, 320, 240, 40, &mut big).unwrap());
        assert!(b < a);
        assert!(encode_rgb565(&px, 320, 240, 90, &mut big[..500]).is_none(), "overflow must be reported");
        assert!(encode_rgb565(&px, 100, 100, 90, &mut big).is_none(), "size not a multiple of 16");
        assert!(encode_rgb565(&px[..100], 320, 240, 90, &mut big).is_none());
    }

    #[test]
    fn magnitude_coding() {
        assert_eq!(magnitude(0), (0, 0));
        assert_eq!(magnitude(1), (1, 1));
        assert_eq!(magnitude(-1), (1, 0));
        assert_eq!(magnitude(5), (3, 5));
        assert_eq!(magnitude(-5), (3, 2));
        assert_eq!(magnitude(-255), (8, 0));
    }
}
