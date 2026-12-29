//! Runs a function of the firmware (Thumb, ARMv5) as far as it is needed to see which functions outside of a range it calls, and with what.
//! Those are not run: `call` gets the address, r0 and r1 and gives r0 back. Nothing of the firmware reaches real hardware.

/// Why it did not get to the end.
#[derive(Debug, PartialEq)]
pub enum Stop {
    /// An instruction that is not known here.
    Unknown(u32, u16),
    /// Outside of the flash.
    Lost(u32),
    /// It goes on for too long.
    Long,
}

const HOME: u32 = 0xffff_fffe;
/// Enough to paint a whole screen pixel by pixel, as some drivers do at the end.
const STEPS: usize = if cfg!(test) { 100_000 } else { 8_000_000 };
const STACK: u32 = 0x5000_0000;

struct Cpu<'a> {
    flash: &'a [u8],
    r: [u32; 16],
    n: bool,
    z: bool,
    c: bool,
    v: bool,
    ram: std::collections::HashMap<u32, u8>,
}

impl Cpu<'_> {
    fn load(&self, a: u32, bytes: u32) -> u32 {
        (0..bytes).map(|i| {
            let a = a.wrapping_add(i);
            let b = self.ram.get(&a).copied().or_else(|| self.flash.get(a as usize).copied()).unwrap_or(0);
            (b as u32) << (8 * i)
        }).sum()
    }
    fn store(&mut self, a: u32, bytes: u32, v: u32) {
        (0..bytes).for_each(|i| { self.ram.insert(a.wrapping_add(i), (v >> (8 * i)) as u8); });
    }
    fn nz(&mut self, v: u32) -> u32 {
        (self.n, self.z) = (v >> 31 != 0, v == 0);
        v
    }
    fn add(&mut self, a: u32, b: u32, carry: bool) -> u32 {
        let wide = a as u64 + b as u64 + carry as u64;
        let r = wide as u32;
        self.c = wide >> 32 != 0;
        self.v = (!(a ^ b) & (a ^ r)) >> 31 != 0;
        self.nz(r)
    }
    fn sub(&mut self, a: u32, b: u32) -> u32 {
        self.add(a, !b, true)
    }
    fn shift(&mut self, kind: u16, a: u32, by: u32) -> u32 {
        // `by` is 1..=255 here, or 0 = nothing happens
        let r = match (kind, by) {
            (_, 0) => a,
            (0, 1..=32) => { self.c = a >> (32 - by) & 1 != 0; if by == 32 { 0 } else { a << by } }
            (1, 1..=32) => { self.c = a >> (by - 1) & 1 != 0; if by == 32 { 0 } else { a >> by } }
            (2, _) => { let by = by.min(32); self.c = (a as i32 >> (by - 1)) & 1 != 0; (a as i32 >> by.min(31)) as u32 }
            (3, _) => { let r = a.rotate_right(by & 31); self.c = r >> 31 != 0; r }
            _ => { self.c = false; 0 }
        };
        self.nz(r)
    }
    fn holds(&self, cond: u16) -> bool {
        let r = match cond >> 1 {
            0 => self.z,
            1 => self.c,
            2 => self.n,
            3 => self.v,
            4 => self.c && !self.z,
            5 => self.n == self.v,
            _ => !self.z && self.n == self.v,
        };
        r != (cond & 1 != 0)
    }
}

