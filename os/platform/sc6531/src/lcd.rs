//! SC6531E LCM bus (command/data to the panel) and LCDC (framebuffer -> panel DMA).
//!
//! Sequences follow the hardware-proven fpdoom project: LCM block at 0x2080_0000 with the panel
//! windows at 0x6000_0000 (index 0 = command, index 1 = data at +0x2_0000), LCDC at 0x20d0_0000.
use crate::hw::*;
use sc_hal::layer::{Blend, Layer, Pixels};
use sc_hal::{ramp_rgb565, ramp_rgb666, ColorMode, Display, LcdBus, McuTiming, Picture, Rows};

const LCM_REG: usize = 0x2080_0000;
const LCDC: usize = 0x20d0_0000;
const BACKLIGHT_CTRL: u32 = 0x8200_1400 + 0x13c; // ANA_WHTLED_CTRL

fn lcm_cr(off: usize) -> usize {
    LCM_REG + off
}

fn wait_idle() {
    for _ in 0..1_000_000 {
        if rd(lcm_cr(0)) & 2 == 0 {
            return;
        }
    }
}

/// AHB clock in MHz (LCM timing basis).
fn ahb_mhz() -> u32 {
    let sel = rd(0x8b00_004c);
    if sel & 4 != 0 {
        return 104;
    }
    let cpu = [26, 104, 208, 208][(sel & 3) as usize];
    cpu / 2
}

pub struct Lcm {
    cs: u32,
}

impl Lcm {
    /// Power the block, pulse the panel reset (unless the backlight is already lit by the
    /// vendor boot code, in which case the panel is left running) and select the slowest timings.
    pub fn new(cs: u32) -> Self {
        ahb_power_on(0x40);
        wr(lcm_cr(0), 0);
        wr(lcm_cr(0x10), 1);
        wr(lcm_cr(0x14), 0xa5_0100);
        if !backlight_on() {
            // 3 toggles of bit 0 of the reset line: set, clear, set
            let mut method = 0u32;
            for _ in 0..3 {
                let t = (rd(0x8b00_0224) & !method) | (method ^ 1);
                method ^= 1;
                wr(0x8b00_0224, t);
                delay_ms(32);
            }
        }
        // safe (slowest) timings for ID read
        let a = lcm_cr(0x10 + (cs as usize) * 0x10);
        wr(a, 1);
        wr(a + 4, 30 << 16 | 6 | 0x80 | 30 << 21 | 14 << 8 | 6 << 4);
        Lcm { cs }
    }

    fn addr(&self, idx: u32) -> usize {
        (self.cs << 26 | 0x6000_0000 | idx << 17) as usize
    }

    fn send(&self, idx: u32, v: u8) {
        wait_idle();
        unsafe { core::ptr::write_volatile(self.addr(idx) as *mut u16, v as u16) }
    }

    fn recv(&self, idx: u32) -> u8 {
        wait_idle();
        unsafe { core::ptr::read_volatile(self.addr(idx) as *const u16) as u8 }
    }

    /// Switch from the safe timings to the panel's own (call once the panel id is known).
    pub fn set_timing(&mut self, t: &McuTiming) {
        let mhz = ahb_mhz();
        let cyc = |ns: u16, max: u32| ((mhz * ns as u32 - 1) / 1000 + 1).min(max);
        wr(lcm_cr(0), 0x1111_0000);
        let (r1, r2, r3) = (cyc(t.rcss, 6), cyc(t.rlpw, 14), cyc(t.rhpw, 14));
        let sum = (r1 + r2 + r3).min(30);
        let mut v = sum << 16 | r1 | 0x80;
        let (w1, w2, w3) = (cyc(t.wcss, 6), cyc(t.wlpw, 14), cyc(t.whpw, 14));
        v |= w1 << 4 | w2 << 8;
        let w = w2 + if w3 - 1 > w1 { w3 - 1 } else { w1 + 1 };
        v |= w << 21;
        wait_idle();
        wr(lcm_cr(0x14 + (self.cs as usize) * 0x10), v);
    }

