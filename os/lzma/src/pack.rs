//! The packer: hash chains and a look one byte ahead. Good enough to make data for the hardware; `xz` finds about 5 % more.
use super::*;

struct Writer<'a> {
    out: &'a mut [u8],
    at: usize,
    low: u64,
    range: u32,
    /// The byte held back because a carry may still change it, and how many 0xff follow it.
    held: u8,
    ones: usize,
    full: bool,
    started: bool,
}
impl Writer<'_> {
    fn put(&mut self, b: u8) {
        match self.out.get_mut(self.at) {
            Some(o) => *o = b,
            None => self.full = true,
        }
        self.at += 1;
    }
    fn shift(&mut self) {
        let carry = (self.low >> 32) as u8;
        if (self.low as u32) < 0xff00_0000 || carry != 0 {
            // the first byte of the stream is always 0
            let b = self.held.wrapping_add(carry);
            self.put(if self.started { b } else { 0 });
            self.started = true;
            for _ in 0..core::mem::take(&mut self.ones) {
                self.put(0xffu8.wrapping_add(carry));
            }
            self.held = (self.low >> 24) as u8;
        } else {
            self.ones += 1;
        }
        self.low = (self.low & 0x00ff_ffff) << 8;
    }
    fn bit(&mut self, p: &mut u16, b: usize) {
        let bound = (self.range >> 11) * *p as u32;
        if b == 0 {
            self.range = bound;
            *p += (2048 - *p) >> 5;
        } else {
            self.low += bound as u64;
            self.range -= bound;
            *p -= *p >> 5;
        }
        self.settle();
    }
    fn settle(&mut self) {
        while self.range < 1 << 24 {
            self.range <<= 8;
            self.shift();
        }
    }
    fn direct(&mut self, v: usize, n: usize) {
        for i in (0..n).rev() {
            self.range >>= 1;
            if v >> i & 1 != 0 {
                self.low += self.range as u64;
            }
            self.settle();
        }
    }
    fn tree(&mut self, t: &mut [u16], v: usize) {
        let mut m = 1;
        for i in (0..t.len().trailing_zeros()).rev() {
            let b = v >> i & 1;
            self.bit(&mut t[m], b);
            m = m << 1 | b;
        }
    }
    fn reverse(&mut self, t: &mut [u16], v: usize, bits: usize) {
        let mut m = 1;
        for i in 0..bits {
            let b = v >> i & 1;
            self.bit(&mut t[m], b);
            m = m << 1 | b;
        }
    }
    fn length(&mut self, l: &mut Length, len: usize, ps: usize) {
        let n = len - SHORTEST;
        self.bit(&mut l.choice[0], (n >= 8) as usize);
        if n < 8 {
            return self.tree(&mut l.low[ps], n);
        }
        self.bit(&mut l.choice[1], (n >= 16) as usize);
        if n < 16 {
            self.tree(&mut l.mid[ps], n - 8)
        } else {
            self.tree(&mut l.high, n - 16)
        }
    }
}

/// How many bytes at `at` repeat those `far + 1` before.
#[inline(never)]
fn same(data: &[u8], at: usize, far: usize) -> usize {
    if far >= at {
        return 0;
    }
    let from = at - far - 1;
    let most = LONGEST.min(data.len() - at);
    (0..most).take_while(|i| data[from + i] == data[at + i]).count()
}

struct Finder<'a> {
    head: &'a mut [u32],
    chain: &'a mut [u32],
    /// Bytes before this one are in the chains.
    next: usize,
    tries: usize,
}
impl Finder<'_> {
    fn slot(&self, d: &[u8], at: usize) -> usize {
        let v = d[at] as u32 | (d[at + 1] as u32) << 8 | (d[at + 2] as u32) << 16;
        (v.wrapping_mul(0x9e37_79b1) >> 8) as usize % self.head.len()
    }
    /// Longest repeat of what is at `at`, the nearest one of that length: (length, distance - 1).
    fn best(&mut self, d: &[u8], at: usize) -> (usize, usize) {
        while self.next < at {
            if self.next + 3 <= d.len() {
                let s = self.slot(d, self.next);
                self.chain[self.next % self.chain.len()] = self.head[s];
                self.head[s] = self.next as u32 + 1;
            }
            self.next += 1;
        }
        if at + 3 > d.len() {
            return (0, 0);
        }
        let (mut best, reach) = ((0, 0), self.chain.len().min(WINDOW));
        let mut from = self.head[self.slot(d, at)] as usize;
        for _ in 0..self.tries {
            if from == 0 || at - (from - 1) > reach {
                break;
            }
            let far = at - from;
            let n = same(d, at, far);
            if n > best.0 {
                best = (n, far);
                if at + n == d.len() || n == LONGEST {
                    break;
                }
            }
            let older = self.chain[(from - 1) % self.chain.len()] as usize;
            if older >= from {
                break;
            }
            from = older;
        }
        // three bytes from far away cost more than three literals
        if best.0 < 3 || best.0 == 3 && best.1 > 1 << 11 || best.0 == 4 && best.1 > 1 << 16 {
            return (0, 0);
        }
        best
    }
}

