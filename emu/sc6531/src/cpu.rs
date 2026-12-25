//! ARM926EJ-S (ARMv5TEJ) core: ARM + Thumb-1, DSP extensions, CP15 with full MMU.
use crate::soc::Soc;

pub const M_USR: u32 = 0x10;
pub const M_FIQ: u32 = 0x11;
pub const M_IRQ: u32 = 0x12;
pub const M_SVC: u32 = 0x13;
pub const M_ABT: u32 = 0x17;
pub const M_UND: u32 = 0x1b;
pub const M_SYS: u32 = 0x1f;

const F_N: u32 = 1 << 31;
const F_Z: u32 = 1 << 30;
const F_C: u32 = 1 << 29;
const F_V: u32 = 1 << 28;
const F_Q: u32 = 1 << 27;
const F_I: u32 = 1 << 7;
const F_F: u32 = 1 << 6;
const F_T: u32 = 1 << 5;

#[derive(Debug, Clone, Copy)]
pub struct Fault {
    pub fsr: u32,
    pub far: u32,
}
type R<T> = Result<T, Fault>;

#[derive(Clone, Copy, Default)]
struct TlbE {
    tag: u32, // va>>10 + 1 (0 = invalid)
    pa: u32,  // 1KB-aligned physical base
    dom: u8,
    ap: u8,
    sect: bool,
}
const TLB_N: usize = 4096;

pub struct Cpu {
    pub r: [u32; 16],
    pub cpsr: u32,
    spsr: [u32; 6],
    bank_sp: [u32; 6],
    bank_lr: [u32; 6],
    fiq_hi: [u32; 5],
    usr_hi: [u32; 5],
    // CP15
    pub c1: u32,
    pub ttb: u32,
    pub dacr: u32,
    pub dfsr: u32,
    pub ifsr: u32,
    pub far: u32,
    pub pid: u32,
    pub ctxid: u32,
    pub c15: u32,
    tlb: Vec<TlbE>,
    pub soc: Soc,
    pub halted: bool,
    jumped: bool,
    pub icount: u64,
    pub trace: bool,
    /// if non-zero, virtual time is not advanced beyond this (ns); used to pace GUI to wall-clock
    pub pace_limit_ns: u64,
    pub bkpt_hit: Option<u32>,
    pub watch: Vec<u32>,
    pub watch_budget: u32,
    pub watch_from_ns: u64,
    pub watch_dump: Vec<u32>,
    pub n_irq: u64,
    pub n_fiq: u64,
    pub first_from_ns: u64, // PCFIRST=us: log first execution of each flash pc after this time
    pub first_seen: std::collections::HashSet<u32>,
    pub bp_log: Vec<u32>, // PCBP=addr,...: print state whenever pc hits one of these
    pub hle_skip: Vec<(u32, u32, u32)>, // (pc, r0, next_pc): skip an instruction/call and fake its result
    pub hle_ret0: Vec<u32>, // functions stubbed to 'return 0' (PS/GSM L1 calls)
    pub regsets: Vec<(u32, usize, u32)>, // (pc, reg, value): debug HLE, force a register when pc is hit
    pub pokes: Vec<(u32, u32, u32)>, // (pc, phys addr, byte value)
    pub ring: Vec<u32>,
    pub ring_i: usize,
    pub ring_on: bool,
    pub ring_dump_at: Vec<u32>,
    pub funcs: std::collections::HashSet<u32>,
    pub funcs_seen: std::collections::HashSet<u32>,
    pub func_budget: u32,
}

fn mode_idx(m: u32) -> usize {
    match m & 0x1f {
        0x10 | 0x1f => 0,
        0x11 => 1,
        0x12 => 2,
        0x13 => 3,
        0x17 => 4,
        0x1b => 5,
        _ => 0,
    }
}

#[inline]
fn sat_add(a: i32, b: i32, q: &mut bool) -> i32 {
    match a.checked_add(b) {
        Some(v) => v,
        None => {
            *q = true;
            if a < 0 { i32::MIN } else { i32::MAX }
        }
    }
}
#[inline]
fn sat_sub(a: i32, b: i32, q: &mut bool) -> i32 {
    match a.checked_sub(b) {
        Some(v) => v,
        None => {
            *q = true;
            if a < 0 { i32::MIN } else { i32::MAX }
        }
    }
}

impl Cpu {
    pub fn new(soc: Soc) -> Cpu {
        Cpu {
            r: [0; 16],
            cpsr: M_SVC | F_I | F_F,
            spsr: [0; 6],
            bank_sp: [0; 6],
            bank_lr: [0; 6],
            fiq_hi: [0; 5],
            usr_hi: [0; 5],
            c1: 0x00090078,
            ttb: 0,
            dacr: 0,
            dfsr: 0,
            ifsr: 0,
            far: 0,
            pid: 0,
            ctxid: 0,
            c15: 0,
            tlb: vec![TlbE::default(); TLB_N],
            soc,
            halted: false,
            jumped: false,
            icount: 0,
            trace: false,
            pace_limit_ns: 0,
            bkpt_hit: None,
            watch: Vec::new(),
            watch_budget: 200,
            watch_from_ns: 0,
            watch_dump: Vec::new(),
            n_irq: 0,
            n_fiq: 0,
            first_from_ns: 0,
            first_seen: Default::default(),
            bp_log: Vec::new(),
            hle_skip: Vec::new(),
            hle_ret0: Vec::new(),
            regsets: Vec::new(),
            pokes: Vec::new(),
            ring: vec![0; 4096],
            ring_i: 0,
            ring_on: false,
            ring_dump_at: Vec::new(),
            funcs: Default::default(),
            funcs_seen: Default::default(),
            func_budget: 0,
        }
    }

    // ---------------------------------------------------------------- modes
    fn switch_mode(&mut self, new: u32) {
        let old = self.cpsr & 0x1f;
        if old == new {
            return;
        }
        let (oi, ni) = (mode_idx(old), mode_idx(new));
        self.bank_sp[oi] = self.r[13];
        self.bank_lr[oi] = self.r[14];
        if old == M_FIQ {
            for i in 0..5 {
                self.fiq_hi[i] = self.r[8 + i];
                self.r[8 + i] = self.usr_hi[i];
            }
        }
        if new == M_FIQ {
            for i in 0..5 {
                self.usr_hi[i] = self.r[8 + i];
                self.r[8 + i] = self.fiq_hi[i];
            }
        }
        self.r[13] = self.bank_sp[ni];
        self.r[14] = self.bank_lr[ni];
        self.cpsr = (self.cpsr & !0x1f) | new;
    }
    fn set_cpsr_full(&mut self, v: u32) {
        let m = v & 0x1f;
        self.switch_mode(m);
        self.cpsr = v;
    }
    #[inline]
    fn is_priv(&self) -> bool {
        (self.cpsr & 0x1f) != M_USR
    }
    fn get_spsr(&self) -> u32 {
        let m = self.cpsr & 0x1f;
        if m == M_USR || m == M_SYS { self.cpsr } else { self.spsr[mode_idx(m)] }
    }
    fn set_spsr(&mut self, v: u32) {
        let m = self.cpsr & 0x1f;
        if m != M_USR && m != M_SYS {
            self.spsr[mode_idx(m)] = v;
        }
    }
    fn user_reg_read(&self, n: usize) -> u32 {
        let m = self.cpsr & 0x1f;
        if (n >= 13 && m != M_USR && m != M_SYS) || (m == M_FIQ && n >= 8) {
            match n {
                13 => self.bank_sp[0],
                14 => self.bank_lr[0],
                _ => self.usr_hi[n - 8],
            }
        } else {
            self.r[n]
        }
    }
    fn user_reg_write(&mut self, n: usize, v: u32) {
        let m = self.cpsr & 0x1f;
        if (n >= 13 && m != M_USR && m != M_SYS) || (m == M_FIQ && n >= 8) {
            match n {
                13 => self.bank_sp[0] = v,
                14 => self.bank_lr[0] = v,
                _ => self.usr_hi[n - 8] = v,
            }
        } else {
            self.r[n] = v;
        }
    }

