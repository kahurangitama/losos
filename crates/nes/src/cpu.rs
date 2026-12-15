//! 6502 interpreter (official opcodes + common unofficial ones) and the CPU memory map.
use crate::Nes;

impl Nes {
    pub(crate) fn cpu_reset(&mut self) {
        self.a = 0;
        self.x = 0;
        self.y = 0;
        self.sp = 0xfd;
        self.nz = (1) as u16;
        self.c = 0;
        self.v = 0;
        self.d = 0;
        self.i = 1;
        self.nmi_pending = false;
        self.irq_line = false;
        self.pc = self.read16(0xfffc);
    }

    #[inline(always)]
    pub(crate) fn cpu_read(&mut self, addr: u16) -> u8 {
        match addr >> 13 {
            0 => self.ram[(addr & 0x7ff) as usize],
            1 => self.ppu_read_reg(addr & 7),
            2 => match addr {
                0x4016 => self.pad_read(0),
                0x4017 => self.pad_read(1),
                _ => 0,
            },
            3 => self.prg_ram[(addr & 0x1fff) as usize],
            n => unsafe { *self.prg[(n - 4) as usize].add((addr & 0x1fff) as usize) },
        }
    }

    #[inline(always)]
    pub(crate) fn cpu_write(&mut self, addr: u16, val: u8) {
        match addr >> 13 {
            0 => self.ram[(addr & 0x7ff) as usize] = val,
            1 => self.ppu_write_reg(addr & 7, val),
            2 => match addr {
                0x4014 => self.oam_dma(val),
                0x4016 => {
                    self.strobe = val & 1 != 0;
                    if self.strobe {
                        self.shift = self.pad;
                    }
                }
                _ => {}
            },
            3 => self.prg_ram[(addr & 0x1fff) as usize] = val,
            _ => self.mapper_write(addr, val),
        }
    }

    fn pad_read(&mut self, n: usize) -> u8 {
        if self.strobe {
            return (self.pad[n] & 1) | 0x40;
        }
        let bit = self.shift[n] & 1;
        self.shift[n] = (self.shift[n] >> 1) | 0x80;
        bit | 0x40
    }

    fn oam_dma(&mut self, page: u8) {
        let base = (page as u16) << 8;
        for i in 0..256u16 {
            let v = self.cpu_read(base + i);
            self.oam[(self.oam_addr.wrapping_add(i as u8)) as usize] = v;
        }
        self.stall += 513;
    }

    #[inline(always)]
    fn read16(&mut self, addr: u16) -> u16 {
        let lo = self.cpu_read(addr) as u16;
        let hi = self.cpu_read(addr.wrapping_add(1)) as u16;
        lo | hi << 8
    }

    #[inline(always)]
    fn fetch(&mut self) -> u8 {
        let v = self.cpu_read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    #[inline(always)]
    fn fetch16(&mut self) -> u16 {
        let lo = self.fetch() as u16;
        let hi = self.fetch() as u16;
        lo | hi << 8
    }

    #[inline(always)]
    fn push(&mut self, v: u8) {
        self.ram[0x100 + self.sp as usize] = v;
        self.sp = self.sp.wrapping_sub(1);
    }

    #[inline(always)]
    fn pull(&mut self) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        self.ram[0x100 + self.sp as usize]
    }

    #[inline(always)]
    fn zero(&self) -> bool {
        self.nz == 0 || self.nz & 0x100 != 0
    }

    fn get_p(&self, b: u8) -> u8 {
        (self.nz as u8 & 0x80) | self.v << 6 | 0x20 | b | self.d << 3 | self.i << 2 | (self.zero() as u8) << 1 | self.c
    }

    pub(crate) fn get_p_pub(&self) -> u8 {
        self.get_p(0)
    }

    fn set_p(&mut self, p: u8) {
        self.nz = if p & 2 != 0 { 0x100 | (p & 0x80) as u16 } else { ((p & 0x80) | (p & 0x80 == 0) as u8) as u16 };
        self.v = (p >> 6) & 1;
        self.d = (p >> 3) & 1;
        self.i = (p >> 2) & 1;
        self.c = p & 1;
    }

    fn interrupt(&mut self, vec: u16, b: u8) {
        let pc = self.pc;
        self.push((pc >> 8) as u8);
        self.push(pc as u8);
        let p = self.get_p(b);
        self.push(p);
        self.i = 1;
        self.pc = self.read16(vec);
    }

    #[inline(always)]
    fn adc(&mut self, m: u8) {
        let a = self.a;
        let sum = a as u16 + m as u16 + self.c as u16;
        let r = sum as u8;
        self.v = (((a ^ r) & (m ^ r)) >> 7) & 1;
        self.c = (sum >> 8) as u8;
        self.a = r;
        self.nz = (r) as u16;
    }

