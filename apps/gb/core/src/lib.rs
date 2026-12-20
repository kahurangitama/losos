//! Game Boy / Game Boy Color emulator core for slow ARM targets. No heap, no OS dependencies.
//!
//! * SM83 interpreter, instruction-granular timing (timer, serial, PPU and APU advance after each instruction).
//! * Scanline PPU for DMG and CGB (BG, window, 8x8/8x16 sprites, CGB palettes/banks/priorities, HDMA).
//! * APU: 4 channels, frame sequencer, mono mix pulled with `audio_start` / `audio_read`.
//! * Mappers: ROM only, MBC1, MBC2, MBC3 (with a free-running RTC), MBC5.
//! * CGB double speed.
//!
//! ROM bytes are not held whole: banks are paged into a small cache from a [`RomSource`] (the SD card), so ROMs bigger
//! than RAM work. Cartridge RAM is battery-saved through `save_data` / `load_save`.
#![no_std]

mod apu;
mod cart;
mod cpu;
mod ppu;
mod state;

pub use cart::{parse_header, CartInfo, Mbc, RomError, RomSource};
pub use state::{peek as state_peek, thumbnail as state_thumbnail, Peek as StatePeek, StateError, HEADER as STATE_HEADER, THUMB_BYTES, THUMB_H, THUMB_W};

pub const SCREEN_W: usize = 160;
pub const SCREEN_H: usize = 144;

/// Joypad bits (`Gb::pad`).
pub mod pad {
    pub const RIGHT: u8 = 0x01;
    pub const LEFT: u8 = 0x02;
    pub const UP: u8 = 0x04;
    pub const DOWN: u8 = 0x08;
    pub const A: u8 = 0x10;
    pub const B: u8 = 0x20;
    pub const SELECT: u8 = 0x40;
    pub const START: u8 = 0x80;
}

/// 16 KB ROM banks held in RAM at once (bank 0 and the switchable bank are always among them).
pub const CACHE_SLOTS: usize = 38;
/// Largest cartridge RAM supported (MBC5 128 KB).
pub const RAM_MAX: usize = 128 * 1024;
/// Dots (4.19 MHz units) per frame.
pub const FRAME_DOTS: u32 = 70224;

const NO_BANK: u16 = 0xffff;

/// The output picture; word-aligned so that scalers can move two pixels at a time.
#[repr(C, align(4))]
pub struct Frame(pub [u16; SCREEN_W * SCREEN_H]);

pub struct Gb {
    // ---- CPU ----
    /// B C D E H L F A (index 6 is the flags register; operand index 6 in opcodes means (HL), handled apart).
    pub(crate) r: [u8; 8],
    pub(crate) sp: u16,
    pub(crate) pc: u16,
    pub(crate) ime: bool,
    pub(crate) halted: bool,
    pub(crate) halt_bug: bool,
    /// halted || halt_bug: one flag for the hot loop to test.
    pub(crate) special: bool,
    /// Total CPU clocks applied by `tick` (frame pacing).
    pub(crate) done: u64,
    pub(crate) if_: u8,
    pub(crate) ie: u8,
    /// CGB double speed active.
    pub(crate) speed: u8,
    pub(crate) key1_armed: bool,
    /// CPU clocks executed but not yet applied to timers/PPU/APU, and the count at which the next event is due.
    pub(crate) pend: u32,
    pub(crate) deadline: u32,

    // ---- memory ----
    pub(crate) vram: [[u8; 0x2000]; 2],
    pub(crate) vbank: usize,
    pub(crate) wram: [[u8; 0x1000]; 8],
    pub(crate) wbank: usize,
    pub(crate) oam: [u8; 160],
    pub(crate) hram: [u8; 128],
    /// 4 KB page tables for the common memory regions (null = take the slow path). Rebuilt by `update_pages`.
    rpage: [*const u8; 16],
    wpage: [*mut u8; 16],

