//! SM83 interpreter. `step` executes one instruction (or interrupt entry) and returns its length in CPU clocks.
use crate::Gb;

const FZ: u8 = 0x80;
const FN: u8 = 0x40;
const FH: u8 = 0x20;
const FC: u8 = 0x10;

impl Gb {
    #[inline]
    fn fetch8(&mut self) -> u8 {
        let v = self.rd(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    #[inline]
    fn fetch16(&mut self) -> u16 {
        let lo = self.fetch8() as u16;
        let hi = self.fetch8() as u16;
        (hi << 8) | lo
    }

    #[inline]
    fn push16(&mut self, v: u16) {
        self.sp = self.sp.wrapping_sub(1);
        self.wr(self.sp, (v >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        self.wr(self.sp, v as u8);
    }

    #[inline]
    fn pop16(&mut self) -> u16 {
        let lo = self.rd(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        let hi = self.rd(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        (hi << 8) | lo
    }

    #[inline]
    fn set_hl(&mut self, v: u16) {
        self.r[4] = (v >> 8) as u8;
        self.r[5] = v as u8;
    }

    /// Operand `i` (0..7: B C D E H L (HL) A).
    #[inline]
    fn get(&mut self, i: u8) -> u8 {
        if i == 6 {
            let a = self.hl();
            self.rd(a)
        } else {
            self.r[i as usize]
        }
    }

    #[inline]
    fn put(&mut self, i: u8, v: u8) {
        if i == 6 {
            let a = self.hl();
            self.wr(a, v);
        } else {
            self.r[i as usize] = v;
        }
    }

    /// 16-bit register pair 0..3 = BC DE HL SP.
    #[inline]
    fn rr(&self, i: u8) -> u16 {
        match i {
            0 => self.bc(),
            1 => self.de(),
            2 => self.hl(),
            _ => self.sp,
        }
    }

    #[inline]
    fn set_rr(&mut self, i: u8, v: u16) {
        match i {
            0 => {
                self.r[0] = (v >> 8) as u8;
                self.r[1] = v as u8;
            }
            1 => {
                self.r[2] = (v >> 8) as u8;
                self.r[3] = v as u8;
            }
            2 => self.set_hl(v),
            _ => self.sp = v,
        }
    }

    #[inline]
    fn cond(&self, c: u8) -> bool {
        let f = self.r[6];
        match c & 3 {
            0 => f & FZ == 0,
            1 => f & FZ != 0,
            2 => f & FC == 0,
            _ => f & FC != 0,
        }
    }

    fn alu(&mut self, op: u8, v: u8) {
        let a = self.r[7];
        let c = (self.r[6] >> 4) & 1;
        match op {
            0 | 1 => {
                let cin = if op == 1 { c } else { 0 };
                let r = a as u16 + v as u16 + cin as u16;
                let h = (a & 0xf) + (v & 0xf) + cin > 0xf;
                self.r[6] = (if r as u8 == 0 { FZ } else { 0 }) | (if h { FH } else { 0 }) | (if r > 0xff { FC } else { 0 });
                self.r[7] = r as u8;
            }
            2 | 3 | 7 => {
                let cin = if op == 3 { c } else { 0 };
                let r = (a as i16) - (v as i16) - (cin as i16);
                let h = (a & 0xf) < (v & 0xf) + cin;
                self.r[6] = FN | (if r as u8 == 0 { FZ } else { 0 }) | (if h { FH } else { 0 }) | (if r < 0 { FC } else { 0 });
                if op != 7 {
                    self.r[7] = r as u8;
                }
            }
            4 => {
                let r = a & v;
                self.r[7] = r;
                self.r[6] = FH | if r == 0 { FZ } else { 0 };
            }
            5 => {
                let r = a ^ v;
                self.r[7] = r;
                self.r[6] = if r == 0 { FZ } else { 0 };
            }
            _ => {
                let r = a | v;
                self.r[7] = r;
                self.r[6] = if r == 0 { FZ } else { 0 };
            }
        }
    }

    fn inc8(&mut self, v: u8) -> u8 {
        let r = v.wrapping_add(1);
        self.r[6] = (self.r[6] & FC) | (if r == 0 { FZ } else { 0 }) | (if v & 0xf == 0xf { FH } else { 0 });
        r
    }

    fn dec8(&mut self, v: u8) -> u8 {
        let r = v.wrapping_sub(1);
        self.r[6] = (self.r[6] & FC) | FN | (if r == 0 { FZ } else { 0 }) | (if v & 0xf == 0 { FH } else { 0 });
        r
    }

    fn add_hl(&mut self, v: u16) {
        let hl = self.hl();
        let r = hl as u32 + v as u32;
        let h = (hl & 0xfff) + (v & 0xfff) > 0xfff;
        self.r[6] = (self.r[6] & FZ) | (if h { FH } else { 0 }) | (if r > 0xffff { FC } else { 0 });
        self.set_hl(r as u16);
    }

    /// SP + signed 8-bit (ADD SP,e and LD HL,SP+e): flags from the low byte.
    fn sp_plus(&mut self, e: u8) -> u16 {
        let sp = self.sp;
        let h = (sp & 0xf) + (e as u16 & 0xf) > 0xf;
        let c = (sp & 0xff) + e as u16 > 0xff;
        self.r[6] = (if h { FH } else { 0 }) | (if c { FC } else { 0 });
        sp.wrapping_add(e as i8 as u16)
    }

    fn daa(&mut self) {
        let mut a = self.r[7];
        let f = self.r[6];
        let mut c = f & FC;
        if f & FN == 0 {
            let mut adj = 0;
            if f & FH != 0 || a & 0xf > 9 {
                adj |= 6;
            }
            if c != 0 || a > 0x99 {
                adj |= 0x60;
                c = FC;
            }
            a = a.wrapping_add(adj);
        } else {
            let mut adj = 0;
            if f & FH != 0 {
                adj |= 6;
            }
            if c != 0 {
                adj |= 0x60;
            }
            a = a.wrapping_sub(adj);
        }
        self.r[7] = a;
        self.r[6] = (f & FN) | c | if a == 0 { FZ } else { 0 };
    }

    /// CB-prefixed rotate/shift `op` (0..7) on `v`; sets all flags.
    fn rot(&mut self, op: u8, v: u8) -> u8 {
        let c = (self.r[6] >> 4) & 1;
        let (r, co) = match op {
            0 => (v.rotate_left(1), v >> 7),
            1 => (v.rotate_right(1), v & 1),
            2 => ((v << 1) | c, v >> 7),
            3 => ((v >> 1) | (c << 7), v & 1),
            4 => (v << 1, v >> 7),
            5 => ((v >> 1) | (v & 0x80), v & 1),
            6 => (v.rotate_left(4), 0),
            _ => (v >> 1, v & 1),
        };
        self.r[6] = (if r == 0 { FZ } else { 0 }) | (co << 4);
        r
    }

    #[inline(always)]
    pub(crate) fn pending(&self) -> u8 {
        self.if_ & self.ie & 0x1f
    }

    pub(crate) fn step(&mut self) -> u32 {
        if self.special {
            if let Some(c) = self.step_special() {
                return c;
            }
        }
        if self.ime {
            let p = self.pending();
            if p != 0 {
                return self.interrupt(p);
            }
        }
        let op = self.fetch8();
        self.exec_op(op)
    }

    fn interrupt(&mut self, p: u8) -> u32 {
        let n = p.trailing_zeros() as u16;
        self.if_ &= !(1 << n);
        self.ime = false;
        let pc = self.pc;
        self.push16(pc);
        self.pc = 0x40 + n * 8;
        20
    }

    /// HALT (waiting, or woken) and the HALT bug. `None` = carry on with a normal instruction.
    #[cold]
    fn step_special(&mut self) -> Option<u32> {
        if self.halted {
            if self.pending() == 0 {
                // nothing can happen before the next event: skip to it
                return Some((self.deadline.saturating_sub(self.pend).max(4) + 3) & !3);
            }
            self.halted = false;
        }
        if self.halt_bug {
            // the byte after HALT is fetched twice: the first fetch does not advance PC
            self.halt_bug = false;
            self.special = false;
            if self.ime {
                let p = self.pending();
                if p != 0 {
                    return Some(self.interrupt(p));
                }
            }
            let op = self.rd(self.pc);
            return Some(self.exec_op_ni(op));
        }
        self.special = false;
        None
    }

    #[inline(always)]
    fn exec_op(&mut self, op: u8) -> u32 {
        match op {
            0x00 => 4,
            // LD rr,nn
            0x01 | 0x11 | 0x21 | 0x31 => {
                let v = self.fetch16();
                self.set_rr(op >> 4, v);
                12
            }
            0x02 => {
                let a = self.bc();
                self.wr(a, self.r[7]);
                8
            }
            0x12 => {
                let a = self.de();
                self.wr(a, self.r[7]);
                8
            }
            0x22 => {
                let a = self.hl();
                self.wr(a, self.r[7]);
                self.set_hl(a.wrapping_add(1));
                8
            }
            0x32 => {
                let a = self.hl();
                self.wr(a, self.r[7]);
                self.set_hl(a.wrapping_sub(1));
                8
            }
            0x0a => {
                let a = self.bc();
                self.r[7] = self.rd(a);
                8
            }
            0x1a => {
                let a = self.de();
                self.r[7] = self.rd(a);
                8
            }
            0x2a => {
                let a = self.hl();
                self.r[7] = self.rd(a);
                self.set_hl(a.wrapping_add(1));
                8
            }
            0x3a => {
                let a = self.hl();
                self.r[7] = self.rd(a);
                self.set_hl(a.wrapping_sub(1));
                8
            }
            // INC/DEC rr
            0x03 | 0x13 | 0x23 | 0x33 => {
                let i = op >> 4;
                let v = self.rr(i).wrapping_add(1);
                self.set_rr(i, v);
                8
            }
            0x0b | 0x1b | 0x2b | 0x3b => {
                let i = op >> 4;
                let v = self.rr(i).wrapping_sub(1);
                self.set_rr(i, v);
                8
            }
            // INC r / DEC r / LD r,n
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x34 | 0x3c => {
                let i = op >> 3;
                let v = self.get(i);
                let r = self.inc8(v);
                self.put(i, r);
                if i == 6 {
                    12
                } else {
                    4
                }
            }
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x35 | 0x3d => {
                let i = op >> 3;
                let v = self.get(i);
                let r = self.dec8(v);
                self.put(i, r);
                if i == 6 {
                    12
                } else {
                    4
                }
            }
            0x06 | 0x0e | 0x16 | 0x1e | 0x26 | 0x2e | 0x36 | 0x3e => {
                let v = self.fetch8();
                let i = op >> 3;
                self.put(i, v);
                if i == 6 {
                    12
                } else {
                    8
                }
            }
            0x07 => {
                let a = self.r[7];
                self.r[7] = a.rotate_left(1);
                self.r[6] = (a >> 7) << 4;
                4
            }
            0x0f => {
                let a = self.r[7];
                self.r[7] = a.rotate_right(1);
                self.r[6] = (a & 1) << 4;
                4
            }
            0x17 => {
                let a = self.r[7];
                let c = (self.r[6] >> 4) & 1;
                self.r[7] = (a << 1) | c;
                self.r[6] = (a >> 7) << 4;
                4
            }
            0x1f => {
                let a = self.r[7];
                let c = (self.r[6] >> 4) & 1;
                self.r[7] = (a >> 1) | (c << 7);
                self.r[6] = (a & 1) << 4;
                4
            }
            0x08 => {
                let a = self.fetch16();
                let sp = self.sp;
                self.wr(a, sp as u8);
                self.wr(a.wrapping_add(1), (sp >> 8) as u8);
                20
            }
            0x09 | 0x19 | 0x29 | 0x39 => {
                let v = self.rr(op >> 4);
                self.add_hl(v);
                8
            }
            0x10 => {
                // STOP: with KEY1 armed, switch CPU speed (CGB)
                self.fetch8();
                if self.cgb && self.key1_armed {
                    self.sync();
                    self.key1_armed = false;
                    self.speed ^= 1;
                    self.deadline = self.next_event();
                    return 4;
                }
                4
            }
            0x18 => {
                let e = self.fetch8() as i8;
                self.pc = self.pc.wrapping_add(e as u16);
                12
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let e = self.fetch8() as i8;
                if self.cond(op >> 3) {
                    self.pc = self.pc.wrapping_add(e as u16);
                    12
                } else {
                    8
                }
            }
            0x27 => {
                self.daa();
                4
            }
            0x2f => {
                self.r[7] = !self.r[7];
                self.r[6] |= FN | FH;
                4
            }
            0x37 => {
                self.r[6] = (self.r[6] & FZ) | FC;
                4
            }
            0x3f => {
                self.r[6] = (self.r[6] & FZ) | ((self.r[6] & FC) ^ FC);
                4
            }
            0x76 => {
                if !self.ime && self.pending() != 0 {
                    self.halt_bug = true;
                } else {
                    self.halted = true;
                }
                self.special = true;
                4
            }
            // LD r,r'
            0x40..=0x7f => {
                let v = self.get(op & 7);
                self.put((op >> 3) & 7, v);
                if op & 7 == 6 || (op >> 3) & 7 == 6 {
                    8
                } else {
                    4
                }
            }
            // ALU A,r
            0x80..=0xbf => {
                let v = self.get(op & 7);
                self.alu((op >> 3) & 7, v);
                if op & 7 == 6 {
                    8
                } else {
                    4
                }
            }
            // ALU A,n
            0xc6 | 0xce | 0xd6 | 0xde | 0xe6 | 0xee | 0xf6 | 0xfe => {
                let v = self.fetch8();
                self.alu((op >> 3) & 7, v);
                8
            }
            0xc0 | 0xc8 | 0xd0 | 0xd8 => {
                if self.cond(op >> 3) {
                    self.pc = self.pop16();
                    20
                } else {
                    8
                }
            }
            0xc9 => {
                self.pc = self.pop16();
                16
            }
            0xd9 => {
                self.pc = self.pop16();
                self.ime = true;
                16
            }
            0xc1 | 0xd1 | 0xe1 => {
                let v = self.pop16();
                self.set_rr((op >> 4) & 3, v);
                12
            }
            0xf1 => {
                let v = self.pop16();
                self.r[7] = (v >> 8) as u8;
                self.r[6] = v as u8 & 0xf0;
                12
            }
            0xc5 | 0xd5 | 0xe5 => {
                let v = self.rr((op >> 4) & 3);
                self.push16(v);
                16
            }
            0xf5 => {
                let v = self.af();
                self.push16(v);
                16
            }
            0xc2 | 0xca | 0xd2 | 0xda => {
                let a = self.fetch16();
                if self.cond(op >> 3) {
                    self.pc = a;
                    16
                } else {
                    12
                }
            }
            0xc3 => {
                self.pc = self.fetch16();
                16
            }
            0xe9 => {
                self.pc = self.hl();
                4
            }
            0xc4 | 0xcc | 0xd4 | 0xdc => {
                let a = self.fetch16();
                if self.cond(op >> 3) {
                    let pc = self.pc;
                    self.push16(pc);
                    self.pc = a;
                    24
                } else {
                    12
                }
            }
            0xcd => {
                let a = self.fetch16();
                let pc = self.pc;
                self.push16(pc);
                self.pc = a;
                24
            }
            0xc7 | 0xcf | 0xd7 | 0xdf | 0xe7 | 0xef | 0xf7 | 0xff => {
                let pc = self.pc;
                self.push16(pc);
                self.pc = (op & 0x38) as u16;
                16
            }
            0xe0 => {
                let a = 0xff00 | self.fetch8() as u16;
                self.wr(a, self.r[7]);
                12
            }
            0xf0 => {
                let a = 0xff00 | self.fetch8() as u16;
                self.r[7] = self.rd(a);
                12
            }
            0xe2 => {
                let a = 0xff00 | self.r[1] as u16;
                self.wr(a, self.r[7]);
                8
            }
            0xf2 => {
                let a = 0xff00 | self.r[1] as u16;
                self.r[7] = self.rd(a);
                8
            }
            0xea => {
                let a = self.fetch16();
                self.wr(a, self.r[7]);
                16
            }
            0xfa => {
                let a = self.fetch16();
                self.r[7] = self.rd(a);
                16
            }
            0xe8 => {
                let e = self.fetch8();
                self.sp = self.sp_plus(e);
                16
            }
            0xf8 => {
                let e = self.fetch8();
                let v = self.sp_plus(e);
                self.set_hl(v);
                12
            }
            0xf9 => {
                self.sp = self.hl();
                8
            }
            0xf3 => {
                self.ime = false;
                4
            }
            0xfb => {
                // interrupts are enabled after the *next* instruction: run it here (no interrupt can intervene)
                let next = self.rd(self.pc);
                let c = if next == 0xfb { 0 } else { self.step_after_ei() };
                if next != 0xf3 {
                    self.ime = true;
                }
                4 + c
            }
            0xcb => self.exec_cb(),
            // undefined opcodes: lock-up on hardware; treat as NOPs
            _ => 4,
        }
    }

    #[inline(never)]
    fn step_after_ei(&mut self) -> u32 {
        let op = self.fetch8();
        self.exec_op_ni(op)
    }

    /// Shared out-of-line copy of the interpreter for the rare paths (the hot loop has its own inlined one).
    #[inline(never)]
    fn exec_op_ni(&mut self, op: u8) -> u32 {
        self.exec_op(op)
    }

    fn exec_cb(&mut self) -> u32 {
        let op = self.fetch8();
        let i = op & 7;
        let hl = i == 6;
        let v = self.get(i);
        match op >> 6 {
            0 => {
                let r = self.rot((op >> 3) & 7, v);
                self.put(i, r);
                if hl {
                    16
                } else {
                    8
                }
            }
            1 => {
                let b = (op >> 3) & 7;
                self.r[6] = (self.r[6] & FC) | FH | if v & (1 << b) == 0 { FZ } else { 0 };
                if hl {
                    12
                } else {
                    8
                }
            }
            2 => {
                self.put(i, v & !(1 << ((op >> 3) & 7)));
                if hl {
                    16
                } else {
                    8
                }
            }
            _ => {
                self.put(i, v | (1 << ((op >> 3) & 7)));
                if hl {
                    16
                } else {
                    8
                }
            }
        }
    }
}