    #[inline(always)]
    fn cmp(&mut self, r: u8, m: u8) {
        self.c = (r >= m) as u8;
        self.nz = (r.wrapping_sub(m)) as u16;
    }

    #[inline(always)]
    fn asl(&mut self, v: u8) -> u8 {
        self.c = v >> 7;
        let r = v << 1;
        self.nz = r as u16;
        r
    }
    #[inline(always)]
    fn lsr(&mut self, v: u8) -> u8 {
        self.c = v & 1;
        let r = v >> 1;
        self.nz = r as u16;
        r
    }
    #[inline(always)]
    fn rol(&mut self, v: u8) -> u8 {
        let r = v << 1 | self.c;
        self.c = v >> 7;
        self.nz = (r) as u16;
        r
    }
    #[inline(always)]
    fn ror(&mut self, v: u8) -> u8 {
        let r = v >> 1 | self.c << 7;
        self.c = v & 1;
        self.nz = (r) as u16;
        r
    }

    /// Effective address for the `bbb` field of the cc=01 group (and the unofficial cc=11 group).
    /// Returns (address, extra cycle on page cross). `yidx` selects zp,Y / abs,Y in the x-indexed slots.
    #[inline(always)]
    fn ea(&mut self, bbb: u8, yidx: bool) -> (u16, i32) {
        match bbb {
            0 => {
                let z = self.fetch().wrapping_add(self.x);
                let lo = self.ram[z as usize] as u16;
                let hi = self.ram[z.wrapping_add(1) as usize] as u16;
                (lo | hi << 8, 0)
            }
            1 => (self.fetch() as u16, 0),
            2 => {
                let a = self.pc;
                self.pc = a.wrapping_add(1);
                (a, 0)
            }
            3 => (self.fetch16(), 0),
            4 => {
                let z = self.fetch();
                let lo = self.cpu_read(z as u16) as u16;
                let hi = self.cpu_read(z.wrapping_add(1) as u16) as u16;
                let base = lo | hi << 8;
                let a = base.wrapping_add(self.y as u16);
                (a, ((a ^ base) >> 8 != 0) as i32)
            }
            5 => {
                let z = self.fetch();
                let idx = if yidx { self.y } else { self.x };
                (z.wrapping_add(idx) as u16, 0)
            }
            6 | _ => {
                let base = self.fetch16();
                let idx = if bbb == 6 || yidx { self.y } else { self.x };
                let a = base.wrapping_add(idx as u16);
                (a, ((a ^ base) >> 8 != 0) as i32)
            }
        }
    }