    pub fn reset(&mut self) {
        self.cpsr = M_SVC | F_I | F_F;
        self.r = [0; 16];
        self.c1 = 0x00090078;
        self.flush_tlb();
    }

    fn exception(&mut self, vec: u32, mode: u32, lr: u32, fiq_mask: bool) {
        let old = self.cpsr;
        self.switch_mode(mode);
        self.set_spsr(old);
        self.r[14] = lr;
        self.cpsr = (self.cpsr & !F_T) | F_I | if fiq_mask { F_F } else { 0 };
        let base = if self.c1 & (1 << 13) != 0 { 0xffff0000 } else { 0 };
        self.r[15] = base + vec;
        self.jumped = true;
    }

    // ---------------------------------------------------------------- MMU
    pub fn flush_tlb(&mut self) {
        for e in self.tlb.iter_mut() {
            e.tag = 0;
        }
    }

    fn walk(&mut self, va: u32, mva: u32, write: bool) -> R<TlbE> {
        let _ = write;
        let l1a = (self.ttb & 0xffffc000) | ((mva >> 20) << 2);
        let d1 = self.soc.phys_read32(l1a);
        let dom = ((d1 >> 5) & 0xf) as u8;
        let fault = |s: u32, d: u32| Fault { fsr: s | (d << 4), far: va };
        match d1 & 3 {
            2 => {
                let ap = ((d1 >> 10) & 3) as u8;
                let pa = (d1 & 0xfff00000) | (mva & 0x000ffc00);
                Ok(TlbE { tag: (mva >> 10) + 1, pa, dom, ap, sect: true })
            }
            1 | 3 => {
                let coarse = d1 & 3 == 1;
                let l2a = if coarse {
                    (d1 & 0xfffffc00) | (((mva >> 12) & 0xff) << 2)
                } else {
                    (d1 & 0xfffff000) | (((mva >> 10) & 0x3ff) << 2)
                };
                let d2 = self.soc.phys_read32(l2a);
                let t = (mva >> 10) + 1;
                match d2 & 3 {
                    1 => {
                        let sub = (mva >> 14) & 3;
                        let ap = ((d2 >> (4 + 2 * sub)) & 3) as u8;
                        let pa = (d2 & 0xffff0000) | (mva & 0xfc00);
                        Ok(TlbE { tag: t, pa, dom, ap, sect: false })
                    }
                    2 => {
                        let sub = (mva >> 10) & 3;
                        let ap = ((d2 >> (4 + 2 * sub)) & 3) as u8;
                        let pa = (d2 & 0xfffff000) | (mva & 0xc00);
                        Ok(TlbE { tag: t, pa, dom, ap, sect: false })
                    }
                    3 => {
                        let ap = ((d2 >> 4) & 3) as u8;
                        Ok(TlbE { tag: t, pa: d2 & 0xfffffc00, dom, ap, sect: false })
                    }
                    _ => Err(fault(0x7, dom as u32)),
                }
            }
            _ => Err(fault(0x5, 0)),
        }
    }

    #[inline]
    fn translate(&mut self, va: u32, write: bool) -> R<u32> {
        if self.c1 & 1 == 0 {
            return Ok(va);
        }
        let mva = if va < 0x0200_0000 { va | self.pid } else { va };
        let idx = ((mva >> 10) as usize) & (TLB_N - 1);
        let mut e = self.tlb[idx];
        if e.tag != (mva >> 10) + 1 {
            e = self.walk(va, mva, write)?;
            self.tlb[idx] = e;
        }
        // domain / permission check
        let d = (self.dacr >> (e.dom * 2)) & 3;
        match d {
            0 | 2 => {
                return Err(Fault { fsr: (if e.sect { 0x9 } else { 0xb }) | ((e.dom as u32) << 4), far: va });
            }
            3 => {}
            _ => {
                let privm = self.is_priv();
                let s = self.c1 & 0x100 != 0;
                let rr = self.c1 & 0x200 != 0;
                let ok = match e.ap {
                    0 => {
                        if write {
                            false
                        } else if privm {
                            s || rr
                        } else {
                            rr && !s
                        }
                    }
                    1 => privm,
                    2 => privm || !write,
                    _ => true,
                };
                if !ok {
                    return Err(Fault { fsr: (if e.sect { 0xd } else { 0xf }) | ((e.dom as u32) << 4), far: va });
                }
            }
        }
        Ok(e.pa | (mva & 0x3ff))
    }

    // ---------------------------------------------------------------- memory
    #[inline]
    fn rd32(&mut self, va: u32) -> R<u32> {
        let pa = self.translate(va, false)?;
        let v = self.soc.read(pa, 4);
        Ok(v.rotate_right((va & 3) * 8))
    }
    #[inline]
    fn rd16(&mut self, va: u32) -> R<u32> {
        let pa = self.translate(va, false)?;
        Ok(self.soc.read(pa, 2))
    }
    #[inline]
    fn rd8(&mut self, va: u32) -> R<u32> {
        let pa = self.translate(va, false)?;
        Ok(self.soc.read(pa, 1))
    }
    #[inline]
    fn wr32(&mut self, va: u32, v: u32) -> R<()> {
        let pa = self.translate(va, true)?;
        self.soc.write(pa & !3, 4, v);
        Ok(())
    }
    #[inline]
    fn wr16(&mut self, va: u32, v: u32) -> R<()> {
        let pa = self.translate(va, true)?;
        self.soc.write(pa & !1, 2, v & 0xffff);
        Ok(())
    }
    #[inline]
    fn wr8(&mut self, va: u32, v: u32) -> R<()> {
        let pa = self.translate(va, true)?;
        self.soc.write(pa, 1, v & 0xff);
        Ok(())
    }
    /// Debug read of virtual memory (no side-effect faults reported).
    pub fn peek32(&mut self, va: u32) -> Option<u32> {
        let pa = self.translate(va, false).ok()?;
        Some(self.soc.peek(pa))
    }