    /// 8-bit command/parameter mode (use around panel init and register writes).
    pub fn command_mode(&self) {
        self.set_mode(1)
    }

    /// 16-bit-pixel DMA mode used by the LCDC.
    pub fn pixel_mode(&self) {
        self.set_mode(0x28)
    }

    /// Panel column window 0..width, row window `y0..=y1`, then RAMWR. Bus must be in command mode.
    fn panel_window(&self, y0: u16, y1: u16, w: u16) {
        self.send(0, 0x2a);
        for b in [0, 0, ((w - 1) >> 8) as u8, (w - 1) as u8] {
            self.send(1, b);
        }
        self.send(0, 0x2b);
        for b in [(y0 >> 8) as u8, y0 as u8, (y1 >> 8) as u8, y1 as u8] {
            self.send(1, b);
        }
        self.send(0, 0x2c);
    }

    fn set_mode(&self, mode: u32) {
        wait_idle();
        wr(lcm_cr(0x10 + (self.cs as usize) * 0x10), mode);
    }
}

impl LcdBus for Lcm {
    fn write_cmd(&mut self, cmd: u8) {
        self.send(0, cmd)
    }
    fn write_data(&mut self, data: &[u8]) {
        for &d in data {
            self.send(1, d)
        }
    }
    fn read(&mut self, cmd: u8, n: u8) -> u32 {
        self.send(0, cmd);
        let mut r = 0u32;
        for _ in 0..n {
            r = r << 8 | self.recv(1) as u32;
        }
        r
    }
    fn delay_ms(&mut self, ms: u32) {
        delay_ms(ms)
    }
}

// ---------------------------------------------------------------- backlight

/// White-LED backlight driver on the analog die (SC6531E). Bit 0 of the control register is "off".
pub fn backlight_on() -> bool {
    adi_read(BACKLIGHT_CTRL) & 1 == 0
}

pub fn set_backlight_percent(pct: u32) {
    let pct = pct.min(100);
    let val = (pct * 16 + 50) / 100;
    let mut t = adi_read(BACKLIGHT_CTRL) & !0x1f;
    let level = if val == 0 {
        t |= 1;
        0
    } else {
        val - 1
    };
    t |= level << 1;
    adi_write(BACKLIGHT_CTRL, t);
}

// ---------------------------------------------------------------- LCDC framebuffer display

/// RGB565 framebuffer in RAM presented to the panel by the LCDC.
pub struct LcdcDisplay {
    #[cfg(feature = "usb-debug")]
    console: crate::usb::debug::Console,
    /// The frame on screen, and the target of `write_pixels`: our own buffer, or the last one given to `present`.
    front: *mut u16,
    own: *mut u16,
    /// Rows written since the last transfer.
    changed: Rows,
    /// Rows on the panel that `compose` has painted over.
    stale: Rows,
    partial: bool,
    /// Protect the last pixels of every transfer, see `send_band` and `wait_done`.
    guard: bool,
    w: u16,
    h: u16,
    cx: u16,
    cy: u16,
    win: (u16, u16, u16, u16),
    dirty: bool,
    busy: bool,
    cs: u32,
    mode: ColorMode,
    /// Which scratch buffer the next RGB666 chunk goes to.
    flip: u8,
    /// How the panel driver sets its voltages and curves, if it can.
    tune: Option<fn(&mut Lcm, Picture)>,
}

impl LcdcDisplay {
    /// Let `set_picture` reach the panel driver.
    pub fn on_picture(&mut self, tune: fn(&mut Lcm, Picture)) {
        self.tune = Some(tune);
    }