    /// Run until the cycle budget is used up. Returns the (non-positive) remainder, i.e. the overshoot.
    pub(crate) fn run_cpu(&mut self, mut budget: i32) -> i32 {
        const BASE: [u8; 8] = [6, 3, 2, 4, 5, 4, 4, 4]; // cc=01 read timing per bbb
        while budget > 0 {
            if self.stall > 0 {
                budget -= self.stall;
                self.stall = 0;
                continue;
            }
            if self.nmi_pending {
                self.nmi_pending = false;
                self.interrupt(0xfffa, 0);
                budget -= 7;
                continue;
            }
            if self.irq_line && self.i == 0 {
                self.interrupt(0xfffe, 0);
                budget -= 7;
                continue;
            }
            let op = self.fetch();
            let mut cyc = 2i32;
            let aaa = op >> 5;
            let bbb = (op >> 2) & 7;
            match op {
                // ---- control flow / implied ----
                0x00 => {
                    self.pc = self.pc.wrapping_add(1);
                    self.interrupt(0xfffe, 0x10);
                    cyc = 7;
                }
                0x20 => {
                    let t = self.fetch16();
                    let ret = self.pc.wrapping_sub(1);
                    self.push((ret >> 8) as u8);
                    self.push(ret as u8);
                    self.pc = t;
                    cyc = 6;
                }
                0x40 => {
                    let p = self.pull();
                    self.set_p(p);
                    let lo = self.pull() as u16;
                    let hi = self.pull() as u16;
                    self.pc = lo | hi << 8;
                    cyc = 6;
                }
                0x60 => {
                    let lo = self.pull() as u16;
                    let hi = self.pull() as u16;
                    self.pc = (lo | hi << 8).wrapping_add(1);
                    cyc = 6;
                }
                0x4c => {
                    self.pc = self.fetch16();
                    cyc = 3;
                }
                0x6c => {
                    let p = self.fetch16();
                    let lo = self.cpu_read(p) as u16;
                    let hi = self.cpu_read((p & 0xff00) | (p.wrapping_add(1) & 0xff)) as u16;
                    self.pc = lo | hi << 8;
                    cyc = 5;
                }
                0x08 => {
                    let p = self.get_p(0x10);
                    self.push(p);
                    cyc = 3;
                }
                0x28 => {
                    let p = self.pull();
                    self.set_p(p);
                    cyc = 4;
                }
                0x48 => {
                    let a = self.a;
                    self.push(a);
                    cyc = 3;
                }
                0x68 => {
                    let a = self.pull();
                    self.a = a;
                    self.nz = (a) as u16;
                    cyc = 4;
                }
                0x88 => {
                    self.y = self.y.wrapping_sub(1);
                    self.nz = (self.y) as u16;
                }
                0xa8 => {
                    self.y = self.a;
                    self.nz = (self.a) as u16;
                }
                0xc8 => {
                    self.y = self.y.wrapping_add(1);
                    self.nz = (self.y) as u16;
                }
                0xe8 => {
                    self.x = self.x.wrapping_add(1);
                    self.nz = (self.x) as u16;
                }
                0x8a => {
                    self.a = self.x;
                    self.nz = (self.x) as u16;
                }
                0x98 => {
                    self.a = self.y;
                    self.nz = (self.y) as u16;
                }
                0xaa => {
                    self.x = self.a;
                    self.nz = (self.a) as u16;
                }
                0xba => {
                    self.x = self.sp;
                    self.nz = (self.sp) as u16;
                }
                0xca => {
                    self.x = self.x.wrapping_sub(1);
                    self.nz = (self.x) as u16;
                }
                0x9a => self.sp = self.x,
                0x18 => self.c = 0,
                0x38 => self.c = 1,
                0x58 => self.i = 0,
                0x78 => self.i = 1,
                0xb8 => self.v = 0,
                0xd8 => self.d = 0,
                0xf8 => self.d = 1,
                0xea | 0x1a | 0x3a | 0x5a | 0x7a | 0xda | 0xfa => {}
                // ---- branches ----
                0x10 | 0x30 | 0x50 | 0x70 | 0x90 | 0xb0 | 0xd0 | 0xf0 => {
                    let off = self.fetch() as i8;
                    let flag = match aaa >> 1 {
                        0 => self.nz & 0x80 != 0,
                        1 => self.v != 0,
                        2 => self.c != 0,
                        _ => self.zero(),
                    };
                    if flag == (aaa & 1 != 0) {
                        let old = self.pc;
                        self.pc = old.wrapping_add(off as u16);
                        cyc = 3 + ((old ^ self.pc) >> 8 != 0) as i32;
                    }
                }
                // ---- unofficial NOPs with operands ----
                0x80 | 0x82 | 0x89 | 0xc2 | 0xe2 => {
                    self.pc = self.pc.wrapping_add(1);
                }
                0x04 | 0x44 | 0x64 => {
                    self.pc = self.pc.wrapping_add(1);
                    cyc = 3;
                }
                0x0c => {
                    self.pc = self.pc.wrapping_add(2);
                    cyc = 4;
                }
                0x14 | 0x34 | 0x54 | 0x74 | 0xd4 | 0xf4 => {
                    self.pc = self.pc.wrapping_add(1);
                    cyc = 4;
                }
                0x1c | 0x3c | 0x5c | 0x7c | 0xdc | 0xfc => {
                    let (_, pen) = self.ea(7, false);
                    cyc = 4 + pen;
                }
                0xeb => {
                    let m = self.fetch();
                    self.adc(!m);
                }
                // ---- cc = 01: ALU group ----
                _ if op & 3 == 1 => {
                    let (addr, pen) = self.ea(bbb, false);
                    if aaa == 4 {
                        let a = self.a;
                        self.cpu_write(addr, a);
                        cyc = match bbb {
                            0 | 4 => 6,
                            1 => 3,
                            3 | 5 => 4,
                            _ => 5,
                        };
                    } else {
                        let m = self.cpu_read(addr);
                        match aaa {
                            0 => {
                                self.a |= m;
                                self.nz = (self.a) as u16;
                            }
                            1 => {
                                self.a &= m;
                                self.nz = (self.a) as u16;
                            }
                            2 => {
                                self.a ^= m;
                                self.nz = (self.a) as u16;
                            }
                            3 => self.adc(m),
                            5 => {
                                self.a = m;
                                self.nz = (m) as u16;
                            }
                            6 => {
                                let a = self.a;
                                self.cmp(a, m);
                            }
                            _ => self.adc(!m),
                        }
                        cyc = BASE[bbb as usize] as i32 + pen;
                    }
                }
                // ---- cc = 10: shifts, inc/dec, ldx/stx ----
                _ if op & 3 == 2 => {
                    let acc = bbb == 2;
                    if acc && aaa < 4 {
                        let a = self.a;
                        self.a = match aaa {
                            0 => self.asl(a),
                            1 => self.rol(a),
                            2 => self.lsr(a),
                            _ => self.ror(a),
                        };
                    } else if aaa == 4 {
                        // STX
                        let (addr, _) = self.ea(if bbb == 5 { 5 } else { bbb }, true);
                        let x = self.x;
                        self.cpu_write(addr, x);
                        cyc = if bbb == 1 { 3 } else { 4 };
                    } else if aaa == 5 {
                        // LDX
                        let (addr, pen) = if bbb == 0 { self.ea(2, false) } else { self.ea(bbb, true) };
                        let m = self.cpu_read(addr);
                        self.x = m;
                        self.nz = (m) as u16;
                        cyc = match bbb {
                            0 => 2,
                            1 => 3,
                            _ => 4 + pen,
                        };
                    } else {
                        // read-modify-write
                        let (addr, _) = self.ea(bbb, false);
                        let m = self.cpu_read(addr);
                        let r = match aaa {
                            0 => self.asl(m),
                            1 => self.rol(m),
                            2 => self.lsr(m),
                            3 => self.ror(m),
                            6 => {
                                let r = m.wrapping_sub(1);
                                self.nz = (r) as u16;
                                r
                            }
                            _ => {
                                let r = m.wrapping_add(1);
                                self.nz = (r) as u16;
                                r
                            }
                        };
                        self.cpu_write(addr, r);
                        cyc = match bbb {
                            1 => 5,
                            3 | 5 => 6,
                            _ => 7,
                        };
                    }
                }
                // ---- cc = 00: BIT, STY, LDY, CPY, CPX ----
                _ if op & 3 == 0 => {
                    let (addr, pen) = self.ea(if bbb == 0 { 2 } else { bbb }, false);
                    match aaa {
                        1 => {
                            let m = self.cpu_read(addr);
                            self.v = (m >> 6) & 1;
                            self.nz = if self.a & m == 0 { 0x100 | (m & 0x80) as u16 } else { ((m & 0x80) | 1) as u16 };
                            cyc = if bbb == 1 { 3 } else { 4 };
                        }
                        4 => {
                            let y = self.y;
                            self.cpu_write(addr, y);
                            cyc = if bbb == 1 { 3 } else { 4 };
                        }
                        _ => {
                            let m = self.cpu_read(addr);
                            match aaa {
                                5 => {
                                    self.y = m;
                                    self.nz = (m) as u16;
                                }
                                6 => {
                                    let y = self.y;
                                    self.cmp(y, m);
                                }
                                _ => {
                                    let x = self.x;
                                    self.cmp(x, m);
                                }
                            }
                            cyc = match bbb {
                                0 => 2,
                                1 => 3,
                                _ => 4 + pen,
                            };
                        }
                    }
                }
                // ---- cc = 11: unofficial combined ops ----
                _ => {
                    let yi = aaa == 4 || aaa == 5;
                    let (addr, pen) = self.ea(bbb, yi);
                    if bbb == 2 {
                        // immediate forms (ANC, ALR, ...): treat as 2-byte NOP
                    } else {
                        match aaa {
                            4 => {
                                let v = self.a & self.x;
                                self.cpu_write(addr, v);
                                cyc = match bbb {
                                    0 => 6,
                                    1 => 3,
                                    _ => 4,
                                };
                            }
                            5 => {
                                let m = self.cpu_read(addr);
                                self.a = m;
                                self.x = m;
                                self.nz = (m) as u16;
                                cyc = BASE[bbb as usize] as i32 + pen;
                            }
                            _ => {
                                let m = self.cpu_read(addr);
                                let r = match aaa {
                                    0 => {
                                        let r = self.asl(m);
                                        self.a |= r;
                                        r
                                    }
                                    1 => {
                                        let r = self.rol(m);
                                        self.a &= r;
                                        r
                                    }
                                    2 => {
                                        let r = self.lsr(m);
                                        self.a ^= r;
                                        r
                                    }
                                    3 => {
                                        let r = self.ror(m);
                                        self.adc(r);
                                        r
                                    }
                                    6 => {
                                        let r = m.wrapping_sub(1);
                                        let a = self.a;
                                        self.cmp(a, r);
                                        r
                                    }
                                    _ => {
                                        let r = m.wrapping_add(1);
                                        self.adc(!r);
                                        r
                                    }
                                };
                                if aaa < 3 {
                                    self.nz = (self.a) as u16;
                                }
                                self.cpu_write(addr, r);
                                cyc = match bbb {
                                    0 | 4 => 8,
                                    1 => 5,
                                    3 | 5 => 6,
                                    _ => 7,
                                };
                            }
                        }
                    }
                }
            }
            budget -= cyc;
        }
        budget
    }
}
