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
        self.pf = 0x04;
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
                0x4015 => self.apu.read_status(),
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
                0x4000..=0x4013 | 0x4015 | 0x4017 => self.apu.write(addr, val),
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
    fn zero(&self) -> bool {
        self.nz == 0 || self.nz & 0x100 != 0
    }

    fn get_p(&self, b: u8) -> u8 {
        (self.nz as u8 & 0x80) | self.pf | 0x20 | b | (self.zero() as u8) << 1 | self.c
    }

    pub(crate) fn get_p_pub(&self) -> u8 {
        self.get_p(0)
    }

    fn set_p(&mut self, p: u8) {
        self.nz = if p & 2 != 0 { 0x100 | (p & 0x80) as u16 } else { ((p & 0x80) | (p & 0x80 == 0) as u8) as u16 };
        self.pf = p & 0x4c;
        self.c = p & 1;
    }

    /// Interrupt entry; kept out of line so the interpreter loop does not carry the P-register packing.
    #[inline(never)]
    fn interrupt(&mut self, vec: u16, b: u8) {
        let pc = self.pc;
        self.ram[0x100 + self.sp as usize] = (pc >> 8) as u8;
        self.ram[0x100 + self.sp.wrapping_sub(1) as usize] = pc as u8;
        let p = self.get_p(b);
        self.ram[0x100 + self.sp.wrapping_sub(2) as usize] = p;
        self.sp = self.sp.wrapping_sub(3);
        self.pf |= 0x04;
        let lo = self.cpu_read(vec) as u16;
        let hi = self.cpu_read(vec + 1) as u16;
        self.pc = lo | hi << 8;
    }

    /// Run until the cycle budget is used up. Returns the (non-positive) remainder, i.e. the overshoot.
    ///
    /// The registers live in locals for the duration of the call (memory/PPU accessors never look at them),
    /// which keeps the hot path out of the struct.
    #[allow(unused_assignments)]
    pub(crate) fn run_cpu(&mut self, budget: i32) -> i32 {
        let rem = self.run_cpu_inner(budget);
        // Everything the CPU consumed (including the overshoot into the next slice) is audio time.
        let used = (budget - rem).max(0) as u32;
        self.apu.run(used, &self.prg);
        rem
    }

    #[allow(unused_assignments)]
    fn run_cpu_inner(&mut self, mut budget: i32) -> i32 {
        const BASE: [u8; 8] = [6, 3, 2, 4, 5, 4, 4, 4]; // cc=01 read timing per bbb
        let mut pc = self.pc;
        let mut a = self.a;
        let mut x = self.x;
        let mut y = self.y;
        let mut sp = self.sp;
        let mut nz = self.nz; // N = bit 7, Z = (nz == 0 || bit 8)
        let mut cf = self.c;
        let mut pf = self.pf; // V, D, I

        macro_rules! fetch {
            () => {{
                let v = self.cpu_read(pc);
                pc = pc.wrapping_add(1);
                v
            }};
        }
        macro_rules! fetch16 {
            () => {{
                let lo = fetch!() as u16;
                let hi = fetch!() as u16;
                lo | hi << 8
            }};
        }
        macro_rules! push {
            ($v:expr) => {{
                let v: u8 = $v;
                self.ram[0x100 + sp as usize] = v;
                sp = sp.wrapping_sub(1);
            }};
        }
        macro_rules! pull {
            () => {{
                sp = sp.wrapping_add(1);
                self.ram[0x100 + sp as usize]
            }};
        }
        macro_rules! zero {
            () => {
                (nz == 0 || nz & 0x100 != 0)
            };
        }
        // Rare operations (interrupts, PHP, PLP, RTI) go through the out-of-line methods on `self`.
        macro_rules! store {
            () => {{
                self.pc = pc;
                self.sp = sp;
                self.nz = nz;
                self.c = cf;
                self.pf = pf;
            }};
        }
        macro_rules! load {
            () => {{
                pc = self.pc;
                sp = self.sp;
                nz = self.nz;
                cf = self.c;
                pf = self.pf;
            }};
        }
        macro_rules! interrupt {
            ($vec:expr, $b:expr) => {{
                store!();
                self.interrupt($vec, $b);
                load!();
            }};
        }
        macro_rules! set_p {
            ($p:expr) => {{
                let p: u8 = $p;
                self.set_p(p);
                nz = self.nz;
                pf = self.pf;
                cf = self.c;
            }};
        }
        macro_rules! adc {
            ($m:expr) => {{
                let m: u8 = $m;
                let sum = a as u16 + m as u16 + cf as u16;
                let r = sum as u8;
                pf = (pf & !0x40) | (((a ^ r) & (m ^ r) & 0x80) >> 1);
                cf = (sum >> 8) as u8;
                a = r;
                nz = r as u16;
            }};
        }
        macro_rules! cmp {
            ($r:expr, $m:expr) => {{
                let (r, m): (u8, u8) = ($r, $m);
                cf = (r >= m) as u8;
                nz = r.wrapping_sub(m) as u16;
            }};
        }
        macro_rules! asl {
            ($v:expr) => {{
                let v: u8 = $v;
                cf = v >> 7;
                let r = v << 1;
                nz = r as u16;
                r
            }};
        }
        macro_rules! lsr {
            ($v:expr) => {{
                let v: u8 = $v;
                cf = v & 1;
                let r = v >> 1;
                nz = r as u16;
                r
            }};
        }
        macro_rules! rol {
            ($v:expr) => {{
                let v: u8 = $v;
                let r = v << 1 | cf;
                cf = v >> 7;
                nz = r as u16;
                r
            }};
        }
        macro_rules! ror {
            ($v:expr) => {{
                let v: u8 = $v;
                let r = v >> 1 | cf << 7;
                cf = v & 1;
                nz = r as u16;
                r
            }};
        }
        // Effective address for the `bbb` field; returns (address, extra cycle on page cross).
        macro_rules! ea {
            ($bbb:expr, $yidx:expr) => {{
                let bbb: u8 = $bbb;
                match bbb {
                    0 => {
                        let z = fetch!().wrapping_add(x);
                        let lo = self.ram[z as usize] as u16;
                        let hi = self.ram[z.wrapping_add(1) as usize] as u16;
                        (lo | hi << 8, 0i32)
                    }
                    1 => (fetch!() as u16, 0i32),
                    2 => {
                        let p = pc;
                        pc = p.wrapping_add(1);
                        (p, 0i32)
                    }
                    3 => (fetch16!(), 0i32),
                    4 => {
                        let z = fetch!();
                        let lo = self.cpu_read(z as u16) as u16;
                        let hi = self.cpu_read(z.wrapping_add(1) as u16) as u16;
                        let base = lo | hi << 8;
                        let ad = base.wrapping_add(y as u16);
                        (ad, ((ad ^ base) >> 8 != 0) as i32)
                    }
                    5 => {
                        let z = fetch!();
                        let idx = if $yidx { y } else { x };
                        (z.wrapping_add(idx) as u16, 0i32)
                    }
                    _ => {
                        let base = fetch16!();
                        let idx = if bbb == 6 || $yidx { y } else { x };
                        let ad = base.wrapping_add(idx as u16);
                        (ad, ((ad ^ base) >> 8 != 0) as i32)
                    }
                }
            }};
        }

        while budget > 0 {
            if self.stall > 0 {
                budget -= self.stall;
                self.stall = 0;
                continue;
            }
            if self.nmi_pending {
                self.nmi_pending = false;
                interrupt!(0xfffa, 0);
                budget -= 7;
                continue;
            }
            if self.irq_line && pf & 0x04 == 0 {
                interrupt!(0xfffe, 0);
                budget -= 7;
                continue;
            }
            let op = fetch!();
            let mut cyc = 2i32;
            let aaa = op >> 5;
            let bbb = (op >> 2) & 7;
            match op {
                // ---- control flow / implied ----
                0x00 => {
                    pc = pc.wrapping_add(1);
                    interrupt!(0xfffe, 0x10);
                    cyc = 7;
                }
                0x20 => {
                    let t = fetch16!();
                    let ret = pc.wrapping_sub(1);
                    push!((ret >> 8) as u8);
                    push!(ret as u8);
                    pc = t;
                    cyc = 6;
                }
                0x40 => {
                    let p = pull!();
                    set_p!(p);
                    let lo = pull!() as u16;
                    let hi = pull!() as u16;
                    pc = lo | hi << 8;
                    cyc = 6;
                }
                0x60 => {
                    let lo = pull!() as u16;
                    let hi = pull!() as u16;
                    pc = (lo | hi << 8).wrapping_add(1);
                    cyc = 6;
                }
                0x4c => {
                    pc = fetch16!();
                    cyc = 3;
                }
                0x6c => {
                    let p = fetch16!();
                    let lo = self.cpu_read(p) as u16;
                    let hi = self.cpu_read((p & 0xff00) | (p.wrapping_add(1) & 0xff)) as u16;
                    pc = lo | hi << 8;
                    cyc = 5;
                }
                0x08 => {
                    store!();
                    let p = self.get_p(0x10);
                    push!(p);
                    cyc = 3;
                }
                0x28 => {
                    let p = pull!();
                    set_p!(p);
                    cyc = 4;
                }
                0x48 => {
                    push!(a);
                    cyc = 3;
                }
                0x68 => {
                    a = pull!();
                    nz = a as u16;
                    cyc = 4;
                }
                0x88 => {
                    y = y.wrapping_sub(1);
                    nz = y as u16;
                }
                0xa8 => {
                    y = a;
                    nz = a as u16;
                }
                0xc8 => {
                    y = y.wrapping_add(1);
                    nz = y as u16;
                }
                0xe8 => {
                    x = x.wrapping_add(1);
                    nz = x as u16;
                }
                0x8a => {
                    a = x;
                    nz = x as u16;
                }
                0x98 => {
                    a = y;
                    nz = y as u16;
                }
                0xaa => {
                    x = a;
                    nz = a as u16;
                }
                0xba => {
                    x = sp;
                    nz = sp as u16;
                }
                0xca => {
                    x = x.wrapping_sub(1);
                    nz = x as u16;
                }
                0x9a => sp = x,
                0x18 => cf = 0,
                0x38 => cf = 1,
                0x58 => pf &= !0x04,
                0x78 => pf |= 0x04,
                0xb8 => pf &= !0x40,
                0xd8 => pf &= !0x08,
                0xf8 => pf |= 0x08,
                0xea | 0x1a | 0x3a | 0x5a | 0x7a | 0xda | 0xfa => {}
                // ---- branches ----
                0x10 | 0x30 | 0x50 | 0x70 | 0x90 | 0xb0 | 0xd0 | 0xf0 => {
                    let off = fetch!() as i8;
                    let flag = match aaa >> 1 {
                        0 => nz & 0x80 != 0,
                        1 => pf & 0x40 != 0,
                        2 => cf != 0,
                        _ => zero!(),
                    };
                    if flag == (aaa & 1 != 0) {
                        let old = pc;
                        pc = old.wrapping_add(off as u16);
                        cyc = 3 + ((old ^ pc) >> 8 != 0) as i32;
                    }
                }
                // ---- unofficial NOPs with operands ----
                0x80 | 0x82 | 0x89 | 0xc2 | 0xe2 => {
                    pc = pc.wrapping_add(1);
                }
                0x04 | 0x44 | 0x64 => {
                    pc = pc.wrapping_add(1);
                    cyc = 3;
                }
                0x0c => {
                    pc = pc.wrapping_add(2);
                    cyc = 4;
                }
                0x14 | 0x34 | 0x54 | 0x74 | 0xd4 | 0xf4 => {
                    pc = pc.wrapping_add(1);
                    cyc = 4;
                }
                0x1c | 0x3c | 0x5c | 0x7c | 0xdc | 0xfc => {
                    let (_, pen) = ea!(7, false);
                    cyc = 4 + pen;
                }
                0xeb => {
                    let m = fetch!();
                    adc!(!m);
                }
                // ---- cc = 01: ALU group ----
                _ if op & 3 == 1 => {
                    let (addr, pen) = ea!(bbb, false);
                    if aaa == 4 {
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
                                a |= m;
                                nz = a as u16;
                            }
                            1 => {
                                a &= m;
                                nz = a as u16;
                            }
                            2 => {
                                a ^= m;
                                nz = a as u16;
                            }
                            3 => adc!(m),
                            5 => {
                                a = m;
                                nz = m as u16;
                            }
                            6 => cmp!(a, m),
                            _ => adc!(!m),
                        }
                        cyc = BASE[bbb as usize] as i32 + pen;
                    }
                }
                // ---- cc = 10: shifts, inc/dec, ldx/stx ----
                _ if op & 3 == 2 => {
                    let acc = bbb == 2;
                    if acc && aaa < 4 {
                        a = match aaa {
                            0 => asl!(a),
                            1 => rol!(a),
                            2 => lsr!(a),
                            _ => ror!(a),
                        };
                    } else if aaa == 4 {
                        // STX
                        let (addr, _) = ea!(bbb, true);
                        self.cpu_write(addr, x);
                        cyc = if bbb == 1 { 3 } else { 4 };
                    } else if aaa == 5 {
                        // LDX
                        let (addr, pen) = if bbb == 0 { ea!(2, false) } else { ea!(bbb, true) };
                        let m = self.cpu_read(addr);
                        x = m;
                        nz = m as u16;
                        cyc = match bbb {
                            0 => 2,
                            1 => 3,
                            _ => 4 + pen,
                        };
                    } else {
                        // read-modify-write
                        let (addr, _) = ea!(bbb, false);
                        let m = self.cpu_read(addr);
                        let r = match aaa {
                            0 => asl!(m),
                            1 => rol!(m),
                            2 => lsr!(m),
                            3 => ror!(m),
                            6 => {
                                let r = m.wrapping_sub(1);
                                nz = r as u16;
                                r
                            }
                            _ => {
                                let r = m.wrapping_add(1);
                                nz = r as u16;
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
                    let (addr, pen) = ea!(if bbb == 0 { 2 } else { bbb }, false);
                    match aaa {
                        1 => {
                            let m = self.cpu_read(addr);
                            pf = (pf & !0x40) | (m & 0x40);
                            nz = if a & m == 0 { 0x100 | (m & 0x80) as u16 } else { ((m & 0x80) | 1) as u16 };
                            cyc = if bbb == 1 { 3 } else { 4 };
                        }
                        4 => {
                            self.cpu_write(addr, y);
                            cyc = if bbb == 1 { 3 } else { 4 };
                        }
                        _ => {
                            let m = self.cpu_read(addr);
                            match aaa {
                                5 => {
                                    y = m;
                                    nz = m as u16;
                                }
                                6 => cmp!(y, m),
                                _ => cmp!(x, m),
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
                    let (addr, pen) = ea!(bbb, yi);
                    if bbb == 2 {
                        // immediate forms (ANC, ALR, ...): treat as 2-byte NOP
                    } else {
                        match aaa {
                            4 => {
                                self.cpu_write(addr, a & x);
                                cyc = match bbb {
                                    0 => 6,
                                    1 => 3,
                                    _ => 4,
                                };
                            }
                            5 => {
                                let m = self.cpu_read(addr);
                                a = m;
                                x = m;
                                nz = m as u16;
                                cyc = BASE[bbb as usize] as i32 + pen;
                            }
                            _ => {
                                let m = self.cpu_read(addr);
                                let r = match aaa {
                                    0 => {
                                        let r = asl!(m);
                                        a |= r;
                                        r
                                    }
                                    1 => {
                                        let r = rol!(m);
                                        a &= r;
                                        r
                                    }
                                    2 => {
                                        let r = lsr!(m);
                                        a ^= r;
                                        r
                                    }
                                    3 => {
                                        let r = ror!(m);
                                        adc!(r);
                                        r
                                    }
                                    6 => {
                                        let r = m.wrapping_sub(1);
                                        cmp!(a, r);
                                        r
                                    }
                                    _ => {
                                        let r = m.wrapping_add(1);
                                        adc!(!r);
                                        r
                                    }
                                };
                                if aaa < 3 {
                                    nz = a as u16;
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
        self.pc = pc;
        self.a = a;
        self.x = x;
        self.y = y;
        self.sp = sp;
        self.nz = nz;
        self.c = cf;
        self.pf = pf;
        budget
    }
}