    // ---- cartridge ----
    pub info: CartInfo,
    src: Option<&'static mut dyn RomSource>,
    cache: [[u8; 0x4000]; CACHE_SLOTS],
    slot_bank: [u16; CACHE_SLOTS],
    slot_stamp: [u32; CACHE_SLOTS],
    /// Banks that were in the cache when a state was taken (so that loading it can bring them back before they are needed).
    resident: [u16; CACHE_SLOTS],
    /// ROM banks read from the source since the start (cache misses).
    loads: u32,
    stamp: u32,
    lo_slot: usize,
    hi_slot: usize,
    /// A ROM read failed (card removed?): the missing bank reads as 0xFF.
    pub rom_error: bool,
    pub(crate) ram: [u8; RAM_MAX],
    pub(crate) ram_en: bool,
    pub(crate) ram_bank: usize,
    pub(crate) bank_lo: u16,
    pub(crate) bank_hi: u8,
    pub(crate) mbc1_mode: bool,
    /// MBC3: selected RTC register (0x08..0x0c) or 0 for RAM.
    pub(crate) rtc_sel: u8,
    pub(crate) rtc: [u8; 5],
    pub(crate) rtc_latched: [u8; 5],
    pub(crate) rtc_latch_prev: u8,
    pub(crate) rtc_dots: u32,
    /// Cartridge RAM was written since the last `take_dirty`.
    pub save_dirty: bool,

    // ---- timers, serial, joypad ----
    pub(crate) div: u16,
    pub(crate) tima: u8,
    pub(crate) tma: u8,
    pub(crate) tac: u8,
    pub(crate) tima_acc: u32,
    pub(crate) sb: u8,
    pub(crate) sc: u8,
    pub(crate) serial_cnt: i32,
    pub(crate) p1_sel: u8,
    pub serial_log: [u8; 256],
    pub serial_len: usize,
    /// Held buttons (`pad::*`), set by the host before each frame.
    pub pad: u8,
    pad_prev: u8,

    // ---- PPU ----
    pub(crate) cgb: bool,
    pub(crate) lcdc: u8,
    pub(crate) stat: u8,
    pub(crate) scy: u8,
    pub(crate) scx: u8,
    pub(crate) ly: u8,
    pub(crate) lyc: u8,
    pub(crate) bgp: u8,
    pub(crate) obp0: u8,
    pub(crate) obp1: u8,
    pub(crate) wy: u8,
    pub(crate) wx: u8,
    pub(crate) win_line: u8,
    pub(crate) mode: u8,
    pub(crate) line_dot: u32,
    pub(crate) stat_line: bool,
    pub(crate) frame_ready: bool,
    pub(crate) render_on: bool,
    pub(crate) bcps: u8,
    pub(crate) ocps: u8,
    pub(crate) bg_ram: [u8; 64],
    pub(crate) obj_ram: [u8; 64],
    /// RGB565 palette caches: 8 palettes x 4 colours each (DMG uses the first 4 of `bgpal`, first 8 of `objpal`).
    pub(crate) bgpal: [u16; 32],
    /// Of `bgpal`: per palette, the two-pixel word (pixel 0 in the low half) for each pair of 2-bit colour indexes (derived).
    pub(crate) bgpair: [[u32; 16]; 8],
    pub(crate) objpal: [u16; 32],
    pub(crate) pal_dirty: bool,
    /// The four grey shades a monochrome game is drawn with (a user setting, not part of a save state).
    pub(crate) dmg_pal: [u16; 4],
    pub(crate) opri: u8,
    pub(crate) hdma_src: u16,
    pub(crate) hdma_dst: u16,
    pub(crate) hdma_len: u8,
    pub(crate) hdma_active: bool,
    /// Per-line scratch: BG colour index (bits 0-1) | 0x80 when the BG tile forces priority over sprites.
    pub(crate) bgc: [u8; 160],
    pub(crate) objdone: [bool; 160],

    // ---- APU ----
    pub(crate) apu: apu::Apu,
    apu_acc: u32,

    // ---- output ----
    /// Output frame, RGB565, `SCREEN_W` x `SCREEN_H`.
    pub fb: Frame,
    frame_count: u32,
    stall: u32,
}