/// `at` is the address of the function with bit 0 set. Code in `inside` is run, all other is only told to `call`.
pub fn run(flash: &[u8], at: u32, args: [u32; 2], inside: core::ops::Range<u32>, mut call: impl FnMut(u32, u32, u32) -> u32) -> Result<u32, Stop> {
    let mut m = Cpu { flash, r: [0; 16], n: false, z: false, c: false, v: false, ram: Default::default() };
    (m.r[0], m.r[1], m.r[13], m.r[14]) = (args[0], args[1], STACK, HOME | 1);
    let mut pc = at & !1;
    for _ in 0..STEPS {
        if pc == HOME {
            return Ok(m.r[0]);
        }
        if pc as usize + 4 > flash.len() {
            return Err(Stop::Lost(pc));
        }
        let op = m.load(pc, 2) as u16;
        let here = pc;
        pc += 2;
        let (d, a, b) = (op as usize & 7, op as usize >> 3 & 7, op as usize >> 6 & 7);
        let imm5 = (op >> 6 & 31) as u32;
        let (d8, imm8) = (op as usize >> 8 & 7, (op & 255) as u32);
        let ahead = here.wrapping_add(4);
        // a jump out of the range is a call that does not come back here
        let mut go: Option<(u32, bool)> = None; // where to, and whether to come back
        match op >> 11 {
            0..=2 => {
                let by = if imm5 == 0 && op >> 11 != 0 { 32 } else { imm5 };
                m.r[d] = m.shift(op >> 11, m.r[a], by);
            }
            3 => {
                let y = if op & 0x400 != 0 { b as u32 } else { m.r[b] };
                m.r[d] = if op & 0x200 != 0 { m.sub(m.r[a], y) } else { m.add(m.r[a], y, false) };
            }
            4 => m.r[d8] = m.nz(imm8),
            5 => { m.sub(m.r[d8], imm8); }
            6 => m.r[d8] = m.add(m.r[d8], imm8, false),
            7 => m.r[d8] = m.sub(m.r[d8], imm8),
            8 if op & 0x400 == 0 => {
                let (x, y) = (m.r[d], m.r[a]);
                match op >> 6 & 15 {
                    0 => m.r[d] = m.nz(x & y),
                    1 => m.r[d] = m.nz(x ^ y),
                    2 => m.r[d] = m.shift(0, x, y & 255),
                    3 => m.r[d] = m.shift(1, x, y & 255),
                    4 => m.r[d] = m.shift(2, x, y & 255),
                    5 => { let c = m.c; m.r[d] = m.add(x, y, c) }
                    6 => { let c = m.c; m.r[d] = m.add(x, !y, c) }
                    7 => m.r[d] = m.shift(3, x, y & 255),
                    8 => { m.nz(x & y); }
                    9 => m.r[d] = m.sub(0, y),
                    10 => { m.sub(x, y); }
                    11 => { m.add(x, y, false); }
                    12 => m.r[d] = m.nz(x | y),
                    13 => m.r[d] = m.nz(x.wrapping_mul(y)),
                    14 => m.r[d] = m.nz(x & !y),
                    _ => m.r[d] = m.nz(!y),
                }
            }
            8 => {
                let (hd, hs) = (d | (op as usize >> 4 & 8), op as usize >> 3 & 15);
                let of = |m: &Cpu, i: usize| if i == 15 { ahead } else { m.r[i] };
                let (x, y) = (of(&m, hd), of(&m, hs));
                match op >> 8 & 3 {
                    0 | 2 => {
                        let v = if op >> 8 & 3 == 0 { x.wrapping_add(y) } else { y };
                        if hd == 15 { go = Some((v | 1, false)) } else { m.r[hd] = v }
                    }
                    1 => { m.sub(x, y); }
                    _ => go = Some((y, op & 0x80 != 0)),
                }
            }
            9 => m.r[d8] = m.load((ahead & !3) + imm8 * 4, 4),
            10 | 11 => {
                let at = m.r[a].wrapping_add(m.r[b]);
                match op >> 9 & 7 {
                    0 => m.store(at, 4, m.r[d]),
                    1 => m.store(at, 2, m.r[d]),
                    2 => m.store(at, 1, m.r[d]),
                    3 => m.r[d] = m.load(at, 1) as u8 as i8 as u32,
                    4 => m.r[d] = m.load(at, 4),
                    5 => m.r[d] = m.load(at, 2),
                    6 => m.r[d] = m.load(at, 1),
                    _ => m.r[d] = m.load(at, 2) as u16 as i16 as u32,
                }
            }
            12 => m.store(m.r[a].wrapping_add(imm5 * 4), 4, m.r[d]),
            13 => m.r[d] = m.load(m.r[a].wrapping_add(imm5 * 4), 4),
            14 => m.store(m.r[a].wrapping_add(imm5), 1, m.r[d]),
            15 => m.r[d] = m.load(m.r[a].wrapping_add(imm5), 1),
            16 => m.store(m.r[a].wrapping_add(imm5 * 2), 2, m.r[d]),
            17 => m.r[d] = m.load(m.r[a].wrapping_add(imm5 * 2), 2),
            18 => m.store(m.r[13].wrapping_add(imm8 * 4), 4, m.r[d8]),
            19 => m.r[d8] = m.load(m.r[13].wrapping_add(imm8 * 4), 4),
            20 => m.r[d8] = (ahead & !3) + imm8 * 4,
            21 => m.r[d8] = m.r[13].wrapping_add(imm8 * 4),
            22 | 23 if op & 0xff00 == 0xb000 => {
                let by = (op & 127) as u32 * 4;
                m.r[13] = if op & 0x80 != 0 { m.r[13].wrapping_sub(by) } else { m.r[13].wrapping_add(by) };
            }
            22 | 23 if op & 0xf600 == 0xb400 => {
                let load = op & 0x800 != 0;
                let list: Vec<usize> = (0..8).filter(|i| op >> i & 1 != 0).chain((op & 0x100 != 0).then_some(if load { 15 } else { 14 })).collect();
                if !load {
                    m.r[13] = m.r[13].wrapping_sub(list.len() as u32 * 4);
                }
                for (i, reg) in list.iter().enumerate() {
                    let at = m.r[13].wrapping_add(i as u32 * 4);
                    if !load { m.store(at, 4, m.r[*reg]) } else if *reg == 15 { go = Some((m.load(at, 4), false)) } else { m.r[*reg] = m.load(at, 4) }
                }
                if load {
                    m.r[13] = m.r[13].wrapping_add(list.len() as u32 * 4);
                }
            }
            24 | 25 => {
                for i in (0..8).filter(|i| op >> i & 1 != 0) {
                    let at = m.r[d8];
                    if op & 0x800 == 0 { m.store(at, 4, m.r[i]) } else { m.r[i] = m.load(at, 4) }
                    m.r[d8] = at.wrapping_add(4);
                }
            }
            26 | 27 if op >> 8 & 15 < 14 => {
                if m.holds(op >> 8 & 15) {
                    pc = ahead.wrapping_add((imm8 as u8 as i8 as i32 * 2) as u32);
                }
            }
            28 => go = Some((ahead.wrapping_add((((op & 0x7ff) as i32) << 21 >> 20) as u32) | 1, false)),
            30 => {
                let low = m.load(pc, 2) as u16;
                pc += 2;
                let to = ahead.wrapping_add((((op & 0x7ff) as i32) << 21 >> 9) as u32).wrapping_add((low & 0x7ff) as u32 * 2);
                match low >> 11 {
                    31 => go = Some((to | 1, true)),
                    29 => go = Some((to & !3, true)),
                    _ => return Err(Stop::Unknown(here, op)),
                }
            }
            _ => return Err(Stop::Unknown(here, op)),
        }
        if let Some((to, back)) = go {
            if to & 1 != 0 && (to & !1 == HOME || inside.contains(&(to & !1))) {
                if back {
                    m.r[14] = pc | 1;
                }
                pc = to & !1;
            } else {
                m.r[0] = call(to, m.r[0], m.r[1]);
                if !back {
                    pc = m.r[14] & !1;
                }
            }
        }
    }
    Err(Stop::Long)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(ops: &[u16]) -> Vec<u8> {
        ops.iter().flat_map(|o| o.to_le_bytes()).chain([0; 64]).collect()
    }

    #[test]
    fn loops_calls_and_returns() {
        // push {r4, lr}; movs r4, #3; 1: movs r0, r4; bl far; subs r4, #1; bne 1b; movs r0, #7; pop {r4, pc}
        let f = code(&[0xb510, 0x2403, 0x0020, 0xf000, 0xf87b, 0x3c01, 0xd1fa, 0x2007, 0xbd10]);
        let mut seen = vec![];
        let r = run(&f, 1, [0; 2], 0..0x40, |to, a, _| { seen.push((to, a)); 0 });
        assert_eq!((r, seen), (Ok(7), vec![(0x101, 3), (0x101, 2), (0x101, 1)]));
    }

    #[test]
    fn it_ends_whatever_the_code_is() {
        assert_eq!(run(&code(&[0xe7fe]), 1, [0; 2], 0..0x40, |_, _, _| 0), Err(Stop::Long));
        assert!(matches!(run(&code(&[0xde00]), 1, [0; 2], 0..0x40, |_, _, _| 0), Err(Stop::Unknown(0, 0xde00))));
        assert!(matches!(run(&[0; 8], 0x1001, [0; 2], 0..0x2000, |_, _, _| 0), Err(Stop::Lost(_))));
        // no bytes make it panic
        let mut n = 1u32;
        for _ in 0..3000 {
            let f: Vec<u8> = (0..256).map(|_| { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (n >> 24) as u8 }).collect();
            let _ = run(&f, 1, [n, n >> 3], 0..256, |_, _, _| n);
        }
    }
}
