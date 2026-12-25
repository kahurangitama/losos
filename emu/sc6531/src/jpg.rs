//! Baseline JPEG (4:2:2: Y 2x1, Cb 1x1, Cr 1x1) entropy decoder with the standard Huffman tables and
//! q=70 quantisation, as used by the SC6531E hardware JPEG engine for the "SJPG" wallpapers.
//! Output is in decode (block) order: per MCU two 8x8 Y blocks, one Cb, one Cr.
use crate::jpg_tables::*;

const ZZ: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49,
    56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];
const QL: [i32; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22,
    37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const QC: [i32; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

struct Huff {
    mincode: [i32; 17],
    maxcode: [i32; 18],
    valptr: [usize; 17],
    vals: Vec<u8>,
}

impl Huff {
    fn new(bits: &[u8; 16], vals: &[u8]) -> Huff {
        let mut h = Huff { mincode: [0; 17], maxcode: [-1; 18], valptr: [0; 17], vals: vals.to_vec() };
        let (mut code, mut k) = (0i32, 0usize);
        for l in 1..=16 {
            h.valptr[l] = k;
            h.mincode[l] = code;
            code += bits[l - 1] as i32;
            k += bits[l - 1] as usize;
            h.maxcode[l] = if bits[l - 1] > 0 { code - 1 } else { -1 };
            code <<= 1;
        }
        h
    }
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    acc: u32,
    n: u32,
}

impl<'a> Bits<'a> {
    fn bit(&mut self) -> i32 {
        if self.n == 0 {
            let b = *self.d.get(self.pos).unwrap_or(&0);
            self.pos += 1;
            if b == 0xff {
                // 0xFF00 stuffing
                if *self.d.get(self.pos).unwrap_or(&0) == 0 {
                    self.pos += 1;
                }
            }
            self.acc = b as u32;
            self.n = 8;
        }
        self.n -= 1;
        ((self.acc >> self.n) & 1) as i32
    }
    fn bits(&mut self, n: u32) -> i32 {
        let mut v = 0;
        for _ in 0..n {
            v = v << 1 | self.bit();
        }
        v
    }
    fn huff(&mut self, h: &Huff) -> u8 {
        let mut code = 0i32;
        for l in 1..=16 {
            code = code << 1 | self.bit();
            if h.maxcode[l] >= 0 && code <= h.maxcode[l] && code >= h.mincode[l] {
                return *h.vals.get(h.valptr[l] + (code - h.mincode[l]) as usize).unwrap_or(&0);
            }
        }
        0
    }
}

fn extend(v: i32, t: u32) -> i32 {
    if t == 0 { 0 } else if v < (1 << (t - 1)) { v - (1 << t) + 1 } else { v }
}

fn idct(coef: &[i32; 64], out: &mut [u8]) {
    // straightforward separable float IDCT
    let mut c = [[0f32; 8]; 8];
    for x in 0..8 {
        for u in 0..8 {
            let cu = if u == 0 { (0.5f32).sqrt() } else { 1.0 };
            c[x][u] = 0.5 * cu * (((2 * x + 1) as f32) * u as f32 * std::f32::consts::PI / 16.0).cos();
        }
    }
    let mut tmp = [[0f32; 8]; 8];
    for y in 0..8 {
        for x in 0..8 {
            let mut s = 0.0;
            for u in 0..8 {
                s += c[x][u] * coef[y * 8 + u] as f32;
            }
            tmp[y][x] = s;
        }
    }
    for x in 0..8 {
        for y in 0..8 {
            let mut s = 0.0;
            for v in 0..8 {
                s += c[y][v] * tmp[v][x];
            }
            out[y * 8 + x] = (s + 128.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Decode `w`x`h` (multiples of 16 x 8) from the entropy-coded `stream`. Returns blocks in MCU order
/// (`y`: 2 blocks/MCU, `cb`, `cr`: 1 block/MCU, 64 bytes each), MCUs in raster order.
/// Standard quantisation tables scaled to quality `q` (natural order): (luma, chroma).
pub fn std_tables(q: i32) -> (Vec<i32>, Vec<i32>) {
    let s = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let sc = |t: &[i32; 64]| -> Vec<i32> { t.iter().map(|&x| ((x * s + 50) / 100).clamp(1, 255)).collect() };
    (sc(&QL), sc(&QC))
}

/// Hardware quant RAM layout (64 entries per table, bit-reversed row/col index) -> natural order.
pub fn tables_from_hw(raw: &[u32]) -> Vec<i32> {
    let br3 = |v: usize| ((v & 1) << 2) | (v & 2) | ((v >> 2) & 1);
    let mut nat = vec![1i32; 64];
    for r in 0..8 {
        for c in 0..8 {
            nat[br3(r) * 8 + br3(c)] = raw[r * 8 + c] as i32;
        }
    }
    nat
}

pub fn decode(stream: &[u8], w: usize, h: usize, ql: &Vec<i32>, qc: &Vec<i32>) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (dcl, acl) = (Huff::new(&DC_LUM_BITS, &DC_LUM_VALS), Huff::new(&AC_LUM_BITS, &AC_LUM_VALS));
    let (dcc, acc) = (Huff::new(&DC_CHR_BITS, &DC_CHR_VALS), Huff::new(&AC_CHR_BITS, &AC_CHR_VALS));
    let mcus = (w / 16) * (h / 8);
    let (mut yv, mut cbv, mut crv) = (vec![0u8; mcus * 128], vec![0u8; mcus * 64], vec![0u8; mcus * 64]);
    let mut br = Bits { d: stream, pos: 0, acc: 0, n: 0 };
    let mut pred = [0i32; 3];
    let mut block = |br: &mut Bits, comp: usize, dc: &Huff, ac: &Huff, qt: &Vec<i32>, pred: &mut [i32; 3], out: &mut [u8]| {
        let mut coef = [0i32; 64];
        let t = br.huff(dc) as u32;
        let diff = extend(br.bits(t), t);
        pred[comp] += diff;
        coef[0] = pred[comp] * qt[0];
        let mut k = 1;
        while k < 64 {
            let rs = br.huff(ac);
            let (r, sz) = ((rs >> 4) as usize, (rs & 15) as u32);
            if sz == 0 {
                if r == 15 { k += 16; continue; } else { break; }
            }
            k += r;
            if k > 63 { break; }
            let v = extend(br.bits(sz), sz);
            coef[ZZ[k]] = v * qt[k];
            k += 1;
        }
        idct(&coef, out);
    };
    for m in 0..mcus {
        block(&mut br, 0, &dcl, &acl, ql, &mut pred, &mut yv[m * 128..m * 128 + 64]);
        block(&mut br, 0, &dcl, &acl, ql, &mut pred, &mut yv[m * 128 + 64..m * 128 + 128]);
        block(&mut br, 1, &dcc, &acc, qc, &mut pred, &mut cbv[m * 64..m * 64 + 64]);
        block(&mut br, 2, &dcc, &acc, qc, &mut pred, &mut crv[m * 64..m * 64 + 64]);
    }
    (yv, cbv, crv)
}
