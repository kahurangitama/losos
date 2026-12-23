//! What the hardware JPEG decoder needs from a file's header, in the form its registers take (docs/JPEG_HW.md).

/// Sampling of the first component, numbered as the hardware does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Sampling {
    S420 = 0,
    S411 = 1,
    S444 = 2,
    S422 = 3,
    Grey = 4,
    /// 4:2:2 turned by 90 degrees (chroma halved vertically).
    S422V = 5,
    /// 4:1:1 turned by 90 degrees.
    S411V = 6,
}

impl Sampling {
    /// Blocks per MCU across and down.
    pub fn blocks(self) -> (u16, u16) {
        match self {
            Sampling::S420 => (2, 2),
            Sampling::S411 => (4, 1),
            Sampling::S444 | Sampling::Grey => (1, 1),
            Sampling::S422 => (2, 1),
            Sampling::S422V => (1, 2),
            Sampling::S411V => (1, 4),
        }
    }
    /// The hardware gives chroma for every second row (4:2:0); otherwise for every row (4:2:2).
    pub fn chroma_halved(self) -> bool {
        matches!(self, Sampling::S420 | Sampling::S422V | Sampling::S411V)
    }
}

/// Fills the buffer with the next bytes of the file; returns how many there were (less only at the end).
pub type Source<'a> = dyn FnMut(&mut [u8]) -> usize + 'a;
pub type Sink<'a> = dyn FnMut(&Strip) + 'a;

/// Some decoded rows, from the top of the picture down, padded to whole MCUs.
pub struct Strip<'a> {
    /// First row.
    pub y: usize,
    pub stride: usize,
    pub luma: &'a [u8],
    /// Cb, Cr pairs, one for two pixels, same stride. Empty for a grey picture.
    pub chroma: &'a [u8],
    /// One chroma row serves two luma rows.
    pub chroma_halved: bool,
}

pub struct Job {
    pub width: u16,
    pub height: u16,
    pub sampling: Sampling,
    /// Quantisation memory: luma, then chroma.
    pub quant: [u32; 64],
    /// Which code lengths exist: DC luma/chroma, AC luma/chroma.
    pub lengths: [u32; 2],
    /// Largest code of each length: DC luma, DC chroma, AC luma, AC chroma.
    pub codes: [u32; 64],
    /// Symbols of all four tables, one per byte lane.
    pub symbols: [u32; 162],
    /// MCUs between restart markers, 0 = none.
    pub restart: u16,
    /// Where the entropy-coded data starts in the file.
    pub scan: usize,
}

const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29,
    22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

// ITU T.81 annex K.3 Huffman tables: code counts per length, then the symbols in code order. The frames of a Motion-JPEG film may
// leave them out.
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

/// First place of the DC symbols of each code length (1..=16) in the symbol memory.
const DC_PLACE: [u8; 17] = [0, 0, 2, 6, 14, 26, 38, 50, 62, 74, 86, 98, 110, 122, 134, 146, 158];

fn rev3(v: usize) -> usize {
    (v & 1) << 2 | (v & 2) | (v & 4) >> 2
}

fn word(b: &[u8], at: usize) -> Option<usize> {
    Some((*b.get(at)? as usize) << 8 | *b.get(at + 1)? as usize)
}

/// Quantisation tables go in by columns, both indices bit-reversed, two 16-bit entries per word.
fn quant_words(entry: impl Fn(u8) -> u32, q: &[u8; 64], out: &mut [u32]) {
    let at = |i: usize| entry(q[rev3(i & 7) * 8 + rev3(i >> 3)]);
    for (i, w) in out.iter_mut().enumerate() {
        *w = at(2 * i) | at(2 * i + 1) << 16;
    }
}

/// Fills the luma and chroma (Cb, Cr pairs) of the next 8 rows of the picture to encode, 4:2:2.
pub type Rows<'a> = dyn FnMut(&mut [u8], &mut [u8]) + 'a;

