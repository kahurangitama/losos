//! Small, fast NES core for slow ARM targets. No heap, no OS dependencies.
//!
//! * 6502 interpreter with cycle counts (official opcodes + the common unofficial ones).
//! * Scanline PPU: each visible line is rendered from the PPU state at the start of the line, then the CPU
//!   runs for the line's cycles (so writes in HBlank affect the next line). Sprite-0 hit is placed at its
//!   dot position inside the line. MMC3 IRQ is clocked once per rendered line.
//! * Mappers: 0 NROM, 1 MMC1, 2 UxROM, 3 CNROM, 4 MMC3, 7 AxROM, 11 Color Dreams, 66 GxROM.
//! * APU: pulse x2, triangle, noise, DMC, frame counter and non-linear mixer; mono samples are pulled with
//!   `audio_start` / `audio_read` after each frame (see `apu.rs` for what is not modelled).
//!
//! The ROM image is borrowed (`&'static [u8]`), so a caller loads it into whatever memory it has.
#![no_std]

mod apu;
mod cart;
mod cpu;
mod ppu;

pub use cart::{parse_header, RomError, RomInfo};

/// Visible output: 256x240 cropped by 8 pixels on each side.
pub const SCREEN_W: usize = 240;
pub const SCREEN_H: usize = 240;

/// Controller bits (`Nes::pad`).
pub mod pad {
    pub const A: u8 = 1;
    pub const B: u8 = 2;
    pub const SELECT: u8 = 4;
    pub const START: u8 = 8;
    pub const UP: u8 = 16;
    pub const DOWN: u8 = 32;
    pub const LEFT: u8 = 64;
    pub const RIGHT: u8 = 128;
}

pub struct Nes {
    // ---- CPU ----
    pub(crate) pc: u16,
    pub(crate) a: u8,
    pub(crate) x: u8,
    pub(crate) y: u8,
    pub(crate) sp: u8,
    /// Last ALU result: N = bit 7, Z = (nz == 0 || bit 8 set; bit 8 is only used by BIT / PLP).
    pub(crate) nz: u16,
    pub(crate) c: u8,
    /// V (0x40), D (0x08), I (0x04) in their P-register positions.
    pub(crate) pf: u8,
    pub(crate) nmi_pending: bool,
    pub(crate) irq_line: bool,
    pub(crate) ram: [u8; 0x800],
    pub(crate) prg_ram: [u8; 0x2000],
    /// CPU cycles stolen by OAM DMA, charged to the running budget.
    pub(crate) stall: i32,

    // ---- cartridge ----
    pub(crate) prg_rom: &'static [u8],
    pub(crate) chr_rom: &'static [u8],
    pub(crate) prg: [*const u8; 4], // 8 KB banks at $8000, $A000, $C000, $E000
    pub(crate) chr: [*const u8; 8], // 1 KB banks at $0000..$1FFF
    pub(crate) chr_is_ram: bool,
    pub(crate) chr_ram: [u8; 0x8000],
    pub(crate) mapper: cart::Mapper,
    pub(crate) pal_timing: bool,
    pub(crate) apu: apu::Apu,

    // ---- PPU ----
    pub(crate) ctrl: u8,
    pub(crate) mask: u8,
    pub(crate) status: u8,
    pub(crate) oam_addr: u8,
    pub(crate) v_addr: u16,
    pub(crate) t_addr: u16,
    pub(crate) fine_x: u8,
    pub(crate) w: bool,
    pub(crate) read_buf: u8,
    pub(crate) vram: [u8; 0x1000],
    pub(crate) nt_map: [u16; 4],
    pub(crate) palette: [u8; 32],
    pub(crate) oam: [u8; 256],
    /// Background line as RGB565 pairs (272 px), before the fine-x shift; `opq[t]` = opaque-pixel mask of tile t.
    pub(crate) lbuf: [u32; 136],
    pub(crate) opq: [u8; 34],
    /// Colour caches (rebuilt when the palette or the grayscale bit changes).
    pub(crate) pr: [u16; 32],
    pub(crate) pair: [u32; 64],
    pub(crate) pal_dirty: bool,
    pub(crate) sprite0_hit_x: i16,
    pub(crate) scanline: u16,

    // ---- input ----
    /// Current state of controller 1 and 2 (`pad::*`), set by the host before each frame.
    pub pad: [u8; 2],
    shift: [u8; 2],
    strobe: bool,

    /// Output frame, RGB565, `SCREEN_W` x `SCREEN_H`.
    pub fb: [u16; SCREEN_W * SCREEN_H],
    pub(crate) colors: [u16; 64],
    frame_count: u32,
    line_cycles_acc: u32,
    carry: i32,
}

impl Nes {
    /// Build an emulator for `rom` (an iNES file) in `slot`, which must not move afterwards
    /// (bank pointers point into `slot` itself for CHR RAM).
    pub fn init(slot: &'static mut core::mem::MaybeUninit<Nes>, rom: &'static [u8]) -> Result<&'static mut Nes, RomError> {
        let info = parse_header(rom)?;
        // SAFETY: all-zero is a valid bit pattern for every field (integers, bools, null pointers,
        // arrays, and empty slices are re-assigned below before first use).
        unsafe { core::ptr::write_bytes(slot.as_mut_ptr() as *mut u8, 0, core::mem::size_of::<Nes>()) };
        let n: &'static mut Nes = unsafe { &mut *slot.as_mut_ptr() };
        n.prg_rom = &rom[info.prg_offset..info.prg_offset + info.prg_len];
        n.chr_rom = &rom[info.chr_offset..info.chr_offset + info.chr_len];
        n.chr_is_ram = info.chr_len == 0;
        n.pal_timing = info.pal;
        n.apu.reset(info.pal);
        n.mapper = cart::Mapper::new(&info);
        n.colors = ppu::build_palette();
        n.pal_dirty = true;
        n.cart_reset(&info);
        n.cpu_reset();
        Ok(n)
    }

    /// Run one frame. `render == false` skips drawing (frame skip) but keeps game logic exact.
    pub fn run_frame(&mut self, render: bool) {
        self.run_frame_impl(render);
        self.frame_count = self.frame_count.wrapping_add(1);
    }

    /// Start generating audio at `rate_hz` (mono, signed 16-bit). 0 stops it.
    pub fn audio_start(&mut self, rate_hz: u32) {
        self.apu.set_rate(rate_hz);
    }

    /// Take generated samples (call after `run_frame`; ~`rate / 60` per frame). Returns how many were written.
    /// Samples not taken within a few frames are dropped.
    pub fn audio_read(&mut self, out: &mut [i16]) -> usize {
        self.apu.drain(out)
    }

    /// Debug: execute exactly one instruction (or interrupt entry); returns [pc, a, x, y, sp, p] before it.
    #[doc(hidden)]
    pub fn debug_step(&mut self) -> [u16; 6] {
        let st = [self.pc, self.a as u16, self.x as u16, self.y as u16, self.sp as u16, self.get_p_pub() as u16];
        self.run_cpu(1);
        st
    }

    #[doc(hidden)]
    pub fn debug_ram(&self) -> &[u8] {
        &self.ram
    }

    pub fn frame_count(&self) -> u32 {
        self.frame_count
    }

    /// 60 or 50 Hz.
    pub fn is_pal(&self) -> bool {
        self.pal_timing
    }
}
