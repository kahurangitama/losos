//! Scanline PPU for DMG and CGB. A visible line is drawn when it enters mode 3, from the register state at that moment.
use crate::{Gb, SCREEN_H, SCREEN_W};

/// DMG shades (lightest first), RGB565.
const fn rgb(r: u32, g: u32, b: u32) -> u16 {
    (((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)) as u16
}
pub(crate) const DMG_SHADES: [u16; 4] = [rgb(0xe0, 0xf0, 0xd0), rgb(0x88, 0xc0, 0x70), rgb(0x34, 0x68, 0x56), rgb(0x08, 0x18, 0x20)];

/// CGB colour word (5-5-5, red in the low bits) to RGB565.
#[inline]
fn cgb_color(w: u16) -> u16 {
    let r = w & 0x1f;
    let g = (w >> 5) & 0x1f;
    let b = (w >> 10) & 0x1f;
    (r << 11) | (((g << 1) | (g >> 4)) << 5) | b
}

/// Bit i of a byte moved to bit 2i.
const fn spread_table() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut b = 0;
    while b < 256 {
        let mut i = 0;
        let mut v = 0u16;
        while i < 8 {
            if b & (1 << i) != 0 {
                v |= 1 << (2 * i);
            }
            i += 1;
        }
        t[b] = v;
        b += 1;
    }
    t
}
static SPREAD: [u16; 256] = spread_table();

trait PairReverse {
    fn reverse_bits_pairs(self) -> Self;
}
impl PairReverse for u16 {
    /// Reverse the order of the eight 2-bit fields.
    #[inline(always)]
    fn reverse_bits_pairs(self) -> u16 {
        let v = ((self & 0x3333) << 2) | ((self >> 2) & 0x3333);
        let v = ((v & 0x0f0f) << 4) | ((v >> 4) & 0x0f0f);
        v.swap_bytes()
    }
}

impl Gb {
    pub(crate) fn dmg_color(&self, idx: u8) -> u16 {
        self.dmg_pal[(idx & 3) as usize]
    }

    pub(crate) fn rebuild_all_pal(&mut self) {
        if self.cgb {
            for i in 0..32 {
                self.bgpal[i] = cgb_color(self.bg_ram[i * 2] as u16 | ((self.bg_ram[i * 2 + 1] as u16) << 8));
                self.objpal[i] = cgb_color(self.obj_ram[i * 2] as u16 | ((self.obj_ram[i * 2 + 1] as u16) << 8));
            }
        } else {
            for i in 0..4 {
                self.bgpal[i] = self.dmg_pal[((self.bgp >> (i * 2)) & 3) as usize];
                self.objpal[i] = self.dmg_pal[((self.obp0 >> (i * 2)) & 3) as usize];
                self.objpal[4 + i] = self.dmg_pal[((self.obp1 >> (i * 2)) & 3) as usize];
            }
        }
        for p in 0..8 {
            self.set_pairs(p);
        }
        self.pal_dirty = false;
    }

    /// Rebuild the two-pixel words of background palette `p` from `bgpal`.
    fn set_pairs(&mut self, p: usize) {
        let c = &self.bgpal[p * 4..p * 4 + 4];
        let mut t = [0u32; 16];
        for (n, e) in t.iter_mut().enumerate() {
            *e = c[n & 3] as u32 | ((c[(n >> 2) & 3] as u32) << 16);
        }
        self.bgpair[p] = t;
    }

    pub(crate) fn pal_write(&mut self, obj: bool, v: u8) {
        let (idx_reg, ram) = if obj { (&mut self.ocps, &mut self.obj_ram) } else { (&mut self.bcps, &mut self.bg_ram) };
        let i = (*idx_reg & 0x3f) as usize;
        ram[i] = v;
        if *idx_reg & 0x80 != 0 {
            *idx_reg = 0x80 | ((*idx_reg + 1) & 0x3f);
        }
        let c = i >> 1;
        let w = ram[c * 2] as u16 | ((ram[c * 2 + 1] as u16) << 8);
        if obj {
            self.objpal[c] = cgb_color(w);
        } else {
            self.bgpal[c] = cgb_color(w);
            self.set_pairs(c >> 2);
        }
    }

    pub(crate) fn write_lcdc(&mut self, v: u8) {
        let was_on = self.lcdc & 0x80 != 0;
        self.lcdc = v;
        let on = v & 0x80 != 0;
        if was_on && !on {
            self.ly = 0;
            self.mode = 0;
            self.line_dot = 0;
            self.win_line = 0;
            self.stat_line = false;
            let white = if self.cgb { 0xffff } else { self.dmg_pal[0] };
            self.fb.0.fill(white);
        } else if !was_on && on {
            self.mode = 2;
            self.line_dot = 0;
            self.ly = 0;
            self.update_stat();
        }
    }

