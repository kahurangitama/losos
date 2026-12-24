//! The variant of LZMA that the SC6531E unpacks in hardware (docs/LZMA_HW.md): the 13-byte `.lzma` header, lc = 0, lp = 0,
//! pb = 2, and literals that never use the matched mode. Ordinary `.lzma` files do not fit, so the packer is here too.
#![cfg_attr(not(test), no_std)]

mod pack;
pub use pack::pack;

/// lc = 0, lp = 0, pb = 2: the only setting seen in the stock firmware.
pub const PROPS: u8 = 0x5a;
/// Largest distance of a repeat, and the dictionary size in the header.
pub const WINDOW: usize = 1 << 18;
pub const HEADER: usize = 13;

const POS_STATES: usize = 4;
const STATES: usize = 12;
const SHORTEST: usize = 2;
const LONGEST: usize = SHORTEST + 8 + 8 + 256 - 1;

/// Unpacked size according to the header; `None` = not this variant.
pub fn unpacked_len(packed: &[u8]) -> Option<usize> {
    let h = packed.get(..HEADER)?;
    if h[0] != PROPS || h[9..13] != [0; 4] {
        return None;
    }
    Some(u32::from_le_bytes(h[5..9].try_into().ok()?) as usize)
}

struct Length {
    choice: [u16; 2],
    low: [[u16; 8]; POS_STATES],
    mid: [[u16; 8]; POS_STATES],
    high: [u16; 256],
}
impl Length {
    const NEW: Length = Length { choice: [1024; 2], low: [[1024; 8]; POS_STATES], mid: [[1024; 8]; POS_STATES], high: [1024; 256] };
}

/// The adaptive probabilities and what they are chosen by, the same on both sides.
struct Model {
    literal: [u16; 256],
    is_match: [[u16; POS_STATES]; STATES],
    is_rep: [u16; STATES],
    /// Not the newest distance; not the second; not the third.
    older: [[u16; STATES]; 3],
    rep_long: [[u16; POS_STATES]; STATES],
    slot: [[u16; 64]; 4],
    middle: [u16; 128],
    align: [u16; 16],
    match_len: Length,
    rep_len: Length,
    state: usize,
    reps: [usize; 4],
}
impl Model {
    const NEW: Model = Model {
        literal: [1024; 256],
        is_match: [[1024; POS_STATES]; STATES],
        is_rep: [1024; STATES],
        older: [[1024; STATES]; 3],
        rep_long: [[1024; POS_STATES]; STATES],
        slot: [[1024; 64]; 4],
        middle: [1024; 128],
        align: [1024; 16],
        match_len: Length::NEW,
        rep_len: Length::NEW,
        state: 0,
        reps: [0; 4],
    };
    fn after_literal(&mut self) {
        self.state = match self.state {
            0..=3 => 0,
            4..=9 => self.state - 3,
            s => s - 6,
        };
    }
    /// `early` when the last thing was a literal, `late` when it was a repeat.
    fn after(&mut self, early: usize, late: usize) {
        self.state = if self.state < 7 { early } else { late };
    }
    /// Make the `k`-th distance the newest.
    fn use_rep(&mut self, k: usize) {
        self.reps[..=k].rotate_right(1);
    }
}

struct Reader<'a> {
    src: &'a [u8],
    at: usize,
    range: u32,
    code: u32,
}
impl Reader<'_> {
    #[inline(always)]
    fn fill(&mut self) {
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.code = self.code << 8 | self.src.get(self.at).copied().unwrap_or(0) as u32;
            self.at += 1;
        }
    }
    #[inline(always)]
    fn bit(&mut self, p: &mut u16) -> usize {
        self.fill();
        let bound = (self.range >> 11) * *p as u32;
        if self.code < bound {
            self.range = bound;
            *p += (2048 - *p) >> 5;
            0
        } else {
            self.range -= bound;
            self.code -= bound;
            *p -= *p >> 5;
            1
        }
    }
    fn direct(&mut self, n: usize) -> usize {
        (0..n).fold(0, |r, _| {
            self.fill();
            self.range >>= 1;
            let one = self.code >= self.range;
            if one {
                self.code -= self.range;
            }
            r << 1 | one as usize
        })
    }
    #[inline(always)]
    fn tree<const N: usize>(&mut self, t: &mut [u16; N]) -> usize {
        let mut m = 1;
        while m < N {
            m = m << 1 | self.bit(&mut t[m]);
        }
        m - N
    }
    fn reverse(&mut self, t: &mut [u16], bits: usize) -> usize {
        let (mut m, mut r) = (1, 0);
        for i in 0..bits {
            let b = self.bit(&mut t[m]);
            m = m << 1 | b;
            r |= b << i;
        }
        r
    }
    fn length(&mut self, l: &mut Length, ps: usize) -> usize {
        SHORTEST
            + if self.bit(&mut l.choice[0]) == 0 {
                self.tree(&mut l.low[ps])
            } else if self.bit(&mut l.choice[1]) == 0 {
                8 + self.tree(&mut l.mid[ps])
            } else {
                16 + self.tree(&mut l.high)
            }
    }
}

/// Unpack all of `packed` to the start of `out`. `None` = not this variant, damaged, or `out` is too small.
#[inline(never)] // 3 KB of stack, only while it runs
pub fn unpack(packed: &[u8], out: &mut [u8]) -> Option<usize> {
    let size = unpacked_len(packed)?;
    let out = out.get_mut(..size)?;
    let first = packed.get(HEADER..HEADER + 5)?;
    let mut r = Reader { src: packed, at: HEADER + 5, range: !0, code: u32::from_be_bytes(first[1..].try_into().ok()?) };
    let m = &mut { Model::NEW };
    let mut at = 0;
    while at < size {
        // the range decoder reads at most the bytes the packer wrote
        if r.at > packed.len() {
            return None;
        }
        let ps = at % POS_STATES;
        if r.bit(&mut m.is_match[m.state][ps]) == 0 {
            out[at] = r.tree(&mut m.literal) as u8;
            at += 1;
            m.after_literal();
            continue;
        }
        let len;
        if r.bit(&mut m.is_rep[m.state]) == 0 {
            len = r.length(&mut m.match_len, ps);
            let slot = r.tree(&mut m.slot[(len - SHORTEST).min(3)]);
            let mut far = slot;
            if slot >= 4 {
                let bits = (slot >> 1) - 1;
                far = (2 | slot & 1) << bits;
                if slot < 14 {
                    far += r.reverse(&mut m.middle[far - slot..], bits);
                } else {
                    far += r.direct(bits - 4) << 4;
                    far += r.reverse(&mut m.align, 4);
                }
            }
            m.use_rep(3);
            m.reps[0] = far;
            m.after(7, 10);
        } else {
            if r.bit(&mut m.older[0][m.state]) == 0 {
                if r.bit(&mut m.rep_long[m.state][ps]) == 0 {
                    out[at] = out[at.checked_sub(m.reps[0] + 1)?];
                    at += 1;
                    m.after(9, 11);
                    continue;
                }
            } else {
                let k = if r.bit(&mut m.older[1][m.state]) == 0 { 1 } else { 2 + r.bit(&mut m.older[2][m.state]) };
                m.use_rep(k);
            }
            len = r.length(&mut m.rep_len, ps);
            m.after(8, 11);
        }
        let from = at.checked_sub(m.reps[0] + 1)?;
        if len > size - at {
            return None;
        }
        for i in 0..len {
            out[at + i] = out[from + i];
        }
        at += len;
    }
    (r.at <= packed.len()).then_some(size)
}