    /// `lcm` must already have the panel initialised and RAMWR issued (see the panel driver).
    /// `fb.len()` must be `w*h`.
    pub fn new(lcm: &Lcm, fb: &'static mut [u16], w: u16, h: u16) -> Self {
        assert!(fb.len() >= w as usize * h as usize);
        ahb_power_on(0x1000);
        ahb_reset(0x200);
        set(LCDC, 1); // enable
        set(LCDC, 2); // fmark mode
        clr(LCDC, 4);
        wr(LCDC + 0x10, 0); // background colour
        let size = w as u32 | (h as u32) << 16;
        wr(LCDC + 4, size);
        wr(LCDC + 8, 0);
        wr(LCDC + 0xc, size);
        lcm.set_mode(0x28); // 8-bit x2, big endian pixels
        set(LCDC + 0xe0, 0x20);
        wr(LCDC + 0xe0, (rd(LCDC + 0xe0) & !(3 << 6)) | 2 << 6);
        clr(LCDC, 7 << 5);
        wr(LCDC + 0xe4, (lcm.addr(1) as u32) >> 2);
        wr(LCDC + 0xec, size); // capture size (the vendor firmware sets it as well)
        // image layer: RGB565 little endian, no colour key
        let ctrl = (rd(LCDC + 0x20) & !2 & !(15 << 4) & !(3 << 8)) | 5 << 4 | 2 << 8;
        wr(LCDC + 0x20, ctrl);
        wr(LCDC + 0x30, w as u32); // pitch (pixels)
        wr(LCDC + 0x2c, size);
        wr(LCDC + 0x34, 0); // disp_xy
        wr(LCDC + 0x24, (fb.as_ptr() as u32) >> 2);
        set(LCDC + 0x20, 1);
        let own = fb.as_mut_ptr();
        let mut changed = Rows::NONE;
        changed.add(0, h - 1);
        let mut d = LcdcDisplay {
            #[cfg(feature = "usb-debug")]
            console: crate::usb::debug::Console::default(),
            front: own, own, changed, stale: Rows::NONE, partial: true, guard: true, w, h, cx: 0, cy: 0, win: (0, 0, w - 1, h - 1), dirty: true, busy: false, cs: lcm.cs, mode: ColorMode::Rgb565, flip: 0, tune: None };
        d.flush();
        d
    }

    /// Move the write cursor `n` pixels along the window (wrapping to the next row at `x1`).
    #[inline]
    fn advance(&mut self, n: u16, x0: u16, x1: u16) {
        self.cx += n;
        if self.cx > x1 {
            self.cx = x0;
            self.cy += 1;
        }
    }

    /// Send rows `y0..=y1` of the front buffer. Same sequence as the vendor firmware's partial refresh: row window on
    /// the panel, band size in the LCDC size registers, source address at the first row of the band.
    fn send_band(&mut self, y0: u16, mut y1: u16) {
        if self.mode == ColorMode::Rgb666 {
            return self.send_band_666(y0, y1);
        }
        self.wait_done();
        // The end of a transfer is where pixels get lost, so end on a row that has not changed: losing part of it
        // loses nothing.
        if self.guard && y1 + 1 < self.h {
            y1 += 1;
        }
        let lcm = Lcm { cs: self.cs };
        lcm.set_mode(1);
        lcm.panel_window(y0, y1, self.w);
        lcm.set_mode(0x28);
        let rows = (y1 - y0 + 1) as u32;
        let size = self.w as u32 | rows << 16;
        for reg in [4, 0xc, 0xec, 0x2c] {
            wr(LCDC + reg, size);
        }
        let src = self.front.wrapping_add(y0 as usize * self.w as usize);
        wr(LCDC + 0x24, (src as u32) >> 2);
        // the DMA reads RAM directly: push CPU-cached pixels out first
        crate::cpu::clean_dcache(src as *const u8, rows as usize * self.w as usize * 2);
        set(LCDC + 0x110, 1); // irq enable (frame done)
        set(LCDC, 8); // start refresh
        self.busy = true;
    }