    /// Recompute the STAT interrupt line; request the interrupt on a rising edge.
    pub(crate) fn update_stat(&mut self) {
        if self.lcdc & 0x80 == 0 {
            return;
        }
        let s = self.stat;
        let line = (s & 0x40 != 0 && self.ly == self.lyc)
            || (self.mode == 0 && s & 0x08 != 0)
            || (self.mode == 1 && s & 0x10 != 0)
            || (self.mode == 2 && s & 0x20 != 0);
        if line && !self.stat_line {
            self.if_ |= 2;
        }
        self.stat_line = line;
    }

    pub(crate) fn ppu_advance(&mut self, dots: u32) {
        if self.lcdc & 0x80 == 0 {
            return;
        }
        self.line_dot += dots;
        loop {
            match self.mode {
                2 => {
                    if self.line_dot < 80 {
                        break;
                    }
                    self.mode = 3;
                    if self.render_on && (self.ly as usize) < SCREEN_H {
                        self.render_line();
                    }
                    self.update_stat();
                }
                3 => {
                    if self.line_dot < 80 + 172 {
                        break;
                    }
                    self.mode = 0;
                    if self.hdma_active {
                        self.hdma_block();
                    }
                    self.update_stat();
                }
                0 => {
                    if self.line_dot < 456 {
                        break;
                    }
                    self.line_dot -= 456;
                    self.ly += 1;
                    if self.ly == 144 {
                        self.mode = 1;
                        self.if_ |= 1;
                        self.frame_ready = true;
                    } else {
                        self.mode = 2;
                    }
                    self.update_stat();
                }
                _ => {
                    if self.line_dot < 456 {
                        break;
                    }
                    self.line_dot -= 456;
                    self.ly += 1;
                    if self.ly == 154 {
                        self.ly = 0;
                        self.win_line = 0;
                        self.mode = 2;
                    }
                    self.update_stat();
                }
            }
        }
    }

    // ------------------------------------------------------------------------------------------------ HDMA

    pub(crate) fn hdma_start(&mut self, v: u8) {
        if self.hdma_active && v & 0x80 == 0 {
            // cancel a running HBlank transfer
            self.hdma_active = false;
            return;
        }
        self.hdma_len = v & 0x7f;
        if v & 0x80 != 0 {
            self.hdma_active = true;
            if self.lcdc & 0x80 == 0 || self.mode == 0 {
                // already in HBlank: first block now
                if self.mode == 0 {
                    self.hdma_block();
                }
            }
        } else {
            let n = self.hdma_len as u32 + 1;
            for _ in 0..n {
                self.hdma_copy16();
            }
            self.hdma_len = 0xff;
            self.hdma_active = false;
            self.stall += n * 8 * (1 << self.speed);
        }
    }

    fn hdma_copy16(&mut self) {
        for i in 0..16u16 {
            let s = self.hdma_src.wrapping_add(i);
            let b = if (0x8000..0xa000).contains(&s) || s >= 0xe000 { 0xff } else { self.rd(s) };
            let d = 0x8000 | ((self.hdma_dst.wrapping_add(i)) & 0x1fff);
            self.vram[self.vbank][(d & 0x1fff) as usize] = b;
        }
        self.hdma_src = self.hdma_src.wrapping_add(16);
        self.hdma_dst = (self.hdma_dst.wrapping_add(16)) & 0x1ff0;
    }

    pub(crate) fn hdma_block(&mut self) {
        self.hdma_copy16();
        self.stall += 8 * (1 << self.speed);
        if self.hdma_len == 0 {
            self.hdma_active = false;
            self.hdma_len = 0xff;
        } else {
            self.hdma_len -= 1;
        }
    }

    // ------------------------------------------------------------------------------------------------ drawing

