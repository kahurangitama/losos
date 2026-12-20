//! Save states: the whole machine (CPU, RAM, video and sound state, cartridge mapper and RAM) in one flat file.
//!
//! The ROM is not part of a state (it is reloaded from the card). The ROM bank cache is borrowed as the staging buffer,
//! so no extra RAM is needed: [`Gb::save_state`] writes into it and the app copies the bytes to the card, [`Gb::scratch`]
//! hands it out for reading a file, [`Gb::load_state`] applies it. Either way the cache is empty afterwards and refills by
//! itself (the two mapped banks at once).
//!
//! File layout (little endian):
//! ```text
//!   0  "GBS1"          magic
//!   4  u32             layout tag (state format + size of the sound state: a build that changes the layout refuses old files)
//!   8  u32             payload length (thumbnail + machine)
//!  12  u32             FNV-1a of the payload
//!  16  u32             time stamp given by the app (seconds, 0 = unknown)
//!  20  u32             emulated frames played when the state was taken
//!  24  u32             cartridge id (title, banks, RAM size): a state of another game is refused
//!  28  u32             reserved (0)
//!  32  THUMB_W*THUMB_H u16 thumbnail (RGB565)
//!      machine state, written field by field by `Gb::visit` (the same function reads and writes, so they cannot drift)
//! ```
use super::*;

pub const THUMB_W: usize = 80;
pub const THUMB_H: usize = 72;
pub const THUMB_BYTES: usize = THUMB_W * THUMB_H * 2;
/// Bytes before the thumbnail.
pub const HEADER: usize = 32;
const FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateError {
    /// Not a state file, damaged, or made by an incompatible build.
    Bad,
    /// A state of another game.
    OtherGame,
    /// The scratch buffer is too small (cannot happen with the real cache; for tests).
    TooBig,
}

/// What the slot list shows about a state file (from its first `HEADER + THUMB_BYTES` bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peek {
    pub stamp: u32,
    pub frames: u32,
}

/// One walk over the machine's fields, either copying them out or copying them in.
trait Walk {
    fn raw(&mut self, p: *mut u8, n: usize);
}

/// Adds up the size of the fields without copying anything (to check a file before the machine is touched).
struct Size(usize);

impl Walk for Size {
    fn raw(&mut self, _: *mut u8, n: usize) {
        self.0 += n;
    }
}

struct Out {
    dst: *mut u8,
    cap: usize,
    n: usize,
    over: bool,
}

impl Walk for Out {
    fn raw(&mut self, p: *mut u8, n: usize) {
        if self.n + n > self.cap {
            self.over = true;
            return;
        }
        // SAFETY: `dst` has `cap` bytes, `p` points at `n` bytes of a field of the machine.
        unsafe { core::ptr::copy_nonoverlapping(p as *const u8, self.dst.add(self.n), n) };
        self.n += n;
    }
}

struct In {
    src: *const u8,
    len: usize,
    n: usize,
    over: bool,
}

impl Walk for In {
    fn raw(&mut self, p: *mut u8, n: usize) {
        if self.n + n > self.len {
            self.over = true;
            return;
        }
        // SAFETY: as above, the other way round. The payload passed its checksum and was written by this very layout.
        unsafe { core::ptr::copy_nonoverlapping(self.src.add(self.n), p, n) };
        self.n += n;
    }
}

macro_rules! fields {
    ($w:expr; $($f:expr),+ $(,)?) => {
        $( $w.raw(core::ptr::addr_of_mut!($f) as *mut u8, core::mem::size_of_val(&$f)); )+
    };
}

fn fnv(b: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &x in b {
        h = (h ^ x as u32).wrapping_mul(0x0100_0193);
    }
    h
}

fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn get32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn layout_tag() -> u32 {
    FORMAT | ((core::mem::size_of::<apu::Apu>() as u32) << 8) | ((CACHE_SLOTS as u32) << 24)
}

/// Read the header of a state file (`b` holds at least the first `HEADER` bytes).
pub fn peek(b: &[u8]) -> Option<Peek> {
    if b.len() < HEADER || &b[..4] != b"GBS1" || get32(b, 4) != layout_tag() {
        return None;
    }
    Some(Peek { stamp: get32(b, 16), frames: get32(b, 20) })
}

