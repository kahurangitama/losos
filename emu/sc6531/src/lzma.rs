//! Spreadtrum "modified" LZMA: raw stream, lc=0 lp=0 pb=2, literals never use matched mode.


struct Rc<'a> {
    src: &'a [u8],
    pos: usize,
    range: u32,
    code: u32,
}

impl<'a> Rc<'a> {
    fn new(src: &'a [u8]) -> Option<Rc<'a>> {
        if src.len() < 5 {
            return None;
        }
        let code = u32::from_be_bytes([src[1], src[2], src[3], src[4]]);
        Some(Rc { src, pos: 5, range: 0xffff_ffff, code })
    }
    #[inline]
    fn norm(&mut self) {
        if self.range < (1 << 24) {
            self.range <<= 8;
            let b = *self.src.get(self.pos).unwrap_or(&0) as u32;
            self.pos += 1;
            self.code = (self.code << 8) | b;
        }
    }
    #[inline]
    fn bit(&mut self, p: &mut u16) -> u32 {
        self.norm();
        let bound = (self.range >> 11) * (*p as u32);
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
    fn direct(&mut self, n: u32) -> u32 {
        let mut r: u32 = 0;
        for _ in 0..n {
            self.norm();
            self.range >>= 1;
            self.code = self.code.wrapping_sub(self.range);
            let t = 0u32.wrapping_sub(self.code >> 31);
            self.code = self.code.wrapping_add(self.range & t);
            r = (r << 1).wrapping_add(t.wrapping_add(1));
        }
        r
    }
    fn tree(&mut self, probs: &mut [u16], bits: u32) -> u32 {
        let mut m = 1usize;
        for _ in 0..bits {
            m = (m << 1) + self.bit(&mut probs[m]) as usize;
        }
        m as u32 - (1 << bits)
    }
    fn rtree(&mut self, probs: &mut [u16], bits: u32) -> u32 {
        let mut m = 1usize;
        let mut sym = 0;
        for i in 0..bits {
            let b = self.bit(&mut probs[m]);
            m = (m << 1) + b as usize;
            sym |= b << i;
        }
        sym
    }
}

struct LenDec {
    choice: u16,
    choice2: u16,
    low: [[u16; 8]; 16],
    mid: [[u16; 8]; 16],
    high: [u16; 256],
}
impl LenDec {
    fn new() -> LenDec {
        LenDec { choice: 1024, choice2: 1024, low: [[1024; 8]; 16], mid: [[1024; 8]; 16], high: [1024; 256] }
    }
    fn decode(&mut self, rc: &mut Rc, pos_state: usize) -> usize {
        if rc.bit(&mut self.choice) == 0 {
            return rc.tree(&mut self.low[pos_state], 3) as usize;
        }
        if rc.bit(&mut self.choice2) == 0 {
            return 8 + rc.tree(&mut self.mid[pos_state], 3) as usize;
        }
        16 + rc.tree(&mut self.high, 8) as usize
    }
}

/// Decode a chunk with the standard 13-byte LZMA header (props, dict size, u64 size).
/// Returns (decoded bytes up to `max_out`).
pub fn decode_with_header(src: &[u8], max_out: usize) -> Vec<u8> {
    if src.len() < 14 {
        return Vec::new();
    }
    let props = src[0] as usize;
    let size = u64::from_le_bytes(src[5..13].try_into().unwrap());
    let want = if size == u64::MAX { max_out } else { (size as usize).min(max_out) };
    decode(&src[13..], want, props)
}

/// Decode up to `out_len` bytes from a raw range-coded stream.
pub fn decode(src: &[u8], out_len: usize, props: usize) -> Vec<u8> {
    let lc = props % 9;
    let lp = (props / 9) % 5;
    let pb = props / 45;
    let mut out: Vec<u8> = Vec::with_capacity(out_len);
    let mut rc = match Rc::new(src) {
        Some(r) => r,
        None => return out,
    };
    let mut is_match = [[1024u16; 16]; 12];
    let mut is_rep = [1024u16; 12];
    let mut is_rep_g0 = [1024u16; 12];
    let mut is_rep_g1 = [1024u16; 12];
    let mut is_rep_g2 = [1024u16; 12];
    let mut is_rep0_long = [[1024u16; 16]; 12];
    let mut pos_slot = [[1024u16; 64]; 4];
    let mut spec_pos = [1024u16; 115];
    let mut align = [1024u16; 16];
    let mut len_dec = LenDec::new();
    let mut rep_len_dec = LenDec::new();
    let mut literal = vec![1024u16; 0x300usize << (lc + lp)];
    let (mut rep0, mut rep1, mut rep2, mut rep3) = (0usize, 0usize, 0usize, 0usize);
    let mut state = 0usize;
    let pb_mask = (1usize << pb) - 1;
    let lp_mask = (1usize << lp) - 1;

    while out.len() < out_len {
        if rc.pos > rc.src.len() + 8 {
            break;
        }
        let pos_state = out.len() & pb_mask;
        if rc.bit(&mut is_match[state][pos_state]) == 0 {
            let prev = if out.is_empty() { 0 } else { out[out.len() - 1] as usize };
            let base = 0x300 * (((out.len() & lp_mask) << lc) + (prev >> (8 - lc)));
            let mut sym = 1usize;
            while sym < 0x100 {
                sym = (sym << 1) | rc.bit(&mut literal[base + sym]) as usize;
            }
            out.push(sym as u8);
            state = if state < 4 { 0 } else if state < 10 { state - 3 } else { state - 6 };
            continue;
        }
        let len;
        if rc.bit(&mut is_rep[state]) == 0 {
            rep3 = rep2;
            rep2 = rep1;
            rep1 = rep0;
            len = len_dec.decode(&mut rc, pos_state);
            state = if state < 7 { 7 } else { 10 };
            let ls = if len < 4 { len } else { 3 };
            let slot = rc.tree(&mut pos_slot[ls], 6) as usize;
            if slot < 4 {
                rep0 = slot;
            } else {
                let nd = (slot >> 1) as u32 - 1;
                let mut d = (2 | (slot & 1)) << nd;
                if slot < 14 {
                    let base = d - slot;
                    d += rc.rtree(&mut spec_pos[base..], nd) as usize;
                } else {
                    d += (rc.direct(nd - 4) as usize) << 4;
                    d += rc.rtree(&mut align, 4) as usize;
                }
                rep0 = d;
            }
            if rep0 == 0xffff_ffff {
                break;
            }
        } else {
            if rc.bit(&mut is_rep_g0[state]) == 0 {
                if rc.bit(&mut is_rep0_long[state][pos_state]) == 0 {
                    // short rep
                    if rep0 >= out.len() {
                        break;
                    }
                    let b = out[out.len() - rep0 - 1];
                    out.push(b);
                    state = if state < 7 { 9 } else { 11 };
                    continue;
                }
            } else {
                let dist;
                if rc.bit(&mut is_rep_g1[state]) == 0 {
                    dist = rep1;
                } else {
                    if rc.bit(&mut is_rep_g2[state]) == 0 {
                        dist = rep2;
                    } else {
                        dist = rep3;
                        rep3 = rep2;
                    }
                    rep2 = rep1;
                }
                rep1 = rep0;
                rep0 = dist;
            }
            len = rep_len_dec.decode(&mut rc, pos_state);
            state = if state < 7 { 8 } else { 11 };
        }
        let len = len + 2;
        if rep0 >= out.len() {
            break;
        }
        for _ in 0..len {
            if out.len() >= out_len {
                break;
            }
            let b = out[out.len() - rep0 - 1];
            out.push(b);
        }
    }
    out
}