    /// Draw `count` pixels of one BG/window tile row (starting at its pixel `skip`) at screen x `x0` (may be partly off-screen).
    /// `idx`: also record the colour index of each pixel in `bgc` (only sprites need it, see `render_line`).
    #[inline(always)]
    fn put_tile_row(&mut self, base: usize, x0: i32, skip: u32, count: u32, lo: u8, hi: u8, flip: bool, pal: usize, prio: u8, idx: bool) {
        let colors = [self.bgpal[pal & 31], self.bgpal[(pal + 1) & 31], self.bgpal[(pal + 2) & 31], self.bgpal[(pal + 3) & 31]];
        // 16 bits: the 2-bit colour index of pixel k (k = 0 is the leftmost) sits at bits 14-2k, or 2k when flipped
        let mut v = SPREAD[lo as usize] | (SPREAD[hi as usize] << 1);
        if !flip {
            v = v.reverse_bits_pairs();
        }
        if x0 >= 0 && x0 as u32 + 8 <= SCREEN_W as u32 && skip == 0 && count == 8 {
            let x = x0 as usize;
            let fb = &mut self.fb.0[base + x..base + x + 8];
            if fb.as_ptr() as usize % 4 == 0 {
                // two pixels per store
                let t = &self.bgpair[(pal >> 2) & 7];
                let w = fb.as_mut_ptr() as *mut u32;
                // SAFETY: `fb` is 8 pixels (4 words) long and 4-byte aligned (checked).
                unsafe {
                    *w = t[(v & 15) as usize];
                    *w.add(1) = t[((v >> 4) & 15) as usize];
                    *w.add(2) = t[((v >> 8) & 15) as usize];
                    *w.add(3) = t[((v >> 12) & 15) as usize];
                }
            } else {
                fb[0] = colors[(v & 3) as usize];
                fb[1] = colors[((v >> 2) & 3) as usize];
                fb[2] = colors[((v >> 4) & 3) as usize];
                fb[3] = colors[((v >> 6) & 3) as usize];
                fb[4] = colors[((v >> 8) & 3) as usize];
                fb[5] = colors[((v >> 10) & 3) as usize];
                fb[6] = colors[((v >> 12) & 3) as usize];
                fb[7] = colors[((v >> 14) & 3) as usize];
            }
            if idx {
                let b = &mut self.bgc[x..x + 8];
                for k in 0..8 {
                    b[k] = ((v >> (2 * k)) & 3) as u8 | prio;
                }
            }
            return;
        }
        let mut x = x0;
        let mut w = v >> (2 * skip);
        for _ in 0..count {
            let c = (w & 3) as u8;
            w >>= 2;
            if x >= 0 && (x as usize) < SCREEN_W {
                let xi = x as usize;
                if idx {
                    self.bgc[xi] = c | prio;
                }
                self.fb.0[base + xi] = colors[c as usize];
            }
            x += 1;
        }
    }

    /// The (up to 10) sprites that touch line `ly`, in OAM order, and how many.
    fn scan_sprites(&self, ly: usize) -> ([u8; 10], usize) {
        let h = if self.lcdc & 4 != 0 { 16 } else { 8 };
        let mut idx = [0u8; 10];
        let mut n = 0;
        for i in 0..40usize {
            let y = self.oam[i * 4] as i32 - 16;
            if (ly as i32) >= y && (ly as i32) < y + h {
                idx[n] = i as u8;
                n += 1;
                if n == 10 {
                    break;
                }
            }
        }
        (idx, n)
    }

    fn render_line(&mut self) {
        if self.pal_dirty {
            self.rebuild_all_pal();
        }
        let ly = self.ly as usize;
        let base = ly * SCREEN_W;
        let lcdc = self.lcdc;
        let cgb = self.cgb;
        // sprites are found first: the colour indexes of the background are only recorded when one can be drawn over it
        let (sprites, nsprites) = if lcdc & 2 != 0 { self.scan_sprites(ly) } else { ([0; 10], 0) };
        let idx = nsprites > 0;
        if idx {
            self.objdone.fill(false);
        }

        if cgb || lcdc & 1 != 0 {
            // ---- background ----
            let map_base = if lcdc & 8 != 0 { 0x1c00 } else { 0x1800 };
            let y = (ly as u32 + self.scy as u32) & 0xff;
            let row = (y & 7) as usize;
            let map_row = map_base + ((y >> 3) as usize) * 32;
            let fine = (self.scx & 7) as u32;
            let tx0 = (self.scx >> 3) as usize;
            for t in 0..21usize {
                let tx = (tx0 + t) & 31;
                let x0 = t as i32 * 8 - fine as i32;
                let m = (map_row + tx) & 0x1fff;
                let (tile, attr) = (self.vram[0][m], if cgb { self.vram[1][m] } else { 0 });
                self.bg_tile(base, tile, attr, row, x0, 0, 8, lcdc, idx);
            }
            // ---- window ----
            let wx = self.wx as i32 - 7;
            if lcdc & 0x20 != 0 && self.wy as usize <= ly && self.wx <= 166 {
                let wmap = if lcdc & 0x40 != 0 { 0x1c00 } else { 0x1800 };
                let wrow = (self.win_line & 7) as usize;
                let wmap_row = wmap + ((self.win_line >> 3) as usize) * 32;
                let x_start = wx.max(0);
                let first_skip = (x_start - wx) as u32; // pixels of the first tile hidden by the left edge
                let mut x = x_start;
                let mut t = (first_skip >> 3) as usize;
                let mut skip = first_skip & 7;
                while x < SCREEN_W as i32 && t < 32 {
                    let m = (wmap_row + t) & 0x1fff;
                    let (tile, attr) = (self.vram[0][m], if cgb { self.vram[1][m] } else { 0 });
                    let n = 8 - skip;
                    self.bg_tile(base, tile, attr, wrow, x, skip, n, lcdc, idx);
                    x += n as i32;
                    skip = 0;
                    t += 1;
                }
                self.win_line += 1;
            }
        } else {
            // DMG with the background switched off: colour 0
            let c0 = self.bgpal[0];
            self.fb.0[base..base + SCREEN_W].fill(c0);
            if idx {
                self.bgc.fill(0);
            }
        }

        if idx {
            self.render_sprites(ly, base, sprites, nsprites);
        }
    }