/// Quantisation memory of the encoder, which multiplies: `x * entry >> shift` in place of a division.
pub fn encoder_quant(tables: &[[u8; 64]; 2]) -> [u32; 64] {
    let entry = |q: u8| {
        let q = q.max(1) as u32;
        let shift = q.next_power_of_two().trailing_zeros();
        (((2048 << shift) + q / 2) / q) << 4 | shift
    };
    let mut out = [0; 64];
    tables.iter().zip(out.chunks_mut(32)).for_each(|(q, out)| quant_words(entry, q, out));
    out
}

/// Code memory of the encoder: the standard AC codes by run and size, left-aligned, luma in the low half. It knows the
/// lengths, the DC codes and the two special ones.
pub fn encoder_codes() -> [u32; 162] {
    let mut out = [0; 162];
    for (bits, vals, side) in [(&AC_LUMA_BITS, &AC_LUMA_VALS, 0), (&AC_CHROMA_BITS, &AC_CHROMA_VALS, 16)] {
        let (mut code, mut vals) = (0u32, vals.iter());
        for (i, &n) in bits.iter().enumerate() {
            for &v in vals.by_ref().take(n as usize) {
                if v & 15 != 0 {
                    out[(v >> 4) as usize * 10 + (v & 15) as usize - 1] |= (code << (15 - i)) << side;
                }
                code += 1;
            }
            code <<= 1;
        }
    }
    out
}

struct Huff<'a> {
    bits: &'a [u8],
    vals: &'a [u8],
}

impl Huff<'_> {
    /// Mask of used code lengths (length 1 = bit 15) and per length `first symbol << 16 | largest code`.
    fn codes(&self) -> (u32, [u32; 16]) {
        let (mut mask, mut out) = (0, [0u32; 16]);
        let (mut code, mut place) = (0u32, 0u32);
        for i in 0..16 {
            let n = self.bits[i] as u32;
            out[i] = if n == 0 { code & 0xffff } else { (code + n - 1) & 0xffff | place << 16 };
            if n != 0 {
                mask |= 1 << (15 - i);
            }
            place += n;
            code = (code + n) << 1;
        }
        (mask, out)
    }
}

/// [`parse`] for a file: `read(offset, buffer)` returns how many bytes it got. Skips the metadata, which can be bigger than `buf`
/// (2 KiB is plenty). `scan` of the result is the place in the file.
pub fn parse_file(read: &mut dyn FnMut(u32, &mut [u8]) -> usize, buf: &mut [u8]) -> Option<Job> {
    let mut exact = |at: u32, b: &mut [u8]| read(at, b) == b.len();
    let (mut at, mut used) = (2u32, 2);
    if !exact(0, buf.get_mut(..2)?) {
        return None;
    }
    loop {
        let mut head = [0u8; 4];
        if !exact(at, &mut head) || head[0] != 0xff {
            return None;
        }
        if head[1] == 0xff {
            at += 1;
            continue;
        }
        let len = 2 + word(&head, 2)?;
        if !matches!(head[1], 0xe0..=0xef | 0xfe) {
            if !exact(at, buf.get_mut(used..used + len)?) {
                return None;
            }
            used += len;
        }
        at += len as u32;
        if head[1] == 0xda {
            let mut job = parse(&buf[..used])?;
            job.scan = at as usize;
            return Some(job);
        }
    }
}