    /// RGB666 path. The LCDC DMA only knows how to stream 16-bit words out of the 8-bit bus (high byte first), so the 5/6/5
    /// pixels are expanded on the CPU into the panel's 18-bit byte stream (R, G, B per pixel, six data bits in D7..D2:
    /// GC9307 datasheet table 12, 8080-I 8-bit bus) and packed into a scratch buffer as three words per two pixels. The DMA
    /// is told the rows are `w * 3 / 2` pixels wide. Two scratch buffers alternate, so the next chunk is converted while
    /// the previous one is still on the bus. The widening repeats the top bit, so white stays white.
    fn send_band_666(&mut self, y0: u16, mut y1: u16) {
        if self.guard && y1 + 1 < self.h {
            y1 += 1; // as in `send_band`: end on a row that has not changed
        }
        let w = self.w as usize;
        let line = w * 3 / 2;
        let mut y = y0;
        while y <= y1 {
            let n = (y1 - y + 1).min(SCRATCH_ROWS);
            // SAFETY: single core, no interrupt touches the buffers, and the buffer not in flight is free: the previous
            // chunk (the only one the DMA can still be reading) used the other one.
            let buf = unsafe { &mut (*core::ptr::addr_of_mut!(SCRATCH))[self.flip as usize].0 };
            self.flip ^= 1;
            // SAFETY: `front` holds `w * h` pixels and `y + n <= h`.
            let src = unsafe { core::slice::from_raw_parts(self.front.add(y as usize * w), n as usize * w) };
            expand_666(src, &mut buf[..n as usize * line]);
            let bytes = n as usize * line * 2;
            crate::cpu::clean_dcache(buf.as_ptr() as *const u8, bytes);
            self.wait_done();
            let lcm = Lcm { cs: self.cs };
            lcm.set_mode(1);
            lcm.panel_window(y, y + n - 1, self.w);
            lcm.set_mode(0x28);
            let size = line as u32 | (n as u32) << 16;
            for reg in [4, 0xc, 0xec, 0x2c] {
                wr(LCDC + reg, size);
            }
            wr(LCDC + 0x24, (buf.as_ptr() as u32) >> 2);
            set(LCDC + 0x110, 1);
            set(LCDC, 8);
            self.busy = true;
            y += n;
        }
    }

    /// Send `rows` of the front buffer as a few bands. Returns with the last band still in flight.
    fn transfer(&mut self, mut rows: Rows) {
        let stale = core::mem::take(&mut self.stale);
        for y in (0..self.h).filter(|&y| stale.contains(y)) {
            rows.add(y, y);
        }
        if !self.partial {
            return self.send_band(0, self.h - 1);
        }
        // Bands closer together than this are sent as one: a band has a setup cost, and all but the last block.
        const MERGE: u16 = 24;
        let mut band: Option<(u16, u16)> = None;
        for y in (0..self.h).filter(|&y| rows.contains(y)) {
            band = match band {
                Some((a, b)) if y - b <= MERGE => Some((a, y)),
                Some((a, b)) => {
                    self.send_band(a, b);
                    Some((y, y))
                }
                None => Some((y, y)),
            };
        }
        if let Some((a, b)) = band {
            self.send_band(a, b);
        }
    }

    fn wait_done(&mut self) {
        if !self.busy {
            return;
        }
        // masked status bit 0 = frame done (valid on silicon and in the emulator)
        for _ in 0..5_000_000 {
            if rd(LCDC + 0x118) & 1 != 0 {
                break;
            }
        }
        wr(LCDC + 0x114, 1);
        self.busy = false;
        // "Frame done" means the LCDC has handed the last pixel to the LCM, whose FIFO is still draining. Switching
        // the bus to 8-bit command mode now would send those pixels garbled (bright dots near the right edge).
        if self.guard {
            for i in 0..12_000u32 {
                core::hint::black_box(i); // ~0.3 ms at 208 MHz; the FIFO needs far less
            }
        }
    }
}

impl Display for LcdcDisplay {
    #[cfg(feature = "usb-debug")]
    fn debug_status(&self) -> Option<&str> {
        Some(self.console.status())
    }