    // ---------------------------------------------------------------- CP15
    fn cp15_read(&mut self, crn: u32, crm: u32, op2: u32, rd15: bool) -> u32 {
        match crn {
            0 => match op2 {
                1 => 0x1d112112,
                2 => 0,
                _ => 0x41069265,
            },
            1 => match op2 {
                0 => self.c1,
                _ => 0,
            },
            2 => self.ttb,
            3 => self.dacr,
            5 => {
                if op2 == 0 { self.dfsr } else { self.ifsr }
            }
            6 => self.far,
            7 => {
                if rd15 { F_Z } else { 0 }
            }
            13 => {
                if op2 == 0 { self.pid } else { self.ctxid }
            }
            15 => self.c15,
            _ => {
                let _ = crm;
                0
            }
        }
    }
    fn cp15_write(&mut self, crn: u32, crm: u32, op2: u32, v: u32) {
        match crn {
            1 => {
                if op2 == 0 {
                    self.c1 = v;
                    self.flush_tlb();
                }
            }
            2 => {
                self.ttb = v;
                self.flush_tlb();
            }
            3 => {
                self.dacr = v;
            }
            5 => {
                if op2 == 0 { self.dfsr = v } else { self.ifsr = v }
            }
            6 => self.far = v,
            7 => {
                if crm == 0 && op2 == 4 || (crm == 8 && op2 == 2) {
                    self.halted = true;
                }
            }
            8 => self.flush_tlb(),
            13 => {
                if op2 == 0 {
                    self.pid = v & 0xfe000000;
                    self.flush_tlb();
                } else {
                    self.ctxid = v;
                }
            }
            15 => self.c15 = v,
            _ => {}
        }
    }

    // ---------------------------------------------------------------- exec
    pub fn thumb(&self) -> bool {
        self.cpsr & F_T != 0
    }

    #[inline]
    fn set_nz(&mut self, v: u32) {
        self.cpsr = (self.cpsr & !(F_N | F_Z)) | (v & F_N) | if v == 0 { F_Z } else { 0 };
    }
    #[inline]
    fn setc(&mut self, c: bool) {
        self.cpsr = (self.cpsr & !F_C) | if c { F_C } else { 0 };
    }

    fn cond(&self, c: u32) -> bool {
        let f = self.cpsr;
        let (n, z, cc, v) = (f & F_N != 0, f & F_Z != 0, f & F_C != 0, f & F_V != 0);
        match c {
            0 => z,
            1 => !z,
            2 => cc,
            3 => !cc,
            4 => n,
            5 => !n,
            6 => v,
            7 => !v,
            8 => cc && !z,
            9 => !cc || z,
            10 => n == v,
            11 => n != v,
            12 => !z && n == v,
            13 => z || n != v,
            _ => true,
        }
    }

    /// Branch (no interworking)
    #[inline]
    fn jump(&mut self, t: u32) {
        self.r[15] = t;
        self.jumped = true;
    }
    /// Branch with interworking (bit0 -> Thumb)
    fn jump_x(&mut self, t: u32) {
        if t & 1 != 0 {
            self.cpsr |= F_T;
            self.r[15] = t & !1;
        } else {
            self.cpsr &= !F_T;
            self.r[15] = t & !3;
        }
        self.jumped = true;
    }

    fn add_flags(&mut self, a: u32, b: u32, cin: u32) -> u32 {
        let r64 = a as u64 + b as u64 + cin as u64;
        let r = r64 as u32;
        let v = (!(a ^ b) & (a ^ r)) >> 31 != 0;
        self.cpsr = (self.cpsr & !(F_N | F_Z | F_C | F_V))
            | (r & F_N)
            | if r == 0 { F_Z } else { 0 }
            | if r64 >> 32 != 0 { F_C } else { 0 }
            | if v { F_V } else { 0 };
        r
    }
    fn sub_flags(&mut self, a: u32, b: u32, cin: u32) -> u32 {
        // a - b - (1-cin) = a + !b + cin
        self.add_flags(a, !b, cin)
    }

    /// Execute one step (one instruction / exception). Returns cycles used.
    pub fn step(&mut self) {
        // interrupts
        if self.soc.irq_pending() || self.soc.fiq_pending() {
            if self.halted {
                self.halted = false;
            }
            if self.soc.fiq_pending() && self.cpsr & F_F == 0 {
                let lr = self.r[15] + 4;
                self.n_fiq += 1;
                self.exception(0x1c, M_FIQ, lr, true);
                return;
            }
            if self.soc.irq_pending() && self.cpsr & F_I == 0 {
                let lr = self.r[15] + 4;
                self.n_irq += 1;
                self.exception(0x18, M_IRQ, lr, false);
                return;
            }
        }
        if self.halted {
            return;
        }
        self.icount += 1;
        self.soc.tick();
        let pc = self.r[15];
        if self.func_budget > 0 && self.funcs.contains(&pc) && self.funcs_seen.insert(pc) {
            self.func_budget -= 1;
            eprintln!("[first-call {:08x} lr={:08x} t={}us]", pc, self.r[14], self.soc.time_ns / 1000);
        }
        if self.ring_on {
            self.ring[self.ring_i & 4095] = pc;
            self.ring_i += 1;
            if !self.ring_dump_at.is_empty() && self.ring_dump_at.contains(&pc) && self.watch_budget > 0 {
                self.watch_budget -= 1;
                let n = 4000.min(self.ring_i);
                let v: Vec<String> = (0..n).map(|k| format!("{:x}", self.ring[(self.ring_i - n + k) & 4095])).collect();
                eprintln!("[ring before {:08x}: {}]", pc, v.join(" "));
            }
        }
        if !self.watch.is_empty() && self.watch_budget > 0 && self.soc.time_ns >= self.watch_from_ns && self.watch.contains(&pc) {
            self.watch_budget -= 1;
            eprintln!(
                "[watch {:08x} ic={} t={}us r0={:08x} r1={:08x} r2={:08x} r3={:08x} r4={:08x} r5={:08x} r6={:08x} r7={:08x} lr={:08x} sp={:08x}]",
                pc, self.icount, self.soc.time_ns / 1000, self.r[0], self.r[1], self.r[2], self.r[3], self.r[4], self.r[5], self.r[6], self.r[7], self.r[14], self.r[13]
            );
            if std::env::var("WSTR").is_ok() {
                for k in 0..2 {
                    let a = self.r[k];
                    let mut st = String::new();
                    for i in 0..24 {
                        match self.peek32(a & !3).map(|w| ((w >> (8 * (a & 3))) as u8, 0)) {
                            _ => {}
                        }
                        let b = self.peek32((a + i) & !3).map(|w| (w >> (8 * ((a + i) & 3))) as u8).unwrap_or(0);
                        if b == 0 { break; }
                        st.push(if (32..127).contains(&b) { b as char } else { '.' });
                    }
                    eprintln!("   r{}=\"{}\"", k, st);
                }
            }
            for a in self.watch_dump.clone() {
                let v: Vec<String> = (0..8).map(|i| self.peek32(a + i * 4).map_or("--------".to_string(), |v| format!("{:08x}", v))).collect();
                eprintln!("   [{:08x}] {}", a, v.join(" "));
            }
        }
        if self.first_from_ns != 0 && self.soc.time_ns >= self.first_from_ns && pc < 0x40_0000 && self.first_seen.insert(pc) {
            eprintln!("[first {:08x} t={}us cpsr={:08x} sp={:08x} lr={:08x}]", pc, self.soc.time_ns / 1000, self.cpsr, self.r[13], self.r[14]);
        }
        if !self.bp_log.is_empty() && self.bp_log.contains(&pc) {
            eprintln!("[bp {:08x} t={}us cpsr={:08x} sp={:08x} lr={:08x} r0={:08x} r1={:08x}]", pc, self.soc.time_ns / 1000, self.cpsr, self.r[13], self.r[14], self.r[0], self.r[1]);
        }
        if !self.hle_skip.is_empty() {
            if let Some(&(_, r0, next)) = self.hle_skip.iter().find(|h| h.0 == pc) {
                self.r[0] = r0;
                self.r[15] = next;
                return;
            }
        }
        if !self.hle_ret0.is_empty() && self.hle_ret0.contains(&pc) {
            let lr = self.r[14];
            self.r[0] = 0;
            if lr & 1 != 0 { self.cpsr |= F_T; } else { self.cpsr &= !F_T; }
            self.r[15] = lr & !1;
            return;
        }
        for k in 0..self.regsets.len() {
            if self.regsets[k].0 == pc {
                let (_, r, v) = self.regsets[k];
                self.r[r] = v;
            }
        }
        if !self.pokes.is_empty() {
            for k in 0..self.pokes.len() {
                if self.pokes[k].0 == pc {
                    let (_, a, v) = self.pokes[k];
                    self.soc.write(a, 1, v);
                }
            }
        }
        self.jumped = false;
        if self.cpsr & F_T != 0 {
            let pa = match self.translate(pc, false) {
                Ok(p) => p,
                Err(f) => return self.prefetch_abort(pc, f),
            };
            let op = self.soc.read(pa & !1, 2);
            if self.trace {
                self.trace_line(pc, op, true);
            }
            self.r[15] = pc + 4;
            match self.exec_thumb(op, pc) {
                Ok(()) => {
                    if !self.jumped {
                        self.r[15] = pc + 2;
                    }
                }
                Err(f) => self.data_abort(pc, f),
            }
        } else {
            let pa = match self.translate(pc, false) {
                Ok(p) => p,
                Err(f) => return self.prefetch_abort(pc, f),
            };
            let op = self.soc.read(pa & !3, 4);
            if self.trace {
                self.trace_line(pc, op, false);
            }
            self.r[15] = pc + 8;
            match self.exec_arm(op, pc) {
                Ok(()) => {
                    if !self.jumped {
                        self.r[15] = pc + 4;
                    }
                }
                Err(f) => self.data_abort(pc, f),
            }
        }
    }