/// Pack `data` into `out`, header included; the length, or `None` when `out` is too small. `head` and `chain` are working
/// memory of any size but zero: repeats are looked for in the last `chain.len()` bytes, `tries` of them at each place.
pub fn pack(data: &[u8], out: &mut [u8], head: &mut [u32], chain: &mut [u32], tries: usize) -> Option<usize> {
    let header = out.get_mut(..HEADER)?;
    header[0] = PROPS;
    header[1..5].copy_from_slice(&(WINDOW as u32).to_le_bytes());
    header[5..].copy_from_slice(&(data.len() as u64).to_le_bytes());
    head.fill(0);
    let mut w = Writer { out, at: HEADER, low: 0, range: !0, held: 0, ones: 0, full: false, started: false };
    let mut find = Finder { head, chain, next: 0, tries };
    let m = &mut { Model::NEW };
    let mut at = 0;
    let mut ahead = None;
    while at < data.len() {
        let ps = at % POS_STATES;
        let new = ahead.take().unwrap_or_else(|| find.best(data, at));
        let (mut k, mut rep) = (0, 0);
        for (i, far) in m.reps.iter().enumerate() {
            let n = same(data, at, *far);
            if n > rep {
                (k, rep) = (i, n);
            }
        }
        // a known distance costs much less than a new one
        let use_rep = rep >= 2 && (rep + 1 >= new.0 || rep + 2 >= new.0 && new.1 >= 1 << 9 || rep + 3 >= new.0 && new.1 >= 1 << 15);
        let mut literal = !use_rep && new.0 == 0;
        if !use_rep && !literal && at + 1 < data.len() {
            // a longer one that starts at the next byte is worth a literal
            let next = find.best(data, at + 1);
            let nearer = next.1 >> 7 < new.1 || next.0 > new.0 + 1;
            let known = m.reps.iter().any(|far| same(data, at + 1, *far) + 1 >= new.0.max(3));
            if next.0 > new.0 && nearer || known {
                literal = true;
                ahead = Some(next);
            }
        }
        let state = m.state;
        if literal {
            if at > 0 && same(data, at, m.reps[0]) == 1 {
                w.bit(&mut m.is_match[state][ps], 1);
                w.bit(&mut m.is_rep[state], 1);
                w.bit(&mut m.older[0][state], 0);
                w.bit(&mut m.rep_long[state][ps], 0);
                m.after(9, 11);
            } else {
                w.bit(&mut m.is_match[state][ps], 0);
                w.tree(&mut m.literal, data[at] as usize);
                m.after_literal();
            }
            at += 1;
            continue;
        }
        w.bit(&mut m.is_match[state][ps], 1);
        w.bit(&mut m.is_rep[state], use_rep as usize);
        if use_rep {
            w.bit(&mut m.older[0][state], (k > 0) as usize);
            if k == 0 {
                w.bit(&mut m.rep_long[state][ps], 1);
            } else {
                w.bit(&mut m.older[1][state], (k > 1) as usize);
                if k > 1 {
                    w.bit(&mut m.older[2][state], k - 2);
                }
            }
            m.use_rep(k);
            w.length(&mut m.rep_len, rep, ps);
            m.after(8, 11);
            at += rep;
            continue;
        }
        let (len, far) = new;
        w.length(&mut m.match_len, len, ps);
        let bits = if far < 4 { 0 } else { far.ilog2() as usize - 1 };
        let slot = if far < 4 { far } else { 2 * (bits + 1) + (far >> bits & 1) };
        w.tree(&mut m.slot[(len - SHORTEST).min(3)], slot);
        if slot >= 4 {
            let base = (far >> bits) << bits;
            if slot < 14 {
                w.reverse(&mut m.middle[base - slot..], far - base, bits);
            } else {
                w.direct((far - base) >> 4, bits - 4);
                w.reverse(&mut m.align, far & 15, 4);
            }
        }
        m.use_rep(3);
        m.reps[0] = far;
        m.after(7, 10);
        at += len;
    }
    (0..5).for_each(|_| w.shift());
    (!w.full).then_some(w.at)
}