    #[cfg(feature = "usb-debug")]
    fn debug_poll(&mut self) -> Option<sc_hal::KeyEvent> {
        // SAFETY: present() requires the current frame to remain valid. The
        // cooperative UI cannot render while poll streams the pixels.
        let pixels = unsafe { core::slice::from_raw_parts(self.front, self.w as usize * self.h as usize) };
        self.console.poll(pixels, self.w, self.h)
    }

    fn width(&self) -> u16 {
        self.w
    }
    fn height(&self) -> u16 {
        self.h
    }
    fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16) {
        self.win = (x0, y0, x1.min(self.w - 1), y1.min(self.h - 1));
        self.cx = x0;
        self.cy = y0;
    }
    fn write_pixels(&mut self, mut px: &[u16]) {
        self.wait_done(); // never scribble over a frame the DMA is still reading
        // SAFETY: `front` is our own buffer or one handed to `present`, `w * h` pixels either way.
        let fb = unsafe { core::slice::from_raw_parts_mut(self.front, self.w as usize * self.h as usize) };
        let (x0, _, x1, y1) = self.win;
        let top = self.cy;
        while !px.is_empty() && self.cy <= y1 && self.cx < self.w {
            // copy whole row spans instead of single pixels
            let span = ((x1 - self.cx) as usize + 1).min(px.len());
            let at = self.cy as usize * self.w as usize + self.cx as usize;
            crate::cpu::copy_u16(&mut fb[at..at + span], &px[..span]);
            px = &px[span..];
            self.advance(span as u16, x0, x1);
        }
        self.touched(top);
    }
    fn direct(&mut self, x: u16, y: u16, w: u16, h: u16) -> Option<(*mut u16, usize)> {
        if w == 0 || h == 0 || x as u32 + w as u32 > self.w as u32 || y as u32 + h as u32 > self.h as u32 {
            return None;
        }
        self.wait_done(); // never scribble over a frame the DMA is still reading
        // SAFETY: inside the `w * h` pixels of `front` (checked above).
        Some((unsafe { self.front.add(y as usize * self.w as usize + x as usize) }, self.w as usize))
    }
    fn direct_end(&mut self, _x: u16, y: u16, _w: u16, h: u16) {
        if h > 0 && y < self.h {
            self.changed.add(y, (y + h - 1).min(self.h - 1));
            self.dirty = true;
        }
    }
    fn fill(&mut self, color: u16, mut count: u32) {
        self.wait_done();
        // SAFETY: as in `write_pixels`.
        let fb = unsafe { core::slice::from_raw_parts_mut(self.front, self.w as usize * self.h as usize) };
        let (x0, _, x1, y1) = self.win;
        let top = self.cy;
        while count > 0 && self.cy <= y1 && self.cx < self.w {
            let span = (((x1 - self.cx) as u32 + 1).min(count)) as usize;
            let at = self.cy as usize * self.w as usize + self.cx as usize;
            fill_u16(&mut fb[at..at + span], color);
            count -= span as u32;
            self.advance(span as u16, x0, x1);
        }
        self.touched(top);
    }
    fn set_color_mode(&mut self, mode: ColorMode) {
        if mode == self.mode {
            return;
        }
        self.wait_done();
        let lcm = Lcm { cs: self.cs };
        lcm.set_mode(1);
        lcm.send(0, 0x3a); // COLMOD: DBI[2:0] = 101 (16 bit/pixel) or 110 (18 bit/pixel)
        lcm.send(1, if mode == ColorMode::Rgb666 { 0x06 } else { 0x05 });
        self.mode = mode;
        // the layer's row pitch is what the DMA steps by: a 666 row is 3/2 as many 16-bit words
        wr(LCDC + 0x30, if mode == ColorMode::Rgb666 { self.w as u32 * 3 / 2 } else { self.w as u32 });
        // the panel now reads a different format: resend everything
        self.changed.add(0, self.h - 1);
        self.dirty = true;
        self.flush();
    }
    fn set_picture(&mut self, picture: Picture) {
        let Some(tune) = self.tune else { return };
        self.wait_done();
        let mut lcm = Lcm { cs: self.cs };
        lcm.set_mode(1);
        tune(&mut lcm, picture);
        lcm.send(0, 0x2c);
        lcm.set_mode(0x28);
    }
    fn color_ramp(&mut self, y0: u16, h: u16, channel: u8, mode: ColorMode) {
        self.wait_done();
        let lcm = Lcm { cs: self.cs };
        let (w, y1) = (self.w, (y0 + h - 1).min(self.h - 1));
        lcm.set_mode(1);
        lcm.send(0, 0x3a);
        lcm.send(1, if mode == ColorMode::Rgb666 { 0x06 } else { 0x05 });
        lcm.panel_window(y0, y1, w);
        // one row of bytes, sent for every row of the strip
        let mut row = [0u8; 240 * 3];
        let n = if mode == ColorMode::Rgb666 {
            for x in 0..w as usize {
                let [r, g, b] = ramp_rgb666(x as u16, w, channel);
                row[x * 3..x * 3 + 3].copy_from_slice(&[r << 2, g << 2, b << 2]);
            }
            w as usize * 3
        } else {
            for x in 0..w as usize {
                row[x * 2..x * 2 + 2].copy_from_slice(&ramp_rgb565(x as u16, w, channel).to_be_bytes());
            }
            w as usize * 2
        };
        for _ in y0..=y1 {
            for &b in &row[..n] {
                lcm.send(1, b);
            }
        }
        // back to what the frame path expects
        lcm.send(0, 0x3a);
        lcm.send(1, if self.mode == ColorMode::Rgb666 { 0x06 } else { 0x05 });
        lcm.send(0, 0x2c);
        if self.mode == ColorMode::Rgb565 {
            lcm.set_mode(0x28);
        }
    }
    fn set_backlight(&mut self, level: u8) {
        set_backlight_percent(level as u32 * 100 / 255)
    }
    fn panel_test(&mut self, mode: u8) {
        self.wait_done();
        let lcm = Lcm { cs: self.cs };
        lcm.set_mode(1);
        // GC9307 frame rate (E8h): DINV (high nibble: 0 column, 1 one-dot inversion), RTN1 (low nibble), RTN2;
        // rate = 47.62 kHz / (136 * (RTN1 + 4) + RTN2). The init sequence writes 0x12, 0x00 = 58 Hz with 1-dot inversion.
        let (on, e8): (bool, [u8; 2]) = match mode {
            1 => (false, [0x12, 0x00]),
            2 => (true, [0x02, 0x00]),
            3 => (true, [0x10, 0x00]), // 87 Hz
            _ => (true, [0x12, 0x00]),
        };
        lcm.send(0, 0xe8);
        for b in e8 {
            lcm.send(1, b);
        }
        lcm.send(0, if on { 0x29 } else { 0x28 });
        lcm.send(0, 0x2c);
        lcm.set_mode(0x28);
    }
    fn flush(&mut self) {
        // Nothing drawn: return at once, even if a presented frame is still being sent.
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let rows = core::mem::take(&mut self.changed);
        self.transfer(rows);
    }
    fn wait_idle(&mut self) {
        self.wait_done();
    }
    fn framebuffer(&mut self) -> Option<*mut u16> {
        Some(self.own)
    }
    unsafe fn present(&mut self, frame: *mut u16, changed: &Rows) {
        self.wait_done();
        self.front = frame;
        self.dirty = false;
        self.changed = Rows::NONE;
        self.transfer(*changed);
    }
    fn compose(&mut self, image: &Layer, over: Option<(&Layer, Blend)>, rows: (u16, u16), out: Option<&mut [u16]>) -> Result<(), u32> {
        self.compose_layers(image, over, rows, out)
    }
    fn set_partial_updates(&mut self, on: bool) {
        self.partial = on;
    }
    fn set_transfer_guard(&mut self, on: bool) {
        self.wait_done();
        self.guard = on;
    }
}