    /// Run for roughly `n` instructions, servicing devices. Returns instructions executed.
    pub fn run(&mut self, n: u64) -> u64 {
        let start = self.icount;
        while self.icount - start < n {
            if self.pace_limit_ns != 0 && self.soc.time_ns >= self.pace_limit_ns {
                break;
            }
            for _ in 0..32 {
                if self.halted {
                    break;
                }
                self.soc.cur_pc = self.r[15];
                self.step();
            }
            self.soc.update();
            if self.halted {
                if self.soc.irq_pending() || self.soc.fiq_pending() {
                    self.halted = false;
                    continue;
                }
                // idle: skip to next event
                let now = self.soc.time_ns;
                let t = self.soc.next_event_ns().unwrap_or(now + 1_000_000).max(now + 1);
                if self.pace_limit_ns != 0 && t > self.pace_limit_ns {
                    // nothing to do until wall-clock catches up
                    self.soc.time_ns = self.soc.time_ns.max(self.pace_limit_ns);
                    break;
                }
                self.soc.time_ns = t;
                self.icount += 1;
                self.soc.update();
                if self.soc.irq_pending() || self.soc.fiq_pending() {
                    self.halted = false;
                }
            }
        }
        self.icount - start
    }

    fn trace_line(&self, pc: u32, op: u32, t: bool) {
        eprintln!(
            "{:08x}: {:0w$x} r0={:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} sp={:08x} lr={:08x} cpsr={:08x}",
            pc,
            op,
            self.r[0], self.r[1], self.r[2], self.r[3], self.r[4], self.r[5], self.r[6], self.r[7], self.r[8],
            self.r[9], self.r[10], self.r[11], self.r[13], self.r[14], self.cpsr,
            w = if t { 4 } else { 8 }
        );
    }

    fn data_abort(&mut self, pc: u32, f: Fault) {
        self.dfsr = f.fsr;
        self.far = f.far;
        self.soc.note_abort(pc, f.far, f.fsr, true);
        self.exception(0x10, M_ABT, pc + 8, false);
    }
    fn prefetch_abort(&mut self, pc: u32, f: Fault) {
        self.ifsr = f.fsr;
        self.soc.note_abort(pc, f.far, f.fsr, false);
        self.exception(0x0c, M_ABT, pc + 4, false);
    }
    fn undef(&mut self, pc: u32) {
        let t = self.thumb();
        self.soc.note_undef(pc);
        self.exception(0x04, M_UND, pc + if t { 2 } else { 4 }, false);
    }

    // shifter ------------------------------------------------------------
    fn shift_imm(&self, ty: u32, rm: u32, amt: u32) -> (u32, bool) {
        let c = self.cpsr & F_C != 0;
        match ty {
            0 => {
                if amt == 0 { (rm, c) } else { (rm << amt, (rm >> (32 - amt)) & 1 != 0) }
            }
            1 => {
                if amt == 0 { (0, rm >> 31 != 0) } else { (rm >> amt, (rm >> (amt - 1)) & 1 != 0) }
            }
            2 => {
                if amt == 0 {
                    (((rm as i32) >> 31) as u32, rm >> 31 != 0)
                } else {
                    (((rm as i32) >> amt) as u32, (rm >> (amt - 1)) & 1 != 0)
                }
            }
            _ => {
                if amt == 0 {
                    ((rm >> 1) | if c { 0x8000_0000 } else { 0 }, rm & 1 != 0)
                } else {
                    (rm.rotate_right(amt), (rm >> (amt - 1)) & 1 != 0)
                }
            }
        }
    }
    fn shift_reg(&self, ty: u32, rm: u32, amt: u32) -> (u32, bool) {
        let c = self.cpsr & F_C != 0;
        if amt == 0 {
            return (rm, c);
        }
        match ty {
            0 => {
                if amt < 32 {
                    (rm << amt, (rm >> (32 - amt)) & 1 != 0)
                } else if amt == 32 {
                    (0, rm & 1 != 0)
                } else {
                    (0, false)
                }
            }
            1 => {
                if amt < 32 {
                    (rm >> amt, (rm >> (amt - 1)) & 1 != 0)
                } else if amt == 32 {
                    (0, rm >> 31 != 0)
                } else {
                    (0, false)
                }
            }
            2 => {
                if amt < 32 {
                    (((rm as i32) >> amt) as u32, (rm >> (amt - 1)) & 1 != 0)
                } else {
                    (((rm as i32) >> 31) as u32, rm >> 31 != 0)
                }
            }
            _ => {
                let a = amt & 31;
                if a == 0 { (rm, rm >> 31 != 0) } else { (rm.rotate_right(a), (rm >> (a - 1)) & 1 != 0) }
            }
        }
    }

