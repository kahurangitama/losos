//! SC6531E SoC: physical memory map + peripherals.
use crate::lzma;
use crate::sfc::Sfc;
use std::collections::{HashMap, HashSet};

pub const FLASH_SIZE: usize = 4 << 20;
pub const PSRAM_SIZE: usize = 4 << 20;
pub const IRAM_SIZE: usize = 1 << 20;
pub const SHARED_SIZE: usize = 1 << 20;

pub struct Soc {
    pub flash: Vec<u8>,
    pub psram: Vec<u8>,
    pub iram: Vec<u8>,
    pub shared: Vec<u8>,
    pub regs: HashMap<u32, u32>,
    pub seen: HashSet<(u32, bool)>,
    pub log_mmio: bool,
    pub cur_pc: u32,
    pub cycles: u64,
    pub time_ns: u64,
    pub intc: [Intc; 2],
    pub lcd: crate::lcd::Lcd,
    pub kpd: crate::kpd::Kpd,
    pub rtc: crate::rtc::Rtc,
    pub i2c: crate::i2c::I2c,
    pub jpg: Option<(Vec<u8>, Vec<u8>, Vec<u8>)>,
    pub jpg_mcu: usize,
    pub dsp_irq: bool,
    pub dsp_last_ctl: u8,
    pub lcdc_pending: u32,
    pub lcdc_en: u32,
    pub blits: u64,
    pub sfc: Sfc,
    pub timers: [GpTimer; 6],
    pub ana: Vec<u16>,
    pub adi_rd_addr: u32,
    pub adi_rd_pending: u32,
    pub trace_regs: bool,
    pub uart_out: Vec<u8>,
    pub trace_range: Option<(u32, u32)>,
    pub trace_budget: u64,
    pub wwatch: Vec<u32>,
    pub ana3d4: std::cell::Cell<u32>,
    pub sd: crate::sdhci::Sdhci,
    pub sd_irq_bit: u32,
    pub timlog: bool,
    pub timlog_from: u64,
    pub trace_from_us: u64,
    pub gpio: [Gpio; 16],
    pub lz: [u32; 16],
    pub lz_int_raw: u32,
    pub lz_int_en: u32,
}

#[derive(Default, Clone)]
pub struct Gpio {
    pub data_out: u32,
    pub dmsk: u32,
    pub dir: u32,
    pub input: u32,
    pub ie: u32,
    pub is: u32,
    pub ibe: u32,
    pub iev: u32,
    pub ris: u32,
}

pub const NS_PER_INSN: u64 = 10;

#[derive(Default)]
pub struct Intc {
    pub irq_en: u32,
    pub fiq_en: u32,
    pub soft_irq: u32,
    pub soft_fiq: u32,
    pub lines: u32,      // level inputs from devices (bit n = irq n)
}

#[derive(Default, Clone)]
pub struct GpTimer {
    pub load: u32,
    pub ctl: u32,
    pub int_en: bool,
    pub raw: bool,
    pub start_ns: u64,
    pub expiry_ns: u64,
    pub period_ns: u64,
    pub running: bool,
    pub freq_div: u64,
}

impl Soc {
    pub fn new(flash: Vec<u8>) -> Soc {
        let mut f = flash;
        f.resize(FLASH_SIZE, 0xff);
        Soc {
            flash: f,
            // byte 1: the PSRAM chip's id, which a start reads before there is any RAM (os/platform/sc6531/src/boot.rs); the E281 has 6
            psram: { let mut m = vec![0; PSRAM_SIZE]; m[1] = 6; m },
            iram: vec![0; IRAM_SIZE],
            shared: vec![0; SHARED_SIZE],
            // chip ID registers (SC6531E = 0x65620001 (ver 0xa0002)): 0x8b00035c/360/364
            regs: HashMap::from([(0x8b00035c, 0x0602_0000), (0x8b000360, 0x605), (0x8b000364, 1)]),
            seen: HashSet::new(),
            log_mmio: false,
            cur_pc: 0,
            cycles: 0,
            time_ns: 0,
            intc: Default::default(),
            lcd: crate::lcd::Lcd::new(),
            kpd: Default::default(),
            rtc: Default::default(),
            i2c: Default::default(),
            jpg: None,
            jpg_mcu: 0,
            dsp_irq: false,
            dsp_last_ctl: 0,
            lcdc_pending: 0,
            lcdc_en: 0,
            blits: 0,
            sfc: Sfc::new(),
            timers: Default::default(),
            ana: vec![0; 0x1000],
            adi_rd_addr: 0,
            adi_rd_pending: 0,
            trace_regs: false,
            uart_out: Vec::new(),
            trace_range: None,
            trace_budget: 0,
            wwatch: Vec::new(),
            ana3d4: std::cell::Cell::new(0),
            sd: crate::sdhci::Sdhci::new(),
            sd_irq_bit: std::env::var("SDIRQ").ok().and_then(|v| v.parse().ok()).unwrap_or(4),
            timlog: false,
            timlog_from: 0,
            trace_from_us: 0,
            lz: [0; 16],
            lz_int_raw: 0,
            lz_int_en: 0,
            gpio: {
                let mut g: [Gpio; 16] = Default::default();
                g[1].input = 1 << 1; // GPIO17: power key held at boot
                g
            },
        }
    }