/// Registers of the two layers (docs/_reference/LCD.md): the image, and the one over it.
const IMAGE: usize = LCDC + 0x20;
const OVER: usize = LCDC + 0x50;
/// Of the control register.
const DITHER: u32 = 1 << 4;

/// Set up the layer at `at` for a screen that starts at row `top`, and switch it on.
fn set_layer(at: usize, l: &Layer, top: u16) {
    let ctrl = match l.pixels {
        Pixels::Rgb565(p) => {
            crate::cpu::clean_dcache(p.as_ptr() as *const u8, p.len() * 2);
            wr(at + 4, p.as_ptr() as u32 >> 2);
            5 << 4 | 2 << 8
        }
        Pixels::Yuv { luma, chroma, halved } => {
            crate::cpu::clean_dcache(luma.as_ptr(), luma.len());
            crate::cpu::clean_dcache(chroma.as_ptr(), chroma.len());
            wr(at + 4, luma.as_ptr() as u32 >> 2);
            wr(at + 8, chroma.as_ptr() as u32 >> 2);
            (halved as u32) << 4 | 1 << 8 | 1 << 13 // bytes in memory order: Y0 Y1.., Cb Cr..
        }
    };
    wr(at + 0xc, l.w as u32 | (l.h as u32) << 16);
    wr(at + 0x10, l.stride as u32);
    wr(at + 0x14, l.x as u32 | ((l.y - top) as u32) << 16);
    wr(at, ctrl | (l.turn as u32 & 3) << 10 | 1);
}