    fn alu(&mut self, opc: u32, s: bool, rd: usize, a: u32, b: u32, shc: bool) -> Option<u32> {
        // returns Some(result) to write to rd
        let cin = (self.cpsr & F_C != 0) as u32;
        let logic = |cpu: &mut Cpu, r: u32| {
            if s && rd != 15 {
                cpu.set_nz(r);
                cpu.setc(shc);
            }
            r
        };
        match opc {
            0 => Some(logic(self, a & b)),
            1 => Some(logic(self, a ^ b)),
            2 => Some(if s && rd != 15 { self.sub_flags(a, b, 1) } else { a.wrapping_sub(b) }),
            3 => Some(if s && rd != 15 { self.sub_flags(b, a, 1) } else { b.wrapping_sub(a) }),
            4 => Some(if s && rd != 15 { self.add_flags(a, b, 0) } else { a.wrapping_add(b) }),
            5 => Some(if s && rd != 15 { self.add_flags(a, b, cin) } else { a.wrapping_add(b).wrapping_add(cin) }),
            6 => Some(if s && rd != 15 { self.sub_flags(a, b, cin) } else { a.wrapping_sub(b).wrapping_sub(1 - cin) }),
            7 => Some(if s && rd != 15 { self.sub_flags(b, a, cin) } else { b.wrapping_sub(a).wrapping_sub(1 - cin) }),
            8 => {
                let r = a & b;
                self.set_nz(r);
                self.setc(shc);
                None
            }
            9 => {
                let r = a ^ b;
                self.set_nz(r);
                self.setc(shc);
                None
            }
            10 => {
                self.sub_flags(a, b, 1);
                None
            }
            11 => {
                self.add_flags(a, b, 0);
                None
            }
            12 => Some(logic(self, a | b)),
            13 => Some(logic(self, b)),
            14 => Some(logic(self, a & !b)),
            _ => Some(logic(self, !b)),
        }
    }

    fn msr(&mut self, field_mask: u32, spsr: bool, v: u32) {
        let mut mask = 0u32;
        if field_mask & 8 != 0 {
            mask |= 0xff000000;
        }
        if field_mask & 4 != 0 {
            mask |= 0x00ff0000;
        }
        if field_mask & 2 != 0 {
            mask |= 0x0000ff00;
        }
        if field_mask & 1 != 0 {
            mask |= 0x000000ff;
        }
        if spsr {
            let old = self.get_spsr();
            self.set_spsr((old & !mask) | (v & mask));
        } else {
            if !self.is_priv() {
                mask &= 0xff000000;
            }
            mask &= !F_T | 0; // T bit not changed by MSR in v5
            mask &= !0x20;
            let nv = (self.cpsr & !mask) | (v & mask);
            self.set_cpsr_full(nv);
        }
    }

    fn exec_arm(&mut self, op: u32, pc: u32) -> R<()> {
        let c = op >> 28;
        if c == 0xf {
            // unconditional space
            if op & 0x0e000000 == 0x0a000000 {
                // BLX imm
                let off = (((op << 8) as i32) >> 6) as u32 | ((op >> 23) & 2);
                self.r[14] = pc + 4;
                self.cpsr |= F_T;
                self.jump(pc.wrapping_add(8).wrapping_add(off));
            } else if op & 0x0d70f000 == 0x0550f000 {
                // PLD: nop
            } else {
                self.undef(pc);
            }
            return Ok(());
        }
        if !self.cond(c) {
            return Ok(());
        }
        let rn = ((op >> 16) & 15) as usize;
        let rd = ((op >> 12) & 15) as usize;
        match (op >> 25) & 7 {
            0 => {
                if op & 0x90 == 0x90 {
                    // multiply / extra load-store / swp
                    let sh = (op >> 5) & 3;
                    if sh == 0 {
                        if op & 0x0fc000f0 == 0x00000090 {
                            // MUL/MLA
                            let (rdm, rnm, rs, rm) = (rn, rd, ((op >> 8) & 15) as usize, (op & 15) as usize);
                            let mut v = self.r[rm].wrapping_mul(self.r[rs]);
                            if op & (1 << 21) != 0 {
                                v = v.wrapping_add(self.r[rnm]);
                            }
                            self.r[rdm] = v;
                            if op & (1 << 20) != 0 {
                                self.set_nz(v);
                            }
                        } else if op & 0x0f8000f0 == 0x00800090 {
                            let (rdhi, rdlo, rs, rm) = (rn, rd, ((op >> 8) & 15) as usize, (op & 15) as usize);
                            let signed = op & (1 << 22) != 0;
                            let mut v: u64 = if signed {
                                ((self.r[rm] as i32 as i64) * (self.r[rs] as i32 as i64)) as u64
                            } else {
                                self.r[rm] as u64 * self.r[rs] as u64
                            };
                            if op & (1 << 21) != 0 {
                                v = v.wrapping_add(((self.r[rdhi] as u64) << 32) | self.r[rdlo] as u64);
                            }
                            self.r[rdlo] = v as u32;
                            self.r[rdhi] = (v >> 32) as u32;
                            if op & (1 << 20) != 0 {
                                self.cpsr = (self.cpsr & !(F_N | F_Z))
                                    | ((v >> 63) as u32) << 31
                                    | if v == 0 { F_Z } else { 0 };
                            }
                        } else if op & 0x0fb000f0 == 0x01000090 {
                            // SWP/SWPB
                            let rm = (op & 15) as usize;
                            let addr = self.r[rn];
                            if op & (1 << 22) != 0 {
                                let t = self.rd8(addr)?;
                                self.wr8(addr, self.r[rm])?;
                                self.r[rd] = t;
                            } else {
                                let t = self.rd32(addr)?;
                                self.wr32(addr & !3, self.r[rm])?;
                                self.r[rd] = t;
                            }
                        } else {
                            self.undef(pc);
                        }
                        return Ok(());
                    }
                    // halfword / signed / dword
                    let l = op & (1 << 20) != 0;
                    let p = op & (1 << 24) != 0;
                    let u = op & (1 << 23) != 0;
                    let imm = op & (1 << 22) != 0;
                    let w = op & (1 << 21) != 0;
                    let off = if imm { ((op >> 4) & 0xf0) | (op & 0xf) } else { self.r[(op & 15) as usize] };
                    let base = self.r[rn];
                    let addr_off = if u { base.wrapping_add(off) } else { base.wrapping_sub(off) };
                    let addr = if p { addr_off } else { base };
                    let wb = !p || w;
                    if !l && sh >= 2 {
                        // LDRD (sh==2) / STRD (sh==3)
                        if sh == 2 {
                            let a = self.rd32(addr)?;
                            let b = self.rd32(addr.wrapping_add(4))?;
                            if wb && rn != rd {
                                self.r[rn] = addr_off;
                            }
                            self.r[rd] = a;
                            self.r[rd + 1] = b;
                        } else {
                            let (a, b) = (self.r[rd], self.r[rd + 1]);
                            self.wr32(addr, a)?;
                            self.wr32(addr.wrapping_add(4), b)?;
                            if wb {
                                self.r[rn] = addr_off;
                            }
                        }
                        return Ok(());
                    }
                    if l {
                        let v = match sh {
                            1 => self.rd16(addr)?,
                            2 => self.rd8(addr)? as i8 as i32 as u32,
                            _ => self.rd16(addr)? as i16 as i32 as u32,
                        };
                        if wb {
                            self.r[rn] = addr_off;
                        }
                        self.r[rd] = v;
                        if rd == 15 {
                            self.jump_x(v);
                        }
                    } else {
                        let v = self.r[rd];
                        self.wr16(addr, v)?;
                        if wb {
                            self.r[rn] = addr_off;
                        }
                    }
                    return Ok(());
                }
                // misc instructions (op = 10xx0)
                if op & 0x01900000 == 0x01000000 {
                    return self.exec_misc(op, pc);
                }
                // data processing, register
                let rm = (op & 15) as usize;
                let ty = (op >> 5) & 3;
                let (a, b, shc);
                if op & 0x10 == 0 {
                    let amt = (op >> 7) & 31;
                    a = self.r[rn];
                    let (v, cc) = self.shift_imm(ty, self.r[rm], amt);
                    b = v;
                    shc = cc;
                } else {
                    // register shift: PC reads +12
                    let rsv = self.r[((op >> 8) & 15) as usize] & 0xff;
                    let rmv = if rm == 15 { self.r[15] + 4 } else { self.r[rm] };
                    a = if rn == 15 { self.r[15] + 4 } else { self.r[rn] };
                    let (v, cc) = self.shift_reg(ty, rmv, rsv);
                    b = v;
                    shc = cc;
                }
                self.dataproc(op, rd, a, b, shc);
            }
            1 => {
                if op & 0x01900000 == 0x01000000 {
                    // MSR immediate
                    if op & 0x00200000 != 0 {
                        let imm = (op & 0xff).rotate_right(((op >> 8) & 15) * 2);
                        self.msr((op >> 16) & 15, op & (1 << 22) != 0, imm);
                    } else {
                        self.undef(pc);
                    }
                    return Ok(());
                }
                let imm = (op & 0xff).rotate_right(((op >> 8) & 15) * 2);
                let shc = if (op >> 8) & 15 == 0 { self.cpsr & F_C != 0 } else { imm >> 31 != 0 };
                let a = self.r[rn];
                self.dataproc(op, rd, a, imm, shc);
            }
            2 | 3 => {
                if op & 0x02000010 == 0x02000010 {
                    self.undef(pc);
                    return Ok(());
                }
                let l = op & (1 << 20) != 0;
                let p = op & (1 << 24) != 0;
                let u = op & (1 << 23) != 0;
                let byte = op & (1 << 22) != 0;
                let w = op & (1 << 21) != 0;
                let off = if op & (1 << 25) == 0 {
                    op & 0xfff
                } else {
                    let rm = self.r[(op & 15) as usize];
                    self.shift_imm((op >> 5) & 3, rm, (op >> 7) & 31).0
                };
                let base = self.r[rn];
                let ao = if u { base.wrapping_add(off) } else { base.wrapping_sub(off) };
                let addr = if p { ao } else { base };
                let wb = !p || w;
                if l {
                    let v = if byte { self.rd8(addr)? } else { self.rd32(addr)? };
                    if wb && rn != rd {
                        self.r[rn] = ao;
                    }
                    if rd == 15 {
                        self.jump_x(v);
                    } else {
                        self.r[rd] = v;
                    }
                } else {
                    let v = self.r[rd];
                    if byte {
                        self.wr8(addr, v)?
                    } else {
                        self.wr32(addr, v)?
                    }
                    if wb {
                        self.r[rn] = ao;
                    }
                }
            }
            4 => self.ldm_stm(op, rn)?,
            5 => {
                let off = (((op << 8) as i32) >> 6) as u32;
                if op & (1 << 24) != 0 {
                    self.r[14] = pc + 4;
                }
                let t = pc.wrapping_add(8).wrapping_add(off);
                self.jump(t);
            }
            6 => {
                // MCRR/MRRC (cp15 not valid for those on 926 beyond cache ops) -> ignore; LDC/STC undefined
                if op & 0x0fe00000 == 0x0c400000 {
                    if op & (1 << 20) != 0 {
                        self.r[rd] = 0;
                        self.r[rn] = 0;
                    }
                } else {
                    self.undef(pc);
                }
            }
            _ => {
                if op & (1 << 24) != 0 {
                    // SWI
                    self.soc.note_swi(pc, op & 0xffffff);
                    self.exception(0x08, M_SVC, pc + 4, false);
                } else if (op >> 8) & 15 == 15 && op & 0x10 != 0 {
                    // MRC / MCR cp15
                    let crn = (op >> 16) & 15;
                    let crm = op & 15;
                    let op2 = (op >> 5) & 7;
                    if op & (1 << 20) != 0 {
                        let v = self.cp15_read(crn, crm, op2, rd == 15);
                        if rd == 15 {
                            self.cpsr = (self.cpsr & 0x0fffffff) | (v & 0xf0000000);
                        } else {
                            self.r[rd] = v;
                        }
                    } else {
                        let v = if rd == 15 { pc + 8 } else { self.r[rd] };
                        self.cp15_write(crn, crm, op2, v);
                    }
                } else if (op >> 8) & 15 == 14 || (op >> 8) & 15 == 15 {
                    // other cp14/cp15 CDP: ignore
                } else {
                    self.undef(pc);
                }
            }
        }
        Ok(())
    }