/// The thumbnail inside the first `HEADER + THUMB_BYTES` bytes of a state file, as pixels (copied into `out`).
pub fn thumbnail(b: &[u8], out: &mut [u16; THUMB_W * THUMB_H]) -> bool {
    if peek(b).is_none() || b.len() < HEADER + THUMB_BYTES {
        return false;
    }
    for (i, p) in out.iter_mut().enumerate() {
        *p = u16::from_le_bytes([b[HEADER + 2 * i], b[HEADER + 2 * i + 1]]);
    }
    true
}

#[inline]
fn avg4(a: u16, b: u16, c: u16, d: u16) -> u16 {
    let ch = |m: u16, s: u16| ((a >> s & m) + (b >> s & m) + (c >> s & m) + (d >> s & m)) / 4;
    ch(31, 11) << 11 | ch(63, 5) << 5 | ch(31, 0)
}

impl Gb {
    fn cart_id(&self) -> u32 {
        let mut h = fnv(&self.info.title);
        h = h.wrapping_mul(31).wrapping_add(self.info.banks as u32);
        h = h.wrapping_mul(31).wrapping_add(self.info.ram_bytes as u32);
        h.wrapping_mul(31).wrapping_add(self.cgb as u32)
    }

    /// The machine's fields in file order.
    fn visit(&mut self, w: &mut dyn Walk) {
        fields!(w; self.r, self.sp, self.pc, self.ime, self.halted, self.halt_bug, self.special, self.done, self.if_, self.ie,
            self.speed, self.key1_armed, self.pend, self.deadline);
        fields!(w; self.vram, self.wram, self.oam, self.hram);
        // bank numbers are `usize` in memory; the file always holds them as u32 so that every target reads every file
        let mut banks = [self.vbank as u32, self.wbank as u32, self.ram_bank as u32];
        fields!(w; banks);
        (self.vbank, self.wbank, self.ram_bank) = ((banks[0] & 1) as usize, (banks[1] & 7) as usize, banks[2] as usize);
        fields!(w; self.ram_en, self.bank_lo, self.bank_hi, self.mbc1_mode, self.rtc_sel, self.rtc,
            self.rtc_latched, self.rtc_latch_prev, self.rtc_dots);
        w.raw(self.ram.as_mut_ptr(), self.info.ram_bytes);
        fields!(w; self.div, self.tima, self.tma, self.tac, self.tima_acc, self.sb, self.sc, self.serial_cnt, self.p1_sel,
            self.pad_prev);
        fields!(w; self.lcdc, self.stat, self.scy, self.scx, self.ly, self.lyc, self.bgp, self.obp0, self.obp1, self.wy,
            self.wx, self.win_line, self.mode, self.line_dot, self.stat_line, self.bcps, self.ocps, self.bg_ram,
            self.obj_ram, self.opri, self.hdma_src, self.hdma_dst, self.hdma_len, self.hdma_active);
        fields!(w; self.apu, self.apu_acc, self.frame_count, self.stall, self.resident);
    }

    fn cache_bytes(&mut self) -> &mut [u8] {
        // SAFETY: `cache` is a plain byte array inside `self`; nothing reads ROM from it until `refill_cache`.
        unsafe { core::slice::from_raw_parts_mut(self.cache.as_mut_ptr() as *mut u8, CACHE_SLOTS * 0x4000) }
    }

    fn refill_cache(&mut self) {
        self.slot_bank = [NO_BANK; CACHE_SLOTS];
        self.update_banks();
        self.update_pages();
    }

    /// After a load: bring the banks back that the saved game had in its cache, so that it does not stutter while they are
    /// fetched one by one from the card.
    fn preload_banks(&mut self) {
        let list = self.resident;
        for b in list {
            if b != NO_BANK && (b as usize) < self.info.banks && !self.rom_error {
                self.bank_slot(b as usize);
            }
        }
        self.resident = [NO_BANK; CACHE_SLOTS];
        // the two mapped banks must still be the ones the pages point at
        self.update_banks();
        self.update_pages();
    }