    #[inline]
    pub fn irq_pending(&self) -> bool {
        self.intc.iter().any(|i| (i.lines | i.soft_irq) & i.irq_en != 0)
    }
    #[inline]
    pub fn fiq_pending(&self) -> bool {
        self.intc.iter().any(|i| (i.lines | i.soft_fiq) & i.fiq_en != 0)
    }
    pub fn note_abort(&mut self, pc: u32, far: u32, fsr: u32, data: bool) {
        if self.log_mmio {
            eprintln!("[abort {} pc={:08x} far={:08x} fsr={:x}]", if data { "data" } else { "prefetch" }, pc, far, fsr);
        }
    }
    pub fn note_undef(&mut self, pc: u32) {
        eprintln!("[undef pc={:08x}]", pc);
    }
    pub fn note_swi(&mut self, pc: u32, n: u32) {
        if self.log_mmio {
            eprintln!("[swi {:x} pc={:08x}]", n, pc);
        }
    }

    #[inline]
    fn mem_ref(&self, pa: u32) -> Option<(&[u8], usize)> {
        match pa >> 24 {
            0x00..=0x03 => Some((&self.flash, pa as usize & (FLASH_SIZE - 1))),
            0x04..=0x07 => Some((&self.psram, pa as usize & (PSRAM_SIZE - 1))),
            0x30 => Some((&self.shared, pa as usize & (SHARED_SIZE - 1))),
            0x40 => Some((&self.iram, pa as usize & (IRAM_SIZE - 1))),
            _ => None,
        }
    }

    pub fn phys_read32(&mut self, pa: u32) -> u32 {
        self.read(pa & !3, 4)
    }
    pub fn peek(&mut self, pa: u32) -> u32 {
        if let Some((m, o)) = self.mem_ref(pa) {
            let o = o & !3;
            u32::from_le_bytes([m[o], m[o + 1], m[o + 2], m[o + 3]])
        } else {
            0
        }
    }

    #[inline]
    pub fn read(&mut self, pa: u32, size: u32) -> u32 {
        if let Some((m, o)) = self.mem_ref(pa) {
            return match size {
                1 => m[o] as u32,
                2 => u16::from_le_bytes([m[o], m[o + 1]]) as u32,
                _ => u32::from_le_bytes([m[o], m[o + 1], m[o + 2], m[o + 3]]),
            };
        }
        self.mmio_read(pa, size)
    }

    #[inline]
    pub fn write(&mut self, pa: u32, size: u32, v: u32) {
        if !self.wwatch.is_empty() && self.wwatch.contains(&(pa & !3)) {
            eprintln!("[wwatch W{} {:08x} <- {:08x} pc={:08x} t={}us]", size, pa, v, self.cur_pc, self.time_ns / 1000);
        }
        match pa >> 24 {
            0x00..=0x03 => {}
            0x04..=0x07 => put(&mut self.psram, pa as usize & (PSRAM_SIZE - 1), size, v),
            0x30 => put(&mut self.shared, pa as usize & (SHARED_SIZE - 1), size, v),
            0x40 => put(&mut self.iram, pa as usize & (IRAM_SIZE - 1), size, v),
            _ => self.mmio_write(pa, size, v),
        }
    }

    fn mmio_read(&mut self, pa: u32, size: u32) -> u32 {
        let (hit, v) = self.dev_read(pa, size);
        if let Some((lo, hi)) = self.trace_range {
            if pa >= lo && pa < hi && self.trace_budget > 0 && self.time_ns / 1000 >= self.trace_from_us {
                self.trace_budget -= 1;
                let vv = if hit { v } else { *self.regs.get(&(pa & !3)).unwrap_or(&0) };
                eprintln!("[R{} {:08x} -> {:08x} pc={:08x} t={}us]", size, pa, vv, self.cur_pc, self.time_ns / 1000);
            }
        }
        if hit {
            return v;
        }
        let v = *self.regs.get(&(pa & !3)).unwrap_or(&0);
        if self.log_mmio && self.seen.insert((pa, false)) {
            eprintln!("[mmio R{} {:08x} -> {:08x} pc={:08x}]", size, pa, v, self.cur_pc);
        }
        v
    }
    fn mmio_write(&mut self, pa: u32, size: u32, v: u32) {
        if let Some((lo, hi)) = self.trace_range {
            if pa >= lo && pa < hi && self.trace_budget > 0 && self.time_ns / 1000 >= self.trace_from_us {
                self.trace_budget -= 1;
                eprintln!("[W{} {:08x} <- {:08x} pc={:08x} t={}us]", size, pa, v, self.cur_pc, self.time_ns / 1000);
            }
        }
        if self.dev_write(pa, size, v) {
            return;
        }
        if self.log_mmio && self.seen.insert((pa, true)) {
            eprintln!("[mmio W{} {:08x} <- {:08x} pc={:08x}]", size, pa, v, self.cur_pc);
        }
        self.regs.insert(pa & !3, v);
    }
}