    fn dataproc(&mut self, op: u32, rd: usize, a: u32, b: u32, shc: bool) {
        let opc = (op >> 21) & 15;
        let s = op & (1 << 20) != 0;
        let r = self.alu(opc, s, rd, a, b, shc);
        if let Some(v) = r {
            if rd == 15 {
                if s {
                    let sp = self.get_spsr();
                    self.set_cpsr_full(sp);
                    let t = if self.thumb() { v & !1 } else { v & !3 };
                    self.jump(t);
                } else {
                    self.jump(v & !3);
                }
            } else {
                self.r[rd] = v;
            }
        } else if rd == 15 && s && (8..12).contains(&opc) {
            // TST/CMP with Rd=15 and S: undefined-ish; ignore
        }
    }

    fn exec_misc(&mut self, op: u32, pc: u32) -> R<()> {
        let rd = ((op >> 12) & 15) as usize;
        let rm = (op & 15) as usize;
        let sub = (op >> 4) & 15;
        match sub {
            0 => {
                if op & (1 << 21) != 0 {
                    let v = self.r[rm];
                    self.msr((op >> 16) & 15, op & (1 << 22) != 0, v);
                } else {
                    self.r[rd] = if op & (1 << 22) != 0 { self.get_spsr() } else { self.cpsr };
                }
            }
            1 => {
                if op & 0x0ff000f0 == 0x01200010 {
                    let t = self.r[rm];
                    self.jump_x(t);
                } else if op & 0x0ff000f0 == 0x01600010 {
                    self.r[rd] = self.r[rm].leading_zeros();
                } else {
                    self.undef(pc);
                }
            }
            2 => {
                let t = self.r[rm];
                self.jump_x(t);
            } // BXJ
            3 => {
                let t = self.r[rm];
                self.r[14] = pc + 4;
                self.jump_x(t);
            }
            5 => {
                let rn = ((op >> 16) & 15) as usize;
                let (a, b) = (self.r[rm] as i32, self.r[rn] as i32);
                let mut q = false;
                let r = match (op >> 21) & 3 {
                    0 => sat_add(a, b, &mut q),
                    1 => sat_sub(a, b, &mut q),
                    2 => {
                        let d = sat_add(b, b, &mut q);
                        sat_add(a, d, &mut q)
                    }
                    _ => {
                        let d = sat_add(b, b, &mut q);
                        sat_sub(a, d, &mut q)
                    }
                };
                if q {
                    self.cpsr |= F_Q;
                }
                self.r[rd] = r as u32;
            }
            7 => {
                // BKPT
                self.bkpt_hit = Some(pc);
                self.soc.note_swi(pc, 0xbad000 | (op & 0xf));
                self.exception(0x0c, M_ABT, pc + 4, false);
            }
            _ => {
                // DSP multiplies (bit7=1, bit4=0)
                if sub & 9 == 8 {
                    let rdh = ((op >> 16) & 15) as usize;
                    let rn = rd;
                    let rs = ((op >> 8) & 15) as usize;
                    let x = op & 0x20 != 0;
                    let y = op & 0x40 != 0;
                    let half = |v: u32, hi: bool| -> i32 { if hi { (v >> 16) as i16 as i32 } else { v as i16 as i32 } };
                    match (op >> 21) & 3 {
                        0 => {
                            let p = half(self.r[rm], x).wrapping_mul(half(self.r[rs], y));
                            let a = self.r[rn] as i32;
                            let (r, o) = p.overflowing_add(a);
                            if o {
                                self.cpsr |= F_Q;
                            }
                            self.r[rdh] = r as u32;
                        }
                        1 => {
                            let p = ((self.r[rm] as i32 as i64 * half(self.r[rs], y) as i64) >> 16) as i32;
                            if !x {
                                let (r, o) = p.overflowing_add(self.r[rn] as i32);
                                if o {
                                    self.cpsr |= F_Q;
                                }
                                self.r[rdh] = r as u32;
                            } else {
                                self.r[rdh] = p as u32;
                            }
                        }
                        2 => {
                            let p = half(self.r[rm], x) as i64 * half(self.r[rs], y) as i64;
                            let acc = ((self.r[rdh] as u64) << 32) | self.r[rn] as u64;
                            let v = (acc as i64).wrapping_add(p) as u64;
                            self.r[rn] = v as u32;
                            self.r[rdh] = (v >> 32) as u32;
                        }
                        _ => {
                            self.r[rdh] = half(self.r[rm], x).wrapping_mul(half(self.r[rs], y)) as u32;
                        }
                    }
                } else {
                    self.undef(pc);
                }
            }
        }
        Ok(())
    }