    /// One BG/window tile row: `count` pixels of the tile starting at its pixel `skip`, drawn at screen x `x`.
    #[inline]
    fn bg_tile(&mut self, base: usize, tile: u8, attr: u8, row: usize, x: i32, skip: u32, count: u32, lcdc: u8, idx: bool) {
        let t = if lcdc & 0x10 != 0 { tile as usize * 16 } else { (0x1000i32 + (tile as i8 as i32) * 16) as usize };
        let r = if attr & 0x40 != 0 { 7 - row } else { row };
        let vb = if attr & 8 != 0 { 1 } else { 0 };
        // `& 0x1fff` is always true (the tile data is inside the 8 KB bank); it lets the compiler drop the bounds checks
        let lo = self.vram[vb][(t + r * 2) & 0x1fff];
        let hi = self.vram[vb][(t + r * 2 + 1) & 0x1fff];
        let prio = if attr & 0x80 != 0 { 0x80 } else { 0 };
        self.put_tile_row(base, x, skip, count, lo, hi, attr & 0x20 != 0, ((attr & 7) as usize) * 4, prio, idx);
    }

    fn render_sprites(&mut self, ly: usize, base: usize, mut idx: [u8; 10], n: usize) {
        let tall = self.lcdc & 4 != 0;
        let h = if tall { 16 } else { 8 };
        // priority: CGB = lower OAM index first (unless OPRI says coordinate order); DMG = lower X, then lower index
        let coord_order = !self.cgb || self.opri & 1 != 0;
        if coord_order {
            // insertion sort by X (stable)
            for i in 1..n {
                let k = idx[i];
                let kx = self.oam[k as usize * 4 + 1];
                let mut j = i;
                while j > 0 && self.oam[idx[j - 1] as usize * 4 + 1] > kx {
                    idx[j] = idx[j - 1];
                    j -= 1;
                }
                idx[j] = k;
            }
        }
        let master_prio = self.cgb && self.lcdc & 1 == 0;
        for s in 0..n {
            let o = idx[s] as usize * 4;
            let y = self.oam[o] as i32 - 16;
            let x = self.oam[o + 1] as i32 - 8;
            let mut tile = self.oam[o + 2];
            let attr = self.oam[o + 3];
            let mut row = ly as i32 - y;
            if attr & 0x40 != 0 {
                row = h - 1 - row;
            }
            if tall {
                tile &= 0xfe;
            }
            let vb = if self.cgb && attr & 8 != 0 { 1 } else { 0 };
            let addr = tile as usize * 16 + row as usize * 2;
            let lo = self.vram[vb][addr];
            let hi = self.vram[vb][addr + 1];
            if lo | hi == 0 {
                continue; // a transparent row draws nothing and claims no pixel
            }
            let pal = if self.cgb { (attr & 7) as usize * 4 } else { ((attr >> 4) & 1) as usize * 4 };
            let behind = attr & 0x80 != 0;
            for k in 0..8i32 {
                let px = x + k;
                if px < 0 || px >= SCREEN_W as i32 {
                    continue;
                }
                let px = px as usize;
                if self.objdone[px] {
                    continue;
                }
                let bit = if attr & 0x20 != 0 { k } else { 7 - k };
                let c = ((lo >> bit) & 1) | (((hi >> bit) & 1) << 1);
                if c == 0 {
                    continue;
                }
                self.objdone[px] = true;
                let bg = self.bgc[px];
                let hidden = !master_prio && (bg & 3) != 0 && (behind || (bg & 0x80) != 0);
                if !hidden {
                    self.fb.0[base + px] = self.objpal[pal + c as usize];
                }
            }
        }
    }
}