#[inline]
fn put(m: &mut [u8], o: usize, size: u32, v: u32) {
    match size {
        1 => m[o] = v as u8,
        2 => m[o..o + 2].copy_from_slice(&(v as u16).to_le_bytes()),
        _ => m[o..o + 4].copy_from_slice(&v.to_le_bytes()),
    }
}

impl Soc {
    #[inline]
    pub fn tick(&mut self) {
        self.time_ns += NS_PER_INSN;
    }

    /// Recompute timer-derived interrupt lines.
    pub fn update(&mut self) {
        // DSP boot-ROM stand-in: status halfword at shared+2 bit0 = ready for next block
        // status mirrors the ARM control halfword at shared+0 (bit1/bit2/bit3 acks)
        let ctl = self.shared[0] as u16;
        let st = ((ctl & 0xe) | 1) as u8;
        self.shared[2] = st;
        self.shared[3] = 0;
        let now = self.time_ns;
        for i in 0..self.timers.len() {
            let t = &mut self.timers[i];
            if t.running && now >= t.expiry_ns {
                if self.timlog && now >= self.timlog_from { eprintln!("[timer {} fire t={}us period={}us en={}]", i, now / 1000, t.period_ns / 1000, t.int_en); }
                t.raw = true;
                if t.ctl & 0x40 != 0 && t.period_ns > 0 {
                    let n = (now - t.expiry_ns) / t.period_ns + 1;
                    t.expiry_ns += n * t.period_ns;
                } else {
                    t.running = false;
                }
            }
        }
        let mut lines = 0u32;
        for i in 0..self.timers.len() {
            if self.timers[i].raw && self.timers[i].int_en {
                lines |= 1 << (4 + i);
            }
        }
        // DSP -> ARM interrupt (INTC0 line 21): raised when the ARM kicks a new command bit
        let ctl = self.shared[0] & 0xc;
        if ctl != 0 && ctl != self.dsp_last_ctl {
            self.dsp_irq = true;
        }
        self.dsp_last_ctl = ctl;
        if self.dsp_irq {
            lines |= 1 << 21;
        }
        if self.kpd.irq() {
            lines |= 1 << 12;
        }
        if self.lcdc_pending & self.lcdc_en != 0 {
            lines |= 1 << 22;
        }
        self.intc[0].lines = lines;
        self.intc[1].lines = if self.sd.irq() { 1 << self.sd_irq_bit } else { 0 };
        self.rtc.update(now);
        if self.ana_int_raw() & self.ana[0x28] as u32 != 0 {
            self.intc[1].lines |= 1 << 4; // analog die interrupt controller
        }
    }

    pub fn next_event_ns(&self) -> Option<u64> {
        let mut best: Option<u64> = None;
        for t in self.timers.iter() {
            if t.running {
                best = Some(best.map_or(t.expiry_ns, |b| b.min(t.expiry_ns)));
            }
        }
        if let Some(t) = self.rtc.next_event_ns() {
            best = Some(best.map_or(t, |b| b.min(t)));
        }
        best
    }

    fn timer_value(&self, i: usize) -> u32 {
        let t = &self.timers[i];
        if !t.running {
            return if t.raw && t.ctl & 0x40 == 0 { 0 } else { t.load };
        }
        let rem = t.expiry_ns.saturating_sub(self.time_ns);
        (rem / t.freq_div.max(1)) as u32
    }