    fn ldm_stm(&mut self, op: u32, rn: usize) -> R<()> {
        let list = op & 0xffff;
        let l = op & (1 << 20) != 0;
        let p = op & (1 << 24) != 0;
        let u = op & (1 << 23) != 0;
        let s = op & (1 << 22) != 0;
        let w = op & (1 << 21) != 0;
        let n = list.count_ones();
        let base = self.r[rn];
        let (start, newbase) = if u {
            (if p { base.wrapping_add(4) } else { base }, base.wrapping_add(4 * n))
        } else {
            (
                if p { base.wrapping_sub(4 * n) } else { base.wrapping_sub(4 * n).wrapping_add(4) },
                base.wrapping_sub(4 * n),
            )
        };
        let user_regs = s && !(l && list & 0x8000 != 0);
        if l {
            let mut vals = [0u32; 16];
            let mut addr = start;
            for i in 0..16 {
                if list & (1 << i) != 0 {
                    vals[i] = self.rd32(addr & !3)?;
                    addr = addr.wrapping_add(4);
                }
            }
            if w && list & (1 << rn) == 0 {
                self.r[rn] = newbase;
            }
            for i in 0..15 {
                if list & (1 << i) != 0 {
                    if user_regs {
                        self.user_reg_write(i, vals[i]);
                    } else {
                        self.r[i] = vals[i];
                    }
                }
            }
            if list & 0x8000 != 0 {
                if s {
                    let sp = self.get_spsr();
                    self.set_cpsr_full(sp);
                    let t = if self.thumb() { vals[15] & !1 } else { vals[15] & !3 };
                    self.jump(t);
                } else {
                    self.jump_x(vals[15]);
                }
            }
        } else {
            let mut addr = start;
            // first pass to detect aborts before writeback (stores are done in order)
            for i in 0..16 {
                if list & (1 << i) != 0 {
                    let v = if user_regs { self.user_reg_read(i) } else { self.r[i] };
                    let v = if i == 15 { self.r[15] } else { v };
                    self.wr32(addr & !3, v)?;
                    addr = addr.wrapping_add(4);
                }
            }
            if w {
                self.r[rn] = newbase;
            }
        }
        Ok(())
    }