    /// Serialise the machine into the ROM cache and return the file bytes (valid until the next call into `self`).
    /// `stamp` is stored for the slot list. The emulator must be between two frames.
    pub fn save_state(&mut self, stamp: u32) -> Result<&[u8], StateError> {
        self.resident = self.slot_bank;
        self.slot_bank = [NO_BANK; CACHE_SLOTS];
        let id = self.cart_id();
        let frames = self.frame_count;
        // the picture of the last frame, halved, for the slot list
        let mut thumb = [0u16; THUMB_W * THUMB_H];
        for y in 0..THUMB_H {
            for x in 0..THUMB_W {
                let o = 2 * y * SCREEN_W + 2 * x;
                let f = &self.fb.0;
                thumb[y * THUMB_W + x] = avg4(f[o], f[o + 1], f[o + SCREEN_W], f[o + SCREEN_W + 1]);
            }
        }
        let (dst, cap) = {
            let b = self.cache_bytes();
            (b.as_mut_ptr(), b.len())
        };
        let mut out = Out { dst, cap, n: HEADER + THUMB_BYTES, over: false };
        // SAFETY: `dst` is the start of the cache, `cap` its length; `visit` never touches the cache.
        let head = unsafe { core::slice::from_raw_parts_mut(dst, HEADER + THUMB_BYTES) };
        for (i, p) in thumb.iter().enumerate() {
            head[HEADER + 2 * i..HEADER + 2 * i + 2].copy_from_slice(&p.to_le_bytes());
        }
        self.visit(&mut out);
        if out.over {
            self.refill_cache();
            return Err(StateError::TooBig);
        }
        let n = out.n;
        let all = unsafe { core::slice::from_raw_parts_mut(dst, n) };
        all[..4].copy_from_slice(b"GBS1");
        put32(all, 4, layout_tag());
        put32(all, 8, (n - HEADER) as u32);
        put32(all, 12, fnv(&all[HEADER..]));
        put32(all, 16, stamp);
        put32(all, 20, frames);
        put32(all, 24, id);
        put32(all, 28, 0);
        // The two mapped banks are gone from the cache until `end_state`; the caller must call it after writing the file.
        Ok(unsafe { core::slice::from_raw_parts(dst, n) })
    }

    /// Call after `save_state`'s bytes have been written out: reloads the ROM banks the cache had to give up.
    pub fn end_state(&mut self) {
        self.refill_cache();
    }

    /// The ROM cache as a byte buffer to read a state file into (empties the cache; `load_state` or `end_state` refills it).
    pub fn scratch(&mut self) -> &mut [u8] {
        self.slot_bank = [NO_BANK; CACHE_SLOTS];
        self.cache_bytes()
    }

    /// Apply the state file of `len` bytes that was read into [`Gb::scratch`]. On `Err` nothing was changed.
    pub fn load_state(&mut self, len: usize) -> Result<(), StateError> {
        let id = self.cart_id();
        let (src, cap) = {
            let b = self.cache_bytes();
            (b.as_ptr(), b.len())
        };
        let r = self.apply_state(src, len.min(cap), id);
        self.refill_cache();
        if r.is_ok() {
            self.preload_banks();
        }
        r
    }

    fn apply_state(&mut self, src: *const u8, len: usize, id: u32) -> Result<(), StateError> {
        if len < HEADER + THUMB_BYTES {
            return Err(StateError::Bad);
        }
        // SAFETY: `src` is the cache, `len` bytes of it are initialised (the caller just read a file into them).
        let b = unsafe { core::slice::from_raw_parts(src, len) };
        if peek(b).is_none() || get32(b, 8) as usize != len - HEADER || get32(b, 12) != fnv(&b[HEADER..]) {
            return Err(StateError::Bad);
        }
        if get32(b, 24) != id {
            return Err(StateError::OtherGame);
        }
        // the payload must be exactly as long as this machine's fields: otherwise it is refused before anything changes
        let mut size = Size(HEADER + THUMB_BYTES);
        self.visit(&mut size);
        if size.0 != len {
            return Err(StateError::Bad);
        }
        let mut rd = In { src, len, n: HEADER + THUMB_BYTES, over: false };
        // the new state is complete and checked: from here on the machine is overwritten
        self.visit(&mut rd);
        self.pal_dirty = true;
        self.rebuild_all_pal();
        self.rom_error = false;
        self.frame_ready = false;
        Ok(())
    }
}