    /// Minimal DSP stand-in: the real DSP lives in on-chip ROM.
    /// LCDC: blend layer 0 (RGB565) into the destination (memory buffer or the LCM port).
    fn lcdc_blit(&mut self) {
        let r = |s: &Self, o: u32| s.regs.get(&(0x20d00000 + o)).copied().unwrap_or(0);
        let dst = r(self, 0xe4) << 2;
        let size = r(self, 0xec);
        let (w, h) = ((size & 0xffff) as usize, (size >> 16) as usize);
        let (w, h) = (w.min(2048), h.min(2048));
        let mut srcs: Vec<u32> = Vec::new();
        let (w, h) = (w.min(2048), h.min(2048));
        let mut out = vec![0u16; w * h];
        let mut covered = vec![false; w * h];
        let dpitch = match r(self, 0xf0) as usize { 0 => w, p => p };
        // blend onto what is already in the destination memory buffer (hardware reads-modify-writes it)
        if dst < 0x60000000 {
            for y in 0..h {
                for x in 0..w {
                    out[y * w + x] = self.peek(dst.wrapping_add(((y * dpitch + x) * 2) as u32) & !3) .to_le_bytes()
                        .iter().skip((((y * dpitch + x) * 2) & 2) as usize).take(2).enumerate()
                        .fold(0u16, |a, (i, b)| a | (*b as u16) << (8 * i));
                }
            }
        }
        // layers 0..3 composed in order; ctl bit0 = enable, bits[5:4] = format (1 = RGB565, 3 = ARGB8888)
        for n in 0..4u32 {
            let base = 0x20 + 0x30 * n;
            let ctl = r(self, base);
            let addr = r(self, base + 4) << 2;
            if ctl & 1 == 0 || addr == 0 {
                continue;
            }
            srcs.push(addr);
            let lsz = r(self, base + 0xc);
            let (lw, lh) = (((lsz & 0xffff) as usize).min(w), ((lsz >> 16) as usize).min(h));
            let (lw, lh) = if lw == 0 || lh == 0 { (w, h) } else { (lw, lh) };
            let pitch = match r(self, base + 0x10) as usize { 0 => lw, p => p };
            // +0x14 = destination position (y<<16|x); +8 = offset into the source buffer
            let pos = r(self, base + 0x14);
            let (px0, py0) = ((pos & 0xffff) as usize, (pos >> 16) as usize);
            let soff = r(self, base + 8);
            let (sx0, sy0) = ((soff & 0xffff) as usize, (soff >> 16) as usize);
            let galpha = match r(self, base + 0x18) { 0 => 255, a => a.min(255) };
            let argb = (ctl >> 4) & 3 == 3;
            let bpp = if argb { 4 } else { 2 };
            for y in 0..lh {
                for x in 0..lw {
                    let (ox, oy) = (x + px0, y + py0);
                    if ox >= w || oy >= h { continue; }
                    covered[oy * w + ox] = true;
                    let a = addr.wrapping_add((((y + sy0) * pitch + x + sx0) * bpp) as u32);
                    let v = self.peek(a & !3);
                    if argb {
                        let al = ((v >> 24) & 0xff) * galpha / 255;
                        let (sr, sg, sb) = ((v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff);
                        let d = out[oy * w + ox] as u32;
                        let (dr, dg, db) = (((d >> 11) & 31) * 255 / 31, ((d >> 5) & 63) * 255 / 63, (d & 31) * 255 / 31);
                        let m = |s: u32, d: u32| (s * al + d * (255 - al)) / 255;
                        let (r8, g8, b8) = (m(sr, dr), m(sg, dg), m(sb, db));
                        out[oy * w + ox] = (((r8 >> 3) << 11) | ((g8 >> 2) << 5) | (b8 >> 3)) as u16;
                    } else {
                        out[oy * w + ox] = if a & 2 != 0 { (v >> 16) as u16 } else { v as u16 };
                    }
                }
            }
        }
        if std::env::var("LCDLOG").map_or(false, |v| v == "2") {
            let mut l = String::new();
            for n in 0..4u32 {
                let b = 0x20 + 0x30 * n;
                if r(self, b) & 1 != 0 {
                    l += &format!(" raw{:?}", (0..12).map(|k| r(self, b + 4 * k)).collect::<Vec<_>>()); l += &format!(" L{}[ctl={:x} a={:x} pos={:x} sz={:x} p={:x}]", n, r(self, b), r(self, b + 4) << 2, r(self, b + 8), r(self, b + 0xc), r(self, b + 0x10));
                }
            }
            eprintln!("[lcdc regs{} dctl={:x} dsz={:x} dpitch={:x} t={}us]", l, r(self, 0xe0), r(self, 0xec), r(self, 0xf0), self.time_ns / 1000);
        }
        let src = srcs.last().copied().unwrap_or(0);
        let layer_on = !srcs.is_empty();
        if w * h != 0 {
            for (i, &px) in out.iter().enumerate() {
                if dst >= 0x60000000 {
                    self.lcd.pixel(px);
                } else if covered[i] {
                    let (x, y) = (i % w, i / w);
                    self.write(dst.wrapping_add(((y * dpitch + x) * 2) as u32), 2, px as u32);
                }
            }
        }
        self.lcd.dirty = true;
        self.blits += 1;
        if self.log_mmio || std::env::var("LCDLOG").is_ok() {
            eprintln!("[lcdc blit src={:08x} on={} dst={:08x} {}x{} t={}us]", src, layer_on, dst, w, h, self.time_ns / 1000);
        }
        if std::env::var("LCDLOG").map(|v| v == "2").unwrap_or(false) {
            let mut o = 0;
            let mut line = String::new();
            while o <= 0x110 {
                let v = r(self, o);
                if v != 0 { line += &format!(" {:x}={:x}", o, v); }
                o += 4;
            }
            eprintln!("   regs:{}", line);
        }
        self.lcdc_pending |= 0x3;
    }

    /// JPEG engine: decode the whole entropy stream at once when the start bit is written.
    fn jpg_start(&mut self) {
        let rg = |s: &Self, a: u32| s.regs.get(&a).copied().unwrap_or(0);
        let src = rg(self, 0x20200050);
        let dim = rg(self, 0x2020000c);
        let (w, h) = ((dim & 0xffff) as usize, (dim >> 16) as usize);
        self.jpg_mcu = 0;
        if w == 0 || h == 0 || w % 16 != 0 || h % 8 != 0 || w > 1024 || h > 1024 {
            self.jpg = None;
            return;
        }
        let stream = self.phys_bytes(src, 0x20000);
        let raw: Vec<u32> = (0..128u32)
            .flat_map(|i| {
                let v = rg(self, 0x20200300 + (i / 2) * 4);
                [if i % 2 == 0 { v & 0xffff } else { v >> 16 }]
            })
            .collect();
        let (ql, qc) = (crate::jpg::tables_from_hw(&raw[..64]), crate::jpg::tables_from_hw(&raw[64..]));
        self.jpg = Some(crate::jpg::decode(&stream, w, h, &ql, &qc));
        if self.log_mmio || std::env::var("LCDLOG").is_ok() {
            eprintln!("[jpeg decode {}x{} src={:08x} t={}us]", w, h, src, self.time_ns / 1000);
        }
    }

    /// JPEG engine: a slice start writes the next `n` MCUs (block order) into the output buffers.
    fn jpg_slice(&mut self) {
        let rg = |s: &Self, a: u32| s.regs.get(&a).copied().unwrap_or(0);
        let n = rg(self, 0x2021087c) as usize;
        // two output sets (double buffering) selected by 0x20211810: 1 = A (Y@+0x40, C@+0x44), 2 = B (Y@+0x48, C@+0x4c)
        let set = if rg(self, 0x20211810) & 2 != 0 { 0x48 } else { 0x40 };
        let (by, bc) = (rg(self, 0x20200000 + set), rg(self, 0x20200004 + set));
        let cm = std::env::var("JPG_C").unwrap_or_default();
        let (bcb, bcr) = if cm == "swap" { (bc + 0x30c0, bc) } else { (bc, bc + 0x30c0) }; // C buffer: two planes of 120 x 104
        if let Some((y, cb, cr)) = self.jpg.take() {
            let m0 = self.jpg_mcu;
            let n = n.min(y.len() / 128 - m0.min(y.len() / 128));
            if std::env::var("JPG_LAYOUT").map(|v| v != "block").unwrap_or(true) {
                // planar raster: Y stride 16*mcu_w, Cb/Cr stride 8*mcu_w, rows of this slice only
                let mw = (rg(self, 0x2020000c) & 0xffff) as usize / 16;
                for k in 0..n {
                    let m = m0 + k;
                    let (mx, my) = (m % mw, m / mw - m0 / mw);
                    for yy in 0..8 {
                        for xx in 0..16 {
                            let v = y[m * 128 + (xx / 8) * 64 + yy * 8 + xx % 8];
                            self.write(by + ((my * 8 + yy) * mw * 16 + mx * 16 + xx) as u32, 1, v as u32);
                        }
                        for xx in 0..8 {
                            if cm == "planar" || cm == "swap" {
                                let o = ((my * 8 + yy) * mw * 8 + mx * 8 + xx) as u32;
                                self.write(bcb + o, 1, cb[m * 64 + yy * 8 + xx] as u32);
                                self.write(bcr + o, 1, cr[m * 64 + yy * 8 + xx] as u32);
                            } else {
                                // NV16-style: interleaved Cb,Cr (Cr,Cb if cm == "vu"), row stride = Y stride
                                let o = ((my * 8 + yy) * mw * 16 + (mx * 8 + xx) * 2) as u32;
                                let (a, b) = if cm == "vu" { (cr[m * 64 + yy * 8 + xx], cb[m * 64 + yy * 8 + xx]) } else { (cb[m * 64 + yy * 8 + xx], cr[m * 64 + yy * 8 + xx]) };
                                self.write(bc + o, 1, a as u32);
                                self.write(bc + o + 1, 1, b as u32);
                            }
                        }
                    }
                }
            } else {
                for i in 0..n * 128 { self.write(by + i as u32, 1, y[m0 * 128 + i] as u32); }
                for i in 0..n * 64 { self.write(bcb + i as u32, 1, cb[m0 * 64 + i] as u32); }
                for i in 0..n * 64 { self.write(bcr + i as u32, 1, cr[m0 * 64 + i] as u32); }
            }
            self.jpg_mcu += n;
            self.jpg = Some((y, cb, cr));
        }
    }

    fn dsp_kick(&mut self) {
        let cmd = u16::from_le_bytes([self.shared[0xfe0], self.shared[0xfe1]]);
        if self.log_mmio {
            eprintln!("[dsp kick cmd={:x} t={}us]", cmd, self.time_ns / 1000);
        }
        // ack
        self.shared[0xfe4] = 1;
        self.shared[0xfe5] = 0;
    }

    fn phys_bytes(&self, pa: u32, n: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(n);
        if let Some((m, o)) = self.mem_ref(pa) {
            let mask_end = m.len();
            for i in 0..n {
                v.push(*m.get((o + i) % mask_end).unwrap_or(&0));
            }
        } else {
            v.resize(n, 0);
        }
        v
    }

    fn lzma_run(&mut self) {
        let src = self.lz[0x0c / 4];
        let dst = self.lz[0x10 / 4];
        let src_len = self.lz[0x14 / 4] as usize;
        let dst_len = self.lz[0x18 / 4] as usize;
        let buf = self.lz[0x1c / 4];
        let buf_len = self.lz[0x20 / 4] as usize;
        let start = self.lz[0x24 / 4] as usize;
        let data = self.phys_bytes(src, if src_len == 0 { 0x80000 } else { src_len.max(16).min(0x80000) });
        let want = if buf_len != 0 { buf_len } else { start + dst_len };
        let mut out = lzma::decode_with_header(&data, want);
        let produced = out.len();
        out.resize(want.max(start + dst_len), 0);
        for (i, b) in out.iter().take(buf_len).enumerate() {
            self.write(buf + i as u32, 1, *b as u32);
        }
        let ncopy = if buf_len == 0 { dst_len.min(produced.saturating_sub(start)) } else { dst_len };
        for i in 0..ncopy {
            let b = out.get(start + i).copied().unwrap_or(0);
            self.write(dst + i as u32, 1, b as u32);
        }
        self.lz[0x28 / 4] = (start + dst_len) as u32;
        self.lz[0x2c / 4] = dst_len as u32;
        self.lz[0x30 / 4] = if buf_len == 0 { produced as u32 } else { (start + dst_len) as u32 };
        self.lz_int_raw |= 1 << 24;
        if self.log_mmio && std::env::var("LZLOG").is_ok() {
            eprintln!("[lzma src={:08x} len={:x} dst={:08x} dlen={:x} start={:x} -> {} bytes]", src, src_len, dst, dst_len, start, out.len());
        }
    }

    /// Analog die interrupt controller (0x82001020: masked status +0, raw +4, enable +8): bit 2 = RTC, the only source modelled.
    fn ana_int_raw(&self) -> u32 {
        (self.rtc.irq() as u32) << 2
    }

    fn ana_read(&self, off: u32) -> u32 {
        let v = self.ana[off as usize] as u32;
        match off {
            0x20 => self.ana_int_raw() & self.ana[0x28] as u32,
            0x24 => self.ana_int_raw(),
            0x180..=0x1bc => self.rtc.read(off - 0x180).map_or(v, u32::from),
            0xa8 => v | 1, // calibration ready
            0x8c => 0x8000, // measured RC count
            0x90 => 0,
            0x35c => v | 1, // AUXADC: conversion done
            0x34c => 0x0c00, // AUXADC data
            0x200 => v | 2, // ANA EIC data: bit1 = PWR key pressed
            0x588 => 0x8000, // PLL/LDO ready status
            0x3d4 => {
                // Power-up status polled by the loops at 0x485be (bits 12+10) and 0x48670 (bits 4+3) that run when the
                // keypad is unlocked; each would otherwise time out after seconds. Bit 12 is a wait-for-clear flag
                // during early boot, so only report ready once boot is past the display init (after 10 virtual seconds).
                if self.time_ns > 10_000_000_000 { v | 0x1418 } else { v }
            }
            _ => v,
        }
    }

    fn dev_read(&mut self, pa: u32, _size: u32) -> (bool, u32) {
        let off = pa & 0xfff;
        match pa >> 12 {
            // INTC0 / INTC1
            0x80000 | 0x80001 => {
                let i = &self.intc[(pa >> 12 & 1) as usize];
                let v = match off {
                    0x00 => (i.lines | i.soft_irq) & i.irq_en,
                    0x04 => i.lines | i.soft_irq,
                    0x08 => i.irq_en,
                    0x20 => (i.lines | i.soft_fiq) & i.fiq_en,
                    0x24 => i.lines | i.soft_fiq,
                    0x28 => i.fiq_en,
                    _ => 0,
                };
                (true, v)
            }
            // general-purpose timers
            0x81000 => {
                let n = (off >> 5) as usize;
                if n >= 3 {
                    return (false, 0);
                }
                let t = &self.timers[n];
                let v = match off & 0x1f {
                    0x00 => t.load,
                    0x04 | 0x10 => self.timer_value(n),
                    0x08 => t.ctl,
                    0x0c => (t.int_en as u32) | ((t.raw as u32) << 1) | (((t.raw && t.int_en) as u32) << 2),
                    _ => 0,
                };
                (true, v)
            }
            // system timer: 1ms free-running counter
            0x81003 => {
                let v = match off {
                    0x0c | 0x04 => {
                        // polled delay loops: warp virtual time a little on each read
                        self.time_ns += 4000;
                        (self.time_ns / 1_000_000) as u32
                    }
                    _ => *self.regs.get(&(pa & !3)).unwrap_or(&0),
                };
                (true, v)
            }
            // GPIO: 16 pins per bank, 0x80 apart
            0x8a000 if off < 0x800 => {
                let b = (off >> 7) as usize;
                let g = &self.gpio[b];
                let v = match off & 0x7f {
                    0x00 => ((g.input & !g.dir) | (g.data_out & g.dir)) & g.dmsk,
                    0x04 => g.dmsk,
                    0x08 => g.dir,
                    0x0c => g.is,
                    0x10 => g.ibe,
                    0x14 => g.iev,
                    0x18 => g.ie,
                    0x1c => g.ris,
                    0x20 => g.ris & g.ie,
                    _ => 0,
                };
                (true, v)
            }
            // 0x880020c0 block (SPI-like): status +0x20 bit28 = transfer done / rx ready
            0x88002 if off == 0xe0 => (true, 0x1300_0000),
            0x88002 if off == 0x38 => (true, 1),
            0x88002 if off == 0xcc => (true, 0x1_0000),
            0x88002 if off == 0xd8 || off == 0xdc => (true, 0x0200_0200),
            0x87000 => (true, self.kpd.read(off)),
            // LCM bus: 0x60000000 cmd, 0x60020000 data
            0x60000 => (true, 0),
            0x60020 => (true, self.lcd.read_data()),
            // DMA-ish controller: bit16 mirrors bit0 (enable acknowledge)
            // JPEG engine ctrl: bit4 = table-load mode -> bit7 (ready) set
            0x20200 if off == 0 => {
                let v = *self.regs.get(&0x20200000).unwrap_or(&0);
                (true, if v & 0x10 != 0 { v | 0x80 } else { v })
            }
            // JPEG engine (0x20210000): decode-done flag and MCU progress counter (stand-in: instant)
            0x20210 if off == 0x418 => (true, 0x8000_0000 | *self.regs.get(&0x20210418).unwrap_or(&0)),
            0x20700 => (true, self.sd.read(off)),
            0x20211 if off == 0x808 => (true, 0x03ff_03ff),
            // bit2 = last slice finished (the driver polls it with a timeout and reports failure otherwise)
            0x20211 if off == 0x810 => (true, 4 | *self.regs.get(&0x20211810).unwrap_or(&0)),
            0x20101 => {
                let v = *self.regs.get(&(pa & !3)).unwrap_or(&0);
                (true, if v & 1 != 0 { v | 0x10000 } else { v & !0x10000 })
            }
            // I2C-ish controller at 0x86000000: +0 status bit0 = done, +4 ctrl bit7 (busy) reads 0
            0x86000 if off == 0 || off == 4 => (true, self.i2c.read(off, *self.regs.get(&0x86000000).unwrap_or(&0))),
            // 0x20D00xxx: arbiter / request-grant block: grant status mirrors requests
            0x20d00 if off == 0x110 => (true, self.lcdc_en),
            0x20d00 if off == 0x114 => (true, 0),
            0x20d00 if off == 0x118 => (true, self.lcdc_pending & self.lcdc_en),
            0x20d00 if off == 0x11c => (true, *self.regs.get(&0x20d00114).unwrap_or(&0)),
            // clock-switch handshake status: field[14:10] = 7 when switching bit25 of +0x274 is set
            0x8b000 if off == 0x278 => {
                let c = *self.regs.get(&0x8b000274).unwrap_or(&0);
                let st = if c & (1 << 25) != 0 { 7 } else { 0 };
                (true, st << 10)
            }
            // LZMA decompress accelerator
            0x20e00 => {
                let v = match off {
                    0x04 => 0,
                    0x08 => self.lz_int_raw | ((self.lz_int_raw >> 8) << 16) & (self.lz_int_en << 16),
                    0x28 | 0x2c | 0x30 => self.lz[(off / 4) as usize],
                    _ => self.lz[(off / 4) as usize & 15],
                };
                (true, v)
            }
            // ADI master
            0x82000 => {
                let v = match off {
                    0x04 => 0x0020_0000, // FIFO empty, not full
                    0x0c => (self.adi_rd_addr & 0xfff) << 16 | self.ana_read(self.adi_rd_addr & 0xfff),
                    _ => *self.regs.get(&(pa & !3)).unwrap_or(&0),
                };
                (true, v)
            }
            0x20a00 => (true, self.sfc.read(off)),
            // analog die registers
            0x82001 => (true, self.ana_read(off)),
            _ => (false, 0),
        }
    }

    fn dev_write(&mut self, pa: u32, _size: u32, v: u32) -> bool {
        let off = pa & 0xfff;
        match pa >> 12 {
            0x80000 | 0x80001 => {
                let i = &mut self.intc[(pa >> 12 & 1) as usize];
                match off {
                    0x08 => i.irq_en |= v,
                    0x0c => i.irq_en &= !v,
                    0x10 => i.soft_irq = v,
                    0x28 => i.fiq_en |= v,
                    0x2c => i.fiq_en &= !v,
                    0x30 => i.soft_fiq = v,
                    _ => {}
                }
                true
            }
            0x81000 => {
                let n = (off >> 5) as usize;
                if n >= 3 {
                    return false;
                }
                let now = self.time_ns;
                let t = &mut self.timers[n];
                match off & 0x1f {
                    0x00 => {
                        t.load = v;
                        t.start_ns = now;
                        // timer 2 clocked from 26MHz, 0/1 from 32.768kHz
                        t.freq_div = if n == 2 { 38 } else { 30517 };
                        t.period_ns = (v as u64) * t.freq_div;
                        t.expiry_ns = now + t.period_ns;
                        t.running = t.ctl & 0x80 != 0;
                    }
                    0x08 => {
                        let was = t.ctl & 0x80 != 0;
                        t.ctl = v;
                        if v & 0x80 != 0 && !was {
                            t.start_ns = now;
                            t.freq_div = if n == 2 { 38 } else { 30517 };
                            t.period_ns = (t.load as u64) * t.freq_div;
                            t.expiry_ns = now + t.period_ns;
                            t.running = true;
                        } else if v & 0x80 == 0 {
                            t.running = false;
                        }
                    }
                    0x0c => {
                        t.int_en = v & 1 != 0;
                        if v & 8 != 0 {
                            t.raw = false;
                        }
                    }
                    _ => {}
                }
                self.update();
                true
            }
            0x20e00 => {
                match off {
                    0x00 => {
                        if v & 1 != 0 {
                            self.lzma_run();
                        }
                        self.lz[0] = v;
                    }
                    0x08 => {
                        // write-1-to-clear bits 8..12 clear raw 24..28
                        self.lz_int_raw &= !((v & 0x1f00) << 16);
                    }
                    _ => self.lz[(off / 4) as usize & 15] = v,
                }
                true
            }
            0x8a000 if off < 0x800 => {
                let b = (off >> 7) as usize;
                let g = &mut self.gpio[b];
                match off & 0x7f {
                    0x00 => g.data_out = (g.data_out & !g.dmsk) | (v & g.dmsk),
                    0x04 => g.dmsk = v & 0xffff,
                    0x08 => g.dir = v & 0xffff,
                    0x0c => g.is = v,
                    0x10 => g.ibe = v,
                    0x14 => g.iev = v,
                    0x18 => g.ie = v,
                    0x24 => g.ris &= !v,
                    _ => {}
                }
                true
            }
            0x82000 => {
                match off {
                    0x08 => self.adi_rd_addr = v & 0xfff,
                    _ => {
                        self.regs.insert(pa & !3, v);
                    }
                }
                true
            }
            0x20d00 if off == 0x110 => {
                self.lcdc_en = v;
                self.regs.insert(pa & !3, v);
                true
            }
            0x20d00 if off == 0x114 => {
                self.lcdc_pending &= !v;
                self.regs.insert(pa & !3, v);
                true
            }
            0x20d00 if off == 0 => {
                let old = *self.regs.get(&pa).unwrap_or(&0);
                self.regs.insert(pa, v);
                if v & 8 != 0 {
                    self.lcdc_blit();
                    self.regs.insert(pa, v & !8); // start bit self-clears when done
                }
                true
            }
            0x20210 if off == 0x400 && v & 0x8000_0000 != 0 => {
                self.regs.insert(pa, v);
                self.jpg_start();
                true
            }
            0x20210 if off == 0x800 && v & 1 != 0 => {
                self.regs.insert(pa, v);
                self.jpg_slice();
                true
            }
            0x86000 if off == 4 => {
                self.i2c.write_cmd(v);
                true
            }
            0x87000 => {
                self.kpd.write(off, v);
                true
            }
            0x60000 => {
                self.lcd.write_cmd(v);
                true
            }
            0x60020 => {
                self.lcd.write_data(v);
                true
            }
            0x20700 => {
                if let Some((addr, bytes)) = self.sd.write(off, _size, v) {
                    for (i, b) in bytes.iter().enumerate() {
                        self.write(addr.wrapping_add(i as u32), 1, *b as u32);
                    }
                }
                true
            }
            0x20a00 => {
                self.sfc.write(off, v, &mut self.flash);
                true
            }
            0x8b000 if off == 0x160 => {
                // ARM->DSP control: bit1 = interrupt to DSP (HLE: ack handshake)
                let old = *self.regs.get(&(pa & !3)).unwrap_or(&0);
                self.regs.insert(pa & !3, v & !0xe);
                if v & 0xc != 0 {
                    self.dsp_irq = false; // write-1-to-clear DSP->ARM interrupt 0/1
                }
                if v & 2 != 0 && old & 2 == 0 || v & 2 != 0 {
                    self.dsp_kick();
                }
                true
            }
            0x82001 => {
                self.ana[off as usize] = if off == 0x94 { (v & !1) as u16 } else { v as u16 };
                if (0x180..0x1c0).contains(&off) {
                    self.rtc.write(off - 0x180, v as u16, self.time_ns);
                }
                true
            }
            _ => false,
        }
    }
}