    // ---------------------------------------------------------------- Thumb
    fn exec_thumb(&mut self, op: u32, pc: u32) -> R<()> {
        let rd = (op & 7) as usize;
        let rs = ((op >> 3) & 7) as usize;
        match op >> 11 {
            0..=2 => {
                // shift by immediate
                let ty = op >> 11;
                let amt = (op >> 6) & 31;
                let (v, c) = self.shift_imm(ty, self.r[rs], amt);
                self.r[rd] = v;
                self.set_nz(v);
                self.setc(c);
            }
            3 => {
                let imm = op & (1 << 10) != 0;
                let sub = op & (1 << 9) != 0;
                let b = if imm { (op >> 6) & 7 } else { self.r[((op >> 6) & 7) as usize] };
                let a = self.r[rs];
                self.r[rd] = if sub { self.sub_flags(a, b, 1) } else { self.add_flags(a, b, 0) };
            }
            4 => {
                let rd = ((op >> 8) & 7) as usize;
                let v = op & 0xff;
                self.r[rd] = v;
                self.set_nz(v);
            }
            5 => {
                let rd = ((op >> 8) & 7) as usize;
                self.sub_flags(self.r[rd], op & 0xff, 1);
            }
            6 => {
                let rd = ((op >> 8) & 7) as usize;
                self.r[rd] = self.add_flags(self.r[rd], op & 0xff, 0);
            }
            7 => {
                let rd = ((op >> 8) & 7) as usize;
                self.r[rd] = self.sub_flags(self.r[rd], op & 0xff, 1);
            }
            8 => {
                if op & 0x0400 == 0 {
                    // ALU
                    let o = (op >> 6) & 15;
                    let (a, b) = (self.r[rd], self.r[rs]);
                    let cin = (self.cpsr & F_C != 0) as u32;
                    let c0 = self.cpsr & F_C != 0;
                    let res: Option<u32> = match o {
                        0 => Some(a & b),
                        1 => Some(a ^ b),
                        2 | 3 | 4 | 7 => {
                            let ty = match o {
                                2 => 0,
                                3 => 1,
                                4 => 2,
                                _ => 3,
                            };
                            let (v, c) = self.shift_reg(ty, a, b & 0xff);
                            self.setc(if b & 0xff == 0 { c0 } else { c });
                            Some(v)
                        }
                        5 => Some(self.add_flags(a, b, cin)),
                        6 => Some(self.sub_flags(a, b, cin)),
                        8 => {
                            self.set_nz(a & b);
                            None
                        }
                        9 => Some(self.sub_flags(0, b, 1)),
                        10 => {
                            self.sub_flags(a, b, 1);
                            None
                        }
                        11 => {
                            self.add_flags(a, b, 0);
                            None
                        }
                        12 => Some(a | b),
                        13 => Some(a.wrapping_mul(b)),
                        14 => Some(a & !b),
                        _ => Some(!b),
                    };
                    if let Some(v) = res {
                        self.r[rd] = v;
                        if !matches!(o, 5 | 6 | 9) {
                            self.set_nz(v);
                        } else {
                            self.set_nz(v);
                        }
                        // logic ops other than shifts leave C unchanged (fine)
                    }
                } else {
                    // hi register ops
                    let rd = (((op >> 4) & 8) | (op & 7)) as usize;
                    let rs = ((op >> 3) & 15) as usize;
                    match (op >> 8) & 3 {
                        0 => {
                            let v = self.r[rd].wrapping_add(self.r[rs]);
                            if rd == 15 { self.jump(v & !1) } else { self.r[rd] = v }
                        }
                        1 => {
                            self.sub_flags(self.r[rd], self.r[rs], 1);
                        }
                        2 => {
                            let v = self.r[rs];
                            if rd == 15 { self.jump(v & !1) } else { self.r[rd] = v }
                        }
                        _ => {
                            let t = self.r[rs];
                            if op & 0x80 != 0 {
                                self.r[14] = (pc + 2) | 1;
                            }
                            self.jump_x(t);
                        }
                    }
                }
            }
            9 => {
                let rd = ((op >> 8) & 7) as usize;
                let addr = (self.r[15] & !3).wrapping_add((op & 0xff) << 2);
                self.r[rd] = self.rd32(addr)?;
            }
            10 | 11 => {
                // register offset
                let ro = ((op >> 6) & 7) as usize;
                let addr = self.r[rs].wrapping_add(self.r[ro]);
                match (op >> 9) & 7 {
                    0 => self.wr32(addr, self.r[rd])?,
                    1 => self.wr16(addr, self.r[rd])?,
                    2 => self.wr8(addr, self.r[rd])?,
                    3 => self.r[rd] = self.rd8(addr)? as i8 as i32 as u32,
                    4 => self.r[rd] = self.rd32(addr)?,
                    5 => self.r[rd] = self.rd16(addr)?,
                    6 => self.r[rd] = self.rd8(addr)?,
                    _ => self.r[rd] = self.rd16(addr)? as i16 as i32 as u32,
                }
            }
            12 => {
                let a = self.r[rs].wrapping_add(((op >> 6) & 31) << 2);
                self.wr32(a, self.r[rd])?
            }
            13 => {
                let a = self.r[rs].wrapping_add(((op >> 6) & 31) << 2);
                self.r[rd] = self.rd32(a)?
            }
            14 => {
                let a = self.r[rs].wrapping_add((op >> 6) & 31);
                self.wr8(a, self.r[rd])?
            }
            15 => {
                let a = self.r[rs].wrapping_add((op >> 6) & 31);
                self.r[rd] = self.rd8(a)?
            }
            16 => {
                let a = self.r[rs].wrapping_add(((op >> 6) & 31) << 1);
                self.wr16(a, self.r[rd])?
            }
            17 => {
                let a = self.r[rs].wrapping_add(((op >> 6) & 31) << 1);
                self.r[rd] = self.rd16(a)?
            }
            18 => {
                let rd = ((op >> 8) & 7) as usize;
                let a = self.r[13].wrapping_add((op & 0xff) << 2);
                self.wr32(a, self.r[rd])?
            }
            19 => {
                let rd = ((op >> 8) & 7) as usize;
                let a = self.r[13].wrapping_add((op & 0xff) << 2);
                self.r[rd] = self.rd32(a)?
            }
            20 => {
                let rd = ((op >> 8) & 7) as usize;
                self.r[rd] = (self.r[15] & !3).wrapping_add((op & 0xff) << 2);
            }
            21 => {
                let rd = ((op >> 8) & 7) as usize;
                self.r[rd] = self.r[13].wrapping_add((op & 0xff) << 2);
            }
            22 | 23 => {
                if op & 0xff00 == 0xb000 {
                    let o = (op & 0x7f) << 2;
                    self.r[13] = if op & 0x80 != 0 { self.r[13].wrapping_sub(o) } else { self.r[13].wrapping_add(o) };
                } else if op & 0x0600 == 0x0400 {
                    // PUSH/POP
                    let list = op & 0xff;
                    let pcr = op & 0x100 != 0;
                    if op & 0x0800 == 0 {
                        let n = list.count_ones() + pcr as u32;
                        let mut a = self.r[13].wrapping_sub(4 * n);
                        let nb = a;
                        for i in 0..8 {
                            if list & (1 << i) != 0 {
                                self.wr32(a, self.r[i])?;
                                a += 4;
                            }
                        }
                        if pcr {
                            self.wr32(a, self.r[14])?;
                        }
                        self.r[13] = nb;
                    } else {
                        let mut a = self.r[13];
                        let mut vals = [0u32; 9];
                        for i in 0..8 {
                            if list & (1 << i) != 0 {
                                vals[i] = self.rd32(a)?;
                                a += 4;
                            }
                        }
                        if pcr {
                            vals[8] = self.rd32(a)?;
                            a += 4;
                        }
                        for i in 0..8 {
                            if list & (1 << i) != 0 {
                                self.r[i] = vals[i];
                            }
                        }
                        self.r[13] = a;
                        if pcr {
                            self.jump_x(vals[8]);
                        }
                    }
                } else if op & 0xff00 == 0xbe00 {
                    self.bkpt_hit = Some(pc);
                    self.soc.note_swi(pc, 0xbad000 | (op & 0xff));
                    self.exception(0x0c, M_ABT, pc + 4, false);
                } else {
                    self.undef(pc);
                }
            }
            24 => {
                // STMIA
                let rn = ((op >> 8) & 7) as usize;
                let list = op & 0xff;
                let mut a = self.r[rn];
                for i in 0..8 {
                    if list & (1 << i) != 0 {
                        self.wr32(a, self.r[i])?;
                        a += 4;
                    }
                }
                self.r[rn] = a;
            }
            25 => {
                let rn = ((op >> 8) & 7) as usize;
                let list = op & 0xff;
                let mut a = self.r[rn];
                let mut vals = [0u32; 8];
                for i in 0..8 {
                    if list & (1 << i) != 0 {
                        vals[i] = self.rd32(a)?;
                        a += 4;
                    }
                }
                for i in 0..8 {
                    if list & (1 << i) != 0 {
                        self.r[i] = vals[i];
                    }
                }
                if list & (1 << rn) == 0 {
                    self.r[rn] = a;
                }
            }
            26 | 27 => {
                let c = (op >> 8) & 15;
                if c == 15 {
                    self.soc.note_swi(pc, op & 0xff);
                    self.exception(0x08, M_SVC, pc + 2, false);
                } else if c == 14 {
                    self.undef(pc);
                } else if self.cond(c) {
                    let off = (((op & 0xff) << 24) as i32 >> 23) as u32;
                    self.jump(pc.wrapping_add(4).wrapping_add(off));
                }
            }
            28 => {
                let off = (((op & 0x7ff) << 21) as i32 >> 20) as u32;
                self.jump(pc.wrapping_add(4).wrapping_add(off));
            }
            29 => {
                // BLX suffix
                let t = self.r[14].wrapping_add((op & 0x7ff) << 1) & !3;
                self.r[14] = (pc + 2) | 1;
                self.cpsr &= !F_T;
                self.jump(t);
            }
            30 => {
                let off = (((op & 0x7ff) << 21) as i32 >> 9) as u32;
                self.r[14] = pc.wrapping_add(4).wrapping_add(off);
            }
            _ => {
                let t = self.r[14].wrapping_add((op & 0x7ff) << 1);
                self.r[14] = (pc + 2) | 1;
                self.jump(t);
            }
        }
        Ok(())
    }
}