impl LcdcDisplay {
    fn compose_layers(&mut self, image: &Layer, over: Option<(&Layer, Blend)>, rows: (u16, u16), out: Option<&mut [u16]>) -> Result<(), u32> {
        let (top, n) = rows;
        let fits = |l: &Layer| {
            let (w, h) = l.size();
            l.valid() && l.x as u32 + w as u32 <= self.w as u32 && l.y >= top && l.y as u32 + h as u32 <= top as u32 + n as u32
        };
        if n == 0 || top as u32 + n as u32 > self.h as u32 || !fits(image) || over.is_some_and(|(l, _)| !fits(l) || !matches!(l.pixels, Pixels::Rgb565(_))) {
            return Err(1);
        }
        let len = self.w as usize * n as usize;
        match &out {
            // the DMA writes past the cache: whole lines only
            Some(o) if o.len() < len || o.as_ptr() as usize % 32 != 0 || len % 16 != 0 => return Err(2),
            // the controller sends 16-bit pixels only, see `send_band_666`
            None if self.mode == ColorMode::Rgb666 => return Err(3),
            _ => {}
        }
        self.wait_done();
        let saved = [IMAGE, IMAGE + 0x10, IMAGE + 0x14, LCDC + 0xe0, LCDC + 0xe4].map(|r| (r, rd(r)));
        let size = self.w as u32 | (n as u32) << 16;
        if let Some(o) = &out {
            crate::cpu::flush_inval_dcache(o.as_ptr() as *const u8, len * 2);
            wr(LCDC + 0xe4, o.as_ptr() as u32 >> 2);
            wr(LCDC + 0xe8, 0);
            wr(LCDC + 0xf0, self.w as u32);
            wr(LCDC + 0xe0, 1 | 2 << 1 | 2 << 3 | 1 << 6); // into memory, RGB565, little endian
        } else {
            let lcm = Lcm { cs: self.cs };
            lcm.set_mode(1);
            lcm.panel_window(top, top + n - 1, self.w);
            lcm.set_mode(0x28);
            self.stale.add(top, top + n - 1);
            self.dirty = true;
        }
        for reg in [4, 0xc, 0xec] {
            wr(LCDC + reg, size);
        }
        // YUV to RGB as the vendor firmware sets it: contrast, saturation, brightness
        for (reg, v) in [(0x100, 1), (0x104, 0x40), (0x108, 0x40), (0x10c, 0)] {
            wr(LCDC + reg, v);
        }
        set_layer(IMAGE, image, top);
        if image.dither {
            set(LCDC, DITHER);
        }
        if let Some((l, blend)) = over {
            set_layer(OVER, l, top);
            wr(OVER + 0x18, blend.alpha as u32);
            if let Some(k) = blend.key {
                let k = k as u32;
                let (r, g, b) = (k >> 11, k >> 5 & 63, k & 31);
                wr(OVER + 0x20, (r << 3 | r >> 2) << 16 | (g << 2 | g >> 4) << 8 | b << 3 | b >> 2);
            }
            set(OVER, 1 << 2 | (blend.key.is_some() as u32) << 1); // one alpha for the whole layer
        }
        wr(LCDC + 0x114, 1);
        set(LCDC + 0x110, 1);
        set(LCDC, 8);
        let t0 = millis();
        while rd(LCDC + 0x118) & 1 == 0 && millis().wrapping_sub(t0) < 200 {}
        let status = rd(LCDC + 0x11c);
        let done = rd(LCDC + 0x118) & 1 != 0;
        self.busy = true;
        self.wait_done();
        wr(OVER, 0);
        wr(LCDC, rd(LCDC) & !DITHER);
        for (r, v) in saved {
            wr(r, v);
        }
        if let Some(o) = &out {
            crate::cpu::flush_inval_dcache(o.as_ptr() as *const u8, len * 2);
        }
        if done { Ok(()) } else { Err(status | 0x100) }
    }