impl Gb {
    /// Build an emulator for the cartridge behind `src` (`rom_len` bytes) in `slot`, which must not move afterwards.
    pub fn init(
        slot: &'static mut core::mem::MaybeUninit<Gb>,
        src: &'static mut dyn RomSource,
        rom_len: usize,
    ) -> Result<&'static mut Gb, RomError> {
        let mut h = [0u8; 0x150];
        if !src.read(0x0, &mut h) {
            return Err(RomError::Unreadable);
        }
        let info = cart::parse_header(&h, rom_len)?;
        // SAFETY: all-zero is a valid bit pattern for every field except `src`, which is written right after.
        unsafe {
            core::ptr::write_bytes(slot.as_mut_ptr() as *mut u8, 0, core::mem::size_of::<Gb>());
            core::ptr::addr_of_mut!((*slot.as_mut_ptr()).src).write(Some(src));
        }
        let g: &'static mut Gb = unsafe { &mut *slot.as_mut_ptr() };
        g.info = info;
        g.dmg_pal = ppu::DMG_SHADES;
        g.slot_bank = [NO_BANK; CACHE_SLOTS];
        g.resident = [NO_BANK; CACHE_SLOTS];
        g.cgb = info.cgb;
        g.bank_lo = 1;
        g.hi_slot = 1;
        g.update_banks();
        g.boot_state();
        Ok(g)
    }

    /// Choose the four colours (lightest first, RGB565) a monochrome game is drawn with. Takes effect from the next frame.
    pub fn set_dmg_palette(&mut self, shades: [u16; 4]) {
        self.dmg_pal = shades;
        self.rebuild_all_pal();
    }

    /// Registers as the boot ROM leaves them.
    fn boot_state(&mut self) {
        if self.cgb {
            self.r = [0x00, 0x00, 0xff, 0x56, 0x00, 0x0d, 0x80, 0x11];
        } else {
            self.r = [0x00, 0x13, 0x00, 0xd8, 0x01, 0x4d, 0xb0, 0x01];
        }
        self.sp = 0xfffe;
        self.pc = 0x0100;
        self.if_ = 0xe1;
        self.lcdc = 0x91;
        self.stat = 0;
        self.mode = 1;
        self.ly = 0x90;
        self.bgp = 0xfc;
        self.obp0 = 0xff;
        self.obp1 = 0xff;
        self.tac = 0xf8;
        self.p1_sel = 0x30;
        self.wbank = 1;
        self.pal_dirty = true;
        self.stat_line = false;
        for i in 0..64 {
            self.bg_ram[i] = 0xff;
        }
        self.rebuild_all_pal();
        self.apu.reset_boot();
        let c = self.dmg_color(0);
        self.fb.0.fill(c);
        self.update_pages();
    }

    /// Run one frame. `render == false` skips drawing (frame skip); emulation stays exact.
    pub fn run_frame(&mut self, render: bool) {
        self.render_on = render;
        self.frame_ready = false;
        // joypad interrupt: a selected line going low
        let pressed = self.pad & !self.pad_prev;
        if pressed != 0 {
            let sel = (if self.p1_sel & 0x10 == 0 { 0x0f } else { 0 }) | (if self.p1_sel & 0x20 == 0 { 0xf0 } else { 0 });
            if pressed & sel != 0 {
                self.if_ |= 0x10;
            }
        }
        self.pad_prev = self.pad;
        let limit = ((FRAME_DOTS << self.speed) + 456) as u64;
        let start = self.done;
        self.deadline = self.next_event();
        loop {
            while self.pend < self.deadline {
                let c = self.step();
                self.pend += c;
            }
            self.sync();
            if self.frame_ready || self.done - start >= limit {
                break;
            }
        }
        self.sync();
        self.frame_count = self.frame_count.wrapping_add(1);
    }

    /// Apply the CPU clocks run so far to the timers, PPU and APU, and work out when the next event is due.
    #[inline]
    pub(crate) fn sync(&mut self) {
        if self.pend != 0 {
            let c = core::mem::take(&mut self.pend);
            self.tick(c);
            self.deadline = self.next_event();
        }
    }

    /// CPU clocks from now until something can raise an interrupt or finish a frame.
    pub(crate) fn next_event(&self) -> u32 {
        let mut d = 1 << 30;
        if self.lcdc & 0x80 != 0 {
            let target: u32 = match self.mode {
                2 => 80,
                3 => 80 + 172,
                _ => 456,
            };
            d = target.saturating_sub(self.line_dot) << self.speed;
        }
        if self.tac & 4 != 0 {
            let period = match self.tac & 3 {
                0 => 1024,
                1 => 16,
                2 => 64,
                _ => 256,
            };
            d = d.min((256 - self.tima as u32) * period - self.tima_acc.min(period - 1));
        }
        if self.serial_cnt > 0 {
            d = d.min(self.serial_cnt as u32);
        }
        d.max(1)
    }

    pub fn frame_count(&self) -> u32 {
        self.frame_count
    }

    /// Debug: execute one instruction. Returns the T-cycles used.
    #[doc(hidden)]
    pub fn debug_step(&mut self) -> u32 {
        self.deadline = self.next_event();
        let c = self.step();
        self.pend += c;
        self.sync();
        c
    }

    #[doc(hidden)]
    pub fn debug_peek(&mut self, a: u16) -> u8 {
        self.rd(a)
    }

    #[doc(hidden)]
    pub fn debug_regs(&self) -> [u16; 6] {
        [self.pc, self.sp, self.af(), self.bc(), self.de(), self.hl()]
    }

    /// Bytes the game sent over the serial port (blargg test ROMs print there); clears the log.
    pub fn take_serial(&mut self, out: &mut [u8]) -> usize {
        let n = self.serial_len.min(out.len());
        out[..n].copy_from_slice(&self.serial_log[..n]);
        self.serial_len = 0;
        n
    }

    pub fn is_cgb(&self) -> bool {
        self.cgb
    }

    // ------------------------------------------------------------------------------------------------ audio

    /// Start generating audio at `rate_hz` (mono, signed 16-bit). 0 stops it.
    pub fn audio_start(&mut self, rate_hz: u32) {
        self.apu.set_rate(rate_hz);
    }

    /// Take generated samples (call after `run_frame`; about `rate / 59.7` per frame). Returns how many were written.
    pub fn audio_read(&mut self, out: &mut [i16]) -> usize {
        self.apu.drain(out)
    }

    // ------------------------------------------------------------------------------------------------ saves

    /// The cartridge RAM itself (for saving it without a copy when there is no clock to append).
    pub fn ram(&self) -> &[u8] {
        &self.ram[..self.info.ram_bytes]
    }

    /// The cartridge RAM, writable (for loading a save straight into it).
    pub fn ram_mut(&mut self) -> &mut [u8] {
        let n = self.info.ram_bytes;
        &mut self.ram[..n]
    }

    /// Battery-backed data: cartridge RAM, then (MBC3 with a clock) the 5 RTC registers.
    pub fn save_len(&self) -> usize {
        if !self.info.battery {
            return 0;
        }
        self.info.ram_bytes + if self.info.rtc { 5 } else { 0 }
    }

    pub fn save_data(&self, out: &mut [u8]) -> usize {
        let n = self.save_len();
        if out.len() < n {
            return 0;
        }
        out[..self.info.ram_bytes].copy_from_slice(&self.ram[..self.info.ram_bytes]);
        if self.info.rtc {
            out[self.info.ram_bytes..n].copy_from_slice(&self.rtc);
        }
        n
    }

    pub fn load_save(&mut self, data: &[u8]) {
        let rb = self.info.ram_bytes;
        let n = data.len().min(rb);
        self.ram[..n].copy_from_slice(&data[..n]);
        if self.info.rtc && data.len() >= rb + 5 {
            self.rtc.copy_from_slice(&data[rb..rb + 5]);
        }
    }

    /// ROM banks read from the card so far (each costs a 16 KB read).
    pub fn bank_loads(&self) -> u32 {
        self.loads
    }

    /// How many ROM banks are in the cache right now (diagnostics).
    pub fn cached_banks(&self) -> usize {
        self.slot_bank.iter().filter(|&&b| b != NO_BANK).count()
    }

    /// True once after cartridge RAM changed.
    pub fn take_dirty(&mut self) -> bool {
        core::mem::replace(&mut self.save_dirty, false)
    }

    // ------------------------------------------------------------------------------------------------ ROM banks

    fn bank_slot(&mut self, bank: usize) -> usize {
        let b = bank as u16;
        for s in 0..CACHE_SLOTS {
            if self.slot_bank[s] == b {
                // a hit counts as a use: the slot that has gone unused longest is evicted (true LRU, not first-in first-out)
                self.stamp = self.stamp.wrapping_add(1);
                self.slot_stamp[s] = self.stamp;
                return s;
            }
        }
        // evict the least recently loaded slot that is not currently mapped
        let mut best = usize::MAX;
        let mut best_stamp = u32::MAX;
        for s in 0..CACHE_SLOTS {
            if s == self.lo_slot || s == self.hi_slot {
                continue;
            }
            if self.slot_bank[s] == NO_BANK {
                best = s;
                break;
            }
            if self.slot_stamp[s] < best_stamp {
                best_stamp = self.slot_stamp[s];
                best = s;
            }
        }
        self.loads = self.loads.wrapping_add(1);
        self.stamp = self.stamp.wrapping_add(1);
        self.slot_stamp[best] = self.stamp;
        self.slot_bank[best] = NO_BANK;
        let ok = match self.src.as_mut() {
            Some(src) => src.read(bank * 0x4000, &mut self.cache[best]),
            None => false,
        };
        if !ok {
            self.rom_error = true;
            self.cache[best].fill(0xff);
        }
        self.slot_bank[best] = b;
        best
    }

    /// Recompute which ROM banks are mapped after a mapper register write.
    pub(crate) fn update_banks(&mut self) {
        let nb = self.info.banks;
        let (lo, hi) = match self.info.mbc {
            Mbc::None => (0, 1),
            Mbc::M1 => {
                let lo5 = if self.bank_lo & 0x1f == 0 { 1 } else { self.bank_lo & 0x1f } as usize;
                let hi2 = (self.bank_hi & 3) as usize;
                let lo = if self.mbc1_mode { hi2 << 5 } else { 0 };
                (lo, (hi2 << 5) | lo5)
            }
            Mbc::M2 => (0, if self.bank_lo & 0xf == 0 { 1 } else { (self.bank_lo & 0xf) as usize }),
            Mbc::M3 => (0, if self.bank_lo & 0x7f == 0 { 1 } else { (self.bank_lo & 0x7f) as usize }),
            Mbc::M5 => (0, (self.bank_lo as usize & 0x1ff)),
        };
        let (lo, hi) = (lo % nb, hi % nb);
        let l = self.bank_slot(lo);
        self.lo_slot = l;
        let h = self.bank_slot(hi);
        self.hi_slot = h;
        // loading `h` may have evicted nothing mapped, but `l` could have been loaded after `hi_slot` was stale
        if self.slot_bank[l] != lo as u16 {
            self.lo_slot = self.bank_slot(lo);
        }
        self.ram_bank = match self.info.mbc {
            Mbc::M1 => {
                if self.mbc1_mode {
                    (self.bank_hi & 3) as usize
                } else {
                    0
                }
            }
            Mbc::M3 => self.ram_bank & 3,
            Mbc::M5 => self.ram_bank & 0xf,
            _ => 0,
        };
    }

    // ------------------------------------------------------------------------------------------------ bus

    /// Point the page tables at the current ROM banks, VRAM bank, cartridge RAM bank and WRAM bank.
    pub(crate) fn update_pages(&mut self) {
        // SAFETY: all pointers stay inside fields of `self`, which never moves after `init` (it lives in a static).
        unsafe {
            let c0 = self.cache[self.lo_slot].as_ptr();
            let c1 = self.cache[self.hi_slot].as_ptr();
            for i in 0..4 {
                self.rpage[i] = c0.add(i * 0x1000);
                self.rpage[4 + i] = c1.add(i * 0x1000);
                self.wpage[i] = core::ptr::null_mut();
                self.wpage[4 + i] = core::ptr::null_mut();
            }
            let v = self.vram[self.vbank].as_mut_ptr();
            self.rpage[8] = v;
            self.rpage[9] = v.add(0x1000);
            self.wpage[8] = v;
            self.wpage[9] = v.add(0x1000);
            let plain_ram = self.ram_en
                && self.info.mbc != Mbc::M2
                && !(self.info.mbc == Mbc::M3 && self.rtc_sel >= 8)
                && (self.ram_bank + 1) * 0x2000 <= self.info.ram_bytes;
            if plain_ram {
                let r = self.ram.as_ptr().add(self.ram_bank * 0x2000);
                self.rpage[0xa] = r;
                self.rpage[0xb] = r.add(0x1000);
            } else {
                self.rpage[0xa] = core::ptr::null();
                self.rpage[0xb] = core::ptr::null();
            }
            self.wpage[0xa] = core::ptr::null_mut();
            self.wpage[0xb] = core::ptr::null_mut();
            let w0 = self.wram[0].as_mut_ptr();
            let wb = self.wram[self.wbank].as_mut_ptr();
            self.rpage[0xc] = w0;
            self.wpage[0xc] = w0;
            self.rpage[0xe] = w0;
            self.wpage[0xe] = w0;
            self.rpage[0xd] = wb;
            self.wpage[0xd] = wb;
            self.rpage[0xf] = core::ptr::null();
            self.wpage[0xf] = core::ptr::null_mut();
        }
    }

    #[inline(always)]
    pub(crate) fn rd(&mut self, a: u16) -> u8 {
        let p = self.rpage[(a >> 12) as usize];
        if !p.is_null() {
            // SAFETY: a page pointer addresses 4 KB inside `self`; the offset is below 0x1000.
            return unsafe { *p.add((a & 0xfff) as usize) };
        }
        self.rd_slow(a)
    }

    #[inline(never)]
    fn rd_slow(&mut self, a: u16) -> u8 {
        if a >= 0xff80 {
            return if a == 0xffff { self.ie } else { self.hram[(a - 0xff80) as usize] };
        }
        match a >> 12 {
            0xa | 0xb => self.ram_rd(a),
            0xf => {
                if a < 0xfe00 {
                    self.wram[self.wbank][(a & 0xfff) as usize]
                } else if a < 0xfea0 {
                    self.oam[(a - 0xfe00) as usize]
                } else if a < 0xff00 {
                    0xff
                } else {
                    self.io_rd(a as u8)
                }
            }
            _ => 0xff,
        }
    }

    #[inline(always)]
    pub(crate) fn wr(&mut self, a: u16, v: u8) {
        let p = self.wpage[(a >> 12) as usize];
        if !p.is_null() {
            // SAFETY: as in `rd`.
            unsafe { *p.add((a & 0xfff) as usize) = v };
            return;
        }
        self.wr_slow(a, v)
    }

    #[inline(never)]
    fn wr_slow(&mut self, a: u16, v: u8) {
        if a >= 0xff80 {
            if a == 0xffff {
                self.ie = v;
            } else {
                self.hram[(a - 0xff80) as usize] = v;
            }
            return;
        }
        match a >> 12 {
            0..=7 => self.mbc_wr(a, v),
            0xa | 0xb => self.ram_wr(a, v),
            _ => {
                if a < 0xfe00 {
                    self.wram[self.wbank][(a & 0xfff) as usize] = v;
                } else if a < 0xfea0 {
                    self.oam[(a - 0xfe00) as usize] = v;
                } else if a >= 0xff00 {
                    self.io_wr(a as u8, v);
                }
            }
        }
    }

    fn ram_rd(&mut self, a: u16) -> u8 {
        if !self.ram_en {
            return 0xff;
        }
        match self.info.mbc {
            Mbc::M2 => self.ram[(a & 0x1ff) as usize] | 0xf0,
            Mbc::M3 if self.rtc_sel >= 8 => self.rtc_latched[(self.rtc_sel - 8) as usize],
            _ => {
                let o = self.ram_bank * 0x2000 + (a & 0x1fff) as usize;
                if o < self.info.ram_bytes {
                    self.ram[o]
                } else {
                    0xff
                }
            }
        }
    }

    fn ram_wr(&mut self, a: u16, v: u8) {
        if !self.ram_en {
            return;
        }
        match self.info.mbc {
            Mbc::M2 => {
                self.ram[(a & 0x1ff) as usize] = v & 0xf;
                self.save_dirty = true;
            }
            Mbc::M3 if self.rtc_sel >= 8 => {
                let i = (self.rtc_sel - 8) as usize;
                let m = [0x3f, 0x3f, 0x1f, 0xff, 0xc1][i];
                self.rtc[i] = v & m;
                self.rtc_latched[i] = v & m;
                self.save_dirty = true;
            }
            _ => {
                let o = self.ram_bank * 0x2000 + (a & 0x1fff) as usize;
                if o < self.info.ram_bytes {
                    self.ram[o] = v;
                    self.save_dirty = true;
                }
            }
        }
    }

    fn mbc_wr(&mut self, a: u16, v: u8) {
        self.mbc_wr_inner(a, v);
        self.update_pages();
    }

    fn mbc_wr_inner(&mut self, a: u16, v: u8) {
        match self.info.mbc {
            Mbc::None => {}
            Mbc::M1 => match a >> 13 {
                0 => self.ram_en = v & 0xf == 0xa,
                1 => {
                    self.bank_lo = v as u16 & 0x1f;
                    self.update_banks();
                }
                2 => {
                    self.bank_hi = v & 3;
                    self.update_banks();
                }
                _ => {
                    self.mbc1_mode = v & 1 != 0;
                    self.update_banks();
                }
            },
            Mbc::M2 => {
                if a < 0x4000 {
                    if a & 0x100 == 0 {
                        self.ram_en = v & 0xf == 0xa;
                    } else {
                        self.bank_lo = (v & 0xf) as u16;
                        self.update_banks();
                    }
                }
            }
            Mbc::M3 => match a >> 13 {
                0 => self.ram_en = v & 0xf == 0xa,
                1 => {
                    self.bank_lo = v as u16 & 0x7f;
                    self.update_banks();
                }
                2 => {
                    if v <= 3 {
                        self.ram_bank = v as usize;
                        self.rtc_sel = 0;
                    } else if (0x08..=0x0c).contains(&v) {
                        self.rtc_sel = v;
                    }
                }
                _ => {
                    if self.rtc_latch_prev == 0 && v == 1 {
                        self.rtc_latched = self.rtc;
                    }
                    self.rtc_latch_prev = v;
                }
            },
            Mbc::M5 => match a >> 12 {
                0 | 1 => self.ram_en = v & 0xf == 0xa,
                2 => {
                    self.bank_lo = (self.bank_lo & 0x100) | v as u16;
                    self.update_banks();
                }
                3 => {
                    self.bank_lo = (self.bank_lo & 0xff) | ((v as u16 & 1) << 8);
                    self.update_banks();
                }
                4 | 5 => {
                    self.ram_bank = (v & 0xf) as usize;
                }
                _ => {}
            },
        }
    }

    // ------------------------------------------------------------------------------------------------ I/O

    fn io_rd(&mut self, a: u8) -> u8 {
        self.sync();
        match a {
            0x00 => {
                let mut v = 0xcf | self.p1_sel;
                if self.p1_sel & 0x10 == 0 {
                    v &= !(self.pad & 0x0f);
                }
                if self.p1_sel & 0x20 == 0 {
                    v &= !(self.pad >> 4);
                }
                v
            }
            0x01 => self.sb,
            0x02 => self.sc | if self.cgb { 0x7c } else { 0x7e },
            0x04 => (self.div >> 8) as u8,
            0x05 => self.tima,
            0x06 => self.tma,
            0x07 => self.tac | 0xf8,
            0x0f => self.if_ | 0xe0,
            0x10..=0x3f => self.apu.read(a),
            0x40 => self.lcdc,
            0x41 => {
                let lyc = if self.ly == self.lyc { 4 } else { 0 };
                let m = if self.lcdc & 0x80 != 0 { self.mode } else { 0 };
                0x80 | (self.stat & 0x78) | lyc | m
            }
            0x42 => self.scy,
            0x43 => self.scx,
            0x44 => self.ly,
            0x45 => self.lyc,
            0x46 => 0xff,
            0x47 => self.bgp,
            0x48 => self.obp0,
            0x49 => self.obp1,
            0x4a => self.wy,
            0x4b => self.wx,
            0x4d if self.cgb => 0x7e | ((self.speed & 1) << 7) | self.key1_armed as u8,
            0x4f if self.cgb => 0xfe | self.vbank as u8,
            0x55 if self.cgb => {
                if self.hdma_active {
                    self.hdma_len & 0x7f
                } else {
                    0xff
                }
            }
            0x68 if self.cgb => self.bcps | 0x40,
            0x69 if self.cgb => self.bg_ram[(self.bcps & 0x3f) as usize],
            0x6a if self.cgb => self.ocps | 0x40,
            0x6b if self.cgb => self.obj_ram[(self.ocps & 0x3f) as usize],
            0x6c if self.cgb => self.opri | 0xfe,
            0x70 if self.cgb => self.wbank as u8 | 0xf8,
            _ => 0xff,
        }
    }

    fn io_wr(&mut self, a: u8, v: u8) {
        self.sync();
        self.io_wr_inner(a, v);
        self.deadline = self.next_event();
    }

    fn io_wr_inner(&mut self, a: u8, v: u8) {
        match a {
            0x00 => {
                self.p1_sel = v & 0x30;
            }
            0x01 => self.sb = v,
            0x02 => {
                self.sc = v & 0x83;
                if v & 0x81 == 0x81 {
                    if self.serial_len < self.serial_log.len() {
                        self.serial_log[self.serial_len] = self.sb;
                        self.serial_len += 1;
                    }
                    self.serial_cnt = 4096 * 8 / 8;
                }
            }
            0x04 => {
                self.div = 0;
                self.tima_acc = 0;
            }
            0x05 => self.tima = v,
            0x06 => self.tma = v,
            0x07 => {
                self.tac = v & 7;
                self.tima_acc = 0;
            }
            0x0f => self.if_ = v & 0x1f,
            0x10..=0x3f => self.apu.write(a, v),
            0x40 => self.write_lcdc(v),
            0x41 => {
                self.stat = v & 0x78;
                self.update_stat();
            }
            0x42 => self.scy = v,
            0x43 => self.scx = v,
            0x44 => {}
            0x45 => {
                self.lyc = v;
                self.update_stat();
            }
            0x46 => self.oam_dma(v),
            0x47 => {
                self.bgp = v;
                self.pal_dirty = true;
            }
            0x48 => {
                self.obp0 = v;
                self.pal_dirty = true;
            }
            0x49 => {
                self.obp1 = v;
                self.pal_dirty = true;
            }
            0x4a => self.wy = v,
            0x4b => self.wx = v,
            0x4d if self.cgb => self.key1_armed = v & 1 != 0,
            0x4f if self.cgb => {
                self.vbank = (v & 1) as usize;
                self.update_pages();
            }
            0x51 if self.cgb => self.hdma_src = (self.hdma_src & 0x00ff) | ((v as u16) << 8),
            0x52 if self.cgb => self.hdma_src = (self.hdma_src & 0xff00) | (v & 0xf0) as u16,
            0x53 if self.cgb => self.hdma_dst = (self.hdma_dst & 0x00ff) | (((v & 0x1f) as u16) << 8),
            0x54 if self.cgb => self.hdma_dst = (self.hdma_dst & 0xff00) | (v & 0xf0) as u16,
            0x55 if self.cgb => self.hdma_start(v),
            0x68 if self.cgb => self.bcps = v & 0xbf,
            0x69 if self.cgb => self.pal_write(false, v),
            0x6a if self.cgb => self.ocps = v & 0xbf,
            0x6b if self.cgb => self.pal_write(true, v),
            0x6c if self.cgb => self.opri = v & 1,
            0x70 if self.cgb => {
                let b = (v & 7) as usize;
                self.wbank = if b == 0 { 1 } else { b };
                self.update_pages();
            }
            _ => {}
        }
    }

    fn oam_dma(&mut self, v: u8) {
        let base = (v as u16) << 8;
        // sources above 0xDFFF mirror work RAM
        let base = if base >= 0xe000 { base - 0x2000 } else { base };
        for i in 0..160u16 {
            let b = self.rd(base + i);
            self.oam[i as usize] = b;
        }
    }

    // ------------------------------------------------------------------------------------------------ time

    /// Advance everything but the CPU by `cycles` CPU clocks.
    pub(crate) fn tick(&mut self, cycles: u32) {
        let cycles = cycles + core::mem::take(&mut self.stall);
        self.done += cycles as u64;
        // DIV / TIMA run on the CPU clock
        self.div = self.div.wrapping_add(cycles as u16);
        if self.tac & 4 != 0 {
            self.tima_acc += cycles;
            let period = match self.tac & 3 {
                0 => 1024,
                1 => 16,
                2 => 64,
                _ => 256,
            };
            while self.tima_acc >= period {
                self.tima_acc -= period;
                let (v, o) = self.tima.overflowing_add(1);
                if o {
                    self.tima = self.tma;
                    self.if_ |= 4;
                } else {
                    self.tima = v;
                }
            }
        }
        if self.serial_cnt > 0 {
            self.serial_cnt -= cycles as i32;
            if self.serial_cnt <= 0 {
                self.serial_cnt = 0;
                self.sc &= !0x80;
                self.sb = 0xff;
                self.if_ |= 8;
            }
        }
        let dots = cycles >> self.speed;
        self.ppu_advance(dots);
        self.apu_acc += dots;
        if self.apu_acc >= 190 {
            let d = core::mem::take(&mut self.apu_acc);
            self.apu.run(d);
        }
        if self.info.rtc {
            self.rtc_dots += dots;
            while self.rtc_dots >= 4_194_304 {
                self.rtc_dots -= 4_194_304;
                self.rtc_second();
            }
        }
    }

    fn rtc_second(&mut self) {
        if self.rtc[4] & 0x40 != 0 {
            return;
        }
        self.rtc[0] += 1;
        if self.rtc[0] < 60 {
            return;
        }
        self.rtc[0] = 0;
        self.rtc[1] += 1;
        if self.rtc[1] < 60 {
            return;
        }
        self.rtc[1] = 0;
        self.rtc[2] += 1;
        if self.rtc[2] < 24 {
            return;
        }
        self.rtc[2] = 0;
        let days = (self.rtc[3] as u16 | ((self.rtc[4] as u16 & 1) << 8)) + 1;
        self.rtc[3] = days as u8;
        if days >= 512 {
            self.rtc[4] = (self.rtc[4] & 0xc0) | 0x80; // day counter carry
            self.rtc[3] = 0;
        } else {
            self.rtc[4] = (self.rtc[4] & 0xfe) | ((days >> 8) as u8 & 1);
        }
    }

    #[inline]
    pub(crate) fn af(&self) -> u16 {
        ((self.r[7] as u16) << 8) | self.r[6] as u16
    }
    #[inline]
    pub(crate) fn bc(&self) -> u16 {
        ((self.r[0] as u16) << 8) | self.r[1] as u16
    }
    #[inline]
    pub(crate) fn de(&self) -> u16 {
        ((self.r[2] as u16) << 8) | self.r[3] as u16
    }
    #[inline]
    pub(crate) fn hl(&self) -> u16 {
        ((self.r[4] as u16) << 8) | self.r[5] as u16
    }
}