/// Read the headers of a baseline JPEG. None if it is damaged or something the hardware does not do.
pub fn parse(b: &[u8]) -> Option<Job> {
    if word(b, 0)? != 0xffd8 {
        return None;
    }
    let mut quant = [[0u8; 64]; 4];
    let mut huff = [
        [Huff { bits: &DC_LUMA_BITS, vals: &DC_VALS }, Huff { bits: &DC_CHROMA_BITS, vals: &DC_VALS }],
        [Huff { bits: &AC_LUMA_BITS, vals: &AC_LUMA_VALS }, Huff { bits: &AC_CHROMA_BITS, vals: &AC_CHROMA_VALS }],
    ];
    let (mut frame, mut restart) = (None, 0);
    let mut at = 2;
    loop {
        while *b.get(at)? == 0xff && *b.get(at + 1)? == 0xff {
            at += 1;
        }
        if b[at] != 0xff {
            return None;
        }
        let marker = b[at + 1];
        let len = word(b, at + 2)?;
        let seg = b.get(at + 4..at + 2 + len)?;
        at += 2 + len;
        match marker {
            0xdb => {
                let mut s = seg;
                while let [id, rest @ ..] = s {
                    // 16-bit tables are for 12-bit pictures
                    if id >> 4 != 0 || rest.len() < 64 {
                        return None;
                    }
                    let table = quant.get_mut(*id as usize)?;
                    for (i, z) in ZIGZAG.iter().enumerate() {
                        table[*z as usize] = rest[i];
                    }
                    s = &rest[64..];
                }
            }
            0xc4 => {
                let mut s = seg;
                while !s.is_empty() {
                    let (class, id) = (s[0] as usize >> 4, s[0] as usize & 15);
                    let bits = s.get(1..17)?;
                    let n: usize = bits.iter().map(|v| *v as usize).sum();
                    let vals = s.get(17..17 + n)?;
                    // a DC length holds at most what its place in the symbol memory leaves room for
                    let fits = if class == 0 { (0..16).all(|i| bits[i] as usize <= DC_PLACE.get(i + 2).map_or(4, |e| (*e - DC_PLACE[i + 1]) as usize)) } else { n <= 162 };
                    if !fits {
                        return None;
                    }
                    *huff.get_mut(class)?.get_mut(id)? = Huff { bits, vals };
                    s = &s[17 + n..];
                }
            }
            0xc0 | 0xc1 => frame = Some(seg),
            0xc2..=0xcf => return None,
            0xdd => restart = word(seg, 0)? as u16,
            0xda => {
                let f = frame?;
                let (h, w, n) = (word(f, 1)?, word(f, 3)?, *f.get(5)? as usize);
                if f[0] != 8 || w == 0 || h == 0 || f.len() < 6 + 3 * n || *seg.first()? as usize != n || seg.len() < 4 + 2 * n {
                    return None;
                }
                let sampling = match (n, f[7]) {
                    (1, _) => Sampling::Grey,
                    (3, _) if f[10] != 0x11 || f[13] != 0x11 || f[11] != f[14] => return None,
                    (3, 0x22) => Sampling::S420,
                    (3, 0x41) => Sampling::S411,
                    (3, 0x11) => Sampling::S444,
                    (3, 0x21) => Sampling::S422,
                    (3, 0x12) => Sampling::S422V,
                    (3, 0x14) => Sampling::S411V,
                    _ => return None,
                };
                let (luma, chroma) = (0, (n - 1).min(1));
                let tables = |c: usize| (seg[2 + 2 * c] as usize >> 4, seg[2 + 2 * c] as usize & 15);
                if n == 3 && (tables(1) != tables(2) || (0..3).any(|c| seg[1 + 2 * c] != f[6 + 3 * c])) {
                    return None;
                }
                let mut job = Job { width: w as u16, height: h as u16, sampling, quant: [0; 64], lengths: [0; 2], codes: [0; 64], symbols: [0; 162], restart, scan: at };
                for (k, c) in [luma, chroma].into_iter().enumerate() {
                    quant_words(|q| q as u32, quant.get(f[8 + 3 * c] as usize)?, &mut job.quant[32 * k..32 * k + 32]);
                    let (dc, ac) = (huff[0].get(tables(c).0)?, huff[1].get(tables(c).1)?);
                    let ((dm, dt), (am, atab)) = (dc.codes(), ac.codes());
                    let high = 16 - 16 * k;
                    job.lengths[0] |= dm << high;
                    job.lengths[1] |= am << high;
                    for i in 0..16 {
                        job.codes[16 * k + i] = dt[i] & 0xffff;
                        job.codes[32 + 16 * k + i] = (atab[i] & 0xffff) << 8 | atab[i] >> 16;
                    }
                    for (i, v) in ac.vals.iter().enumerate() {
                        job.symbols[i] |= (*v as u32) << (8 * k);
                    }
                    let mut v = dc.vals.iter();
                    for (i, count) in dc.bits.iter().enumerate() {
                        for j in 0..*count as usize {
                            job.symbols[DC_PLACE[i + 1] as usize + j] |= (*v.next()? as u32) << (16 + 8 * k);
                        }
                    }
                }
                return Some(job);
            }
            _ => {}
        }
    }
}