    /// Record that pixels were written from row `top` to the cursor.
    fn touched(&mut self, top: u16) {
        let last = if self.cx == self.win.0 && self.cy > top { self.cy - 1 } else { self.cy };
        if top < self.h {
            self.changed.add(top, last.min(self.h - 1));
            self.dirty = true;
        }
    }
}

/// Rows per RGB666 scratch chunk. A row is 240 pixels * 3 bytes = 360 words; two buffers alternate (46 KB in .bss).
const SCRATCH_ROWS: u16 = 32;
#[repr(align(32))]
struct Scratch([u16; SCRATCH_ROWS as usize * 360]);
static mut SCRATCH: [Scratch; 2] = [Scratch([0; SCRATCH_ROWS as usize * 360]), Scratch([0; SCRATCH_ROWS as usize * 360])];

/// 5-bit channel to the byte the panel wants for 6 bits (top bit repeated, shifted to D7..D2).
const WIDE: [u8; 32] = {
    let mut t = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        t[i] = ((i << 1 | i >> 4) << 2) as u8;
        i += 1;
    }
    t
};

/// RGB565 pixels (an even count) to the 18-bit byte stream, packed high byte first into 16-bit words:
/// pixels (a, b) become the bytes `Ra Ga Ba Rb Gb Bb`.
fn expand_666(src: &[u16], dst: &mut [u16]) {
    for (px, out) in src.chunks_exact(2).zip(dst.chunks_exact_mut(3)) {
        let (a, b) = (px[0] as usize, px[1] as usize);
        let (ra, ga, ba) = (WIDE[a >> 11] as u16, ((a >> 3) & 0xfc) as u16, WIDE[a & 31] as u16);
        let (rb, gb, bb) = (WIDE[b >> 11] as u16, ((b >> 3) & 0xfc) as u16, WIDE[b & 31] as u16);
        out[0] = ra << 8 | ga;
        out[1] = ba << 8 | rb;
        out[2] = gb << 8 | bb;
    }
}

/// Fill a u16 slice using 32-bit stores for the aligned middle.
fn fill_u16(dst: &mut [u16], c: u16) {
    let v = (c as u32) << 16 | c as u32;
    let mut i = 0;
    if dst.as_ptr() as usize & 2 != 0 && !dst.is_empty() {
        dst[0] = c;
        i = 1;
    }
    let pairs = (dst.len() - i) / 2;
    let p = unsafe { dst.as_mut_ptr().add(i) } as *mut u32;
    for k in 0..pairs {
        unsafe { core::ptr::write(p.add(k), v) };
    }
    i += pairs * 2;
    if i < dst.len() {
        dst[i] = c;
    }
}