impl Job {
    /// Whole MCUs across and down.
    pub fn mcus(&self) -> (u16, u16) {
        let (h, v) = self.sampling.blocks();
        (self.width.div_ceil(8 * h), self.height.div_ceil(8 * v))
    }
    /// Size of the decoded picture: the file's, rounded up to whole MCUs.
    pub fn padded(&self) -> (usize, usize) {
        let ((h, v), (x, y)) = (self.sampling.blocks(), self.mcus());
        (x as usize * 8 * h as usize, y as usize * 8 * v as usize)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    /// A header with the standard tables (ITU T.81 annex K).
    fn standard(samp: u8) -> std::vec::Vec<u8> {
        let mut o = std::vec![0xff, 0xd8];
        for id in 0..2u8 {
            o.extend([0xff, 0xdb, 0, 67, id]);
            o.extend((0..64).map(|i| ZIGZAG[i] + 1 + 100 * id)); // natural order: entry n = n + 1
        }
        o.extend([0xff, 0xc0, 0, 17, 8, 0, 33, 0, 50, 3, 1, samp, 0, 2, 0x11, 1, 3, 0x11, 1]);
        let dc = [[0u8, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0]];
        let ac = [[0u8, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d], [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77]];
        for k in 0..2u8 {
            o.extend([0xff, 0xc4, 0, 31, k]);
            o.extend(dc[k as usize]);
            o.extend(0..12);
            o.extend([0xff, 0xc4, 0, 181, 0x10 | k]);
            o.extend(ac[k as usize]);
            o.extend((0..162).map(|i| i as u8 ^ (0x55 * k)));
        }
        o.extend([0xff, 0xda, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0, 0xaa]);
        o
    }

    #[test]
    fn encoder_tables_are_those_of_the_stock_firmware() {
        // user.bin 0x080921a4
        let c = encoder_codes();
        assert_eq!(c[..12], [0x4000_0000, 0x8000_4000, 0xa000_8000, 0xc000_b000, 0xc800_d000, 0xe000_f000, 0xf000_f800, 0xfa00_fd80, 0xfd80_ff82, 0xff40_ff83, 0xb000_c000, 0xe400_d800]);
        assert_eq!((c[130], c[150], c[159], c[160]), (0xff20_ff00, 0xff86_fff5, 0xfffe_fffe, 0));
        // multipliers and shifts at 0x08319136, 0x083193b6 for the same divisors
        for (q, m, s) in [(20u8, 3277, 16), (14, 2341, 15), (13, 2521, 15), (64, 2048, 17), (99, 2648, 18), (1, 2048, 11), (3, 2731, 13), (2, 2048, 12), (75, 3495, 18)] {
            assert_eq!(encoder_quant(&[[q; 64]; 2]), [(m << 4 | (s - 11)) * 0x1_0001; 64], "{q}");
        }
        // the second entry is the first column's middle
        let q = core::array::from_fn(|i| i as u8 + 1);
        assert_eq!(encoder_quant(&[q, q])[32] >> 16, (2u32.pow(17) + 16) / 33 << 4 | 6);
    }

    #[test]
    fn standard_tables_give_the_stock_register_values() {
        let file = standard(0x22);
        let j = parse(&file).unwrap();
        assert_eq!((j.width, j.height, j.sampling, j.mcus(), j.padded()), (50, 33, Sampling::S420, (4, 3), (64, 48)));
        assert_eq!(file[j.scan], 0xaa);
        // the stock firmware's built-in values for the standard tables (user.bin 0x081c22c0)
        assert_eq!(j.lengths, [0x7f80_7fe0, 0x7ff3_7ff7]);
        assert_eq!(j.codes[..16], [0, 0, 6, 0xe, 0x1e, 0x3e, 0x7e, 0xfe, 0x1fe, 0x3fe, 0x7fc, 0xff8, 0x1ff0, 0x3fe0, 0x7fc0, 0xff80]);
        assert_eq!(j.codes[16..32], [0, 2, 6, 0xe, 0x1e, 0x3e, 0x7e, 0xfe, 0x1fe, 0x3fe, 0x7fe, 0xffe, 0x1ffc, 0x3ff8, 0x7ff0, 0xffe0]);
        let ac_luma = [0, 0x100, 0x402, 0xc03, 0x1c06, 0x3b09, 0x7b0b, 0xfa0f, 0x1fa12, 0x3fa17, 0x7f91c, 0xff720, 0x1ff000, 0x3fe000, 0x7fc024, 0xfffe25];
        assert_eq!(j.codes[32..48], ac_luma);
        let ac_chroma = [0, 0x100, 0x402, 0xb03, 0x1b05, 0x3b09, 0x7a0d, 0xf910, 0x1fa14, 0x3fa1b, 0x7f920, 0xff724, 0x1ff000, 0x3fe028, 0x7fc329, 0xfffe2b];
        assert_eq!(j.codes[48..], ac_chroma);
    }

    #[test]
    fn symbols_and_quantisation_land_where_the_stock_puts_them() {
        let j = parse(&standard(0x21)).unwrap();
        assert_eq!(j.sampling, Sampling::S422);
        // DC lanes of the stock's table (user.bin 0x083a9bd4)
        let dc: std::vec::Vec<u32> = [3, 4, 6, 14, 26, 38, 50, 62, 74, 86, 98].iter().map(|i| j.symbols[*i] >> 16).collect();
        assert_eq!(dc, [0x100, 0x200, 0x301, 0x406, 0x507, 0x608, 0x709, 0x80a, 0x90b, 0xa00, 0xb00]);
        assert_eq!(j.symbols[5] & 0xffff, 0x5005);
        // the stock's order table (user.bin 0x0812a54b) starts 0, 32, 16, 48, 8, 40, 24, 56, 4, 36
        assert_eq!(j.quant[0], 1 | 33 << 16);
        assert_eq!(j.quant[1], 17 | 49 << 16);
        assert_eq!(j.quant[4], 5 | 37 << 16);
        assert_eq!(j.quant[32], 101 | 133 << 16);
    }

    #[test]
    fn a_film_frame_without_huffman_tables_gets_the_standard_ones() {
        let f = standard(0x22);
        let (from, to) = (2 + 2 * 69 + 19, f.len() - 15);
        assert_eq!((&f[from..from + 2], &f[to..to + 2]), (&[0xff, 0xc4][..], &[0xff, 0xda][..]));
        let (with, without) = (parse(&f).unwrap(), parse(&[&f[..from], &f[to..]].concat()).unwrap());
        assert_eq!((with.lengths, with.codes), (without.lengths, without.codes));
        assert_eq!((without.symbols[0] & 0xffff, without.symbols[161] & 0xffff), (0x0001, 0xfafa));
    }

    #[test]
    fn a_file_with_big_metadata_reads_like_one_without() {
        let plain = standard(0x22);
        let mut f = plain[..2].to_vec();
        f.extend([0xff, 0xe1, 0xff, 0xff]);
        f.extend([0xff; 0xfffd]);
        f.extend(&plain[2..]);
        let mut read = |at: u32, b: &mut [u8]| {
            let from = &f[f.len().min(at as usize)..];
            let n = from.len().min(b.len());
            b[..n].copy_from_slice(&from[..n]);
            n
        };
        let j = parse_file(&mut read, &mut [0; 2048]).unwrap();
        let p = parse(&plain).unwrap();
        assert_eq!((j.width, j.quant, j.symbols, j.scan), (p.width, p.quant, p.symbols, p.scan + 0x10001));
        assert!(parse_file(&mut read, &mut [0; 300]).is_none());
    }

    #[test]
    fn damaged_and_unsupported_files_are_refused() {
        let f = standard(0x22);
        for n in 0..f.len() - 1 {
            assert!(parse(&f[..n]).is_none(), "{n}");
        }
        let mut p = f.clone();
        let sof = p.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        p[sof + 1] = 0xc2;
        assert!(parse(&p).is_none());
        assert!(parse(&standard(0x24)).is_none());
    }
}
