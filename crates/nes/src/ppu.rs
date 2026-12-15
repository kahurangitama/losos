//! Scanline PPU: registers, per-line background/sprite renderer and the frame loop.
use crate::cart::Mirror;
use crate::{Nes, SCREEN_H, SCREEN_W};

const PALETTE_RGB: [u32; 64] = [
    0x666666, 0x002A88, 0x1412A7, 0x3B00A4, 0x5C007E, 0x6E0040, 0x6C0600, 0x561D00, 0x333500, 0x0B4800, 0x005200, 0x004F08, 0x00404D, 0x000000, 0x000000, 0x000000,
    0xADADAD, 0x155FD9, 0x4240FF, 0x7527FE, 0xA01ACC, 0xB71E7B, 0xB53120, 0x994E00, 0x6B6D00, 0x388700, 0x0C9300, 0x008F32, 0x007C8D, 0x000000, 0x000000, 0x000000,
    0xFFFEFF, 0x64B0FF, 0x9290FF, 0xC676FF, 0xF36AFF, 0xFE6ECC, 0xFE8170, 0xEA9E22, 0xBCBE00, 0x88D800, 0x5CE430, 0x45E082, 0x48CDDE, 0x4F4F4F, 0x000000, 0x000000,
    0xFFFEFF, 0xC0DFFF, 0xD3D2FF, 0xE8C8FF, 0xFBC2FF, 0xFEC4EA, 0xFECCC5, 0xF7D8A5, 0xE4E594, 0xCFEF96, 0xBDF4AB, 0xB3F3CC, 0xB5EBF2, 0xB8B8B8, 0x000000, 0x000000,
];

pub(crate) fn build_palette() -> [u16; 64] {
    let mut c = [0u16; 64];
    for (i, &rgb) in PALETTE_RGB.iter().enumerate() {
        let (r, g, b) = ((rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff);
        c[i] = (((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)) as u16;
    }
    c
}

impl Nes {
    #[inline(always)]
    fn chr_read(&self, a: u16) -> u8 {
        unsafe { *self.chr[((a >> 10) & 7) as usize].add((a & 0x3ff) as usize) }
    }

    fn ppu_mem_read(&self, a: u16) -> u8 {
        let a = a & 0x3fff;
        if a < 0x2000 {
            self.chr_read(a)
        } else if a < 0x3f00 {
            self.vram[(self.nt_map[((a >> 10) & 3) as usize] + (a & 0x3ff)) as usize]
        } else {
            self.palette[pal_index(a)]
        }
    }

    fn ppu_mem_write(&mut self, a: u16, v: u8) {
        let a = a & 0x3fff;
        if a < 0x2000 {
            if self.chr_is_ram {
                unsafe { *(self.chr[((a >> 10) & 7) as usize].add((a & 0x3ff) as usize) as *mut u8) = v };
            }
        } else if a < 0x3f00 {
            let i = (self.nt_map[((a >> 10) & 3) as usize] + (a & 0x3ff)) as usize;
            self.vram[i] = v;
        } else {
            self.palette[pal_index(a)] = v & 0x3f;
        }
    }

    pub(crate) fn ppu_read_reg(&mut self, r: u16) -> u8 {
        match r {
            2 => {
                let s = self.status & 0xe0;
                self.status &= 0x7f;
                self.w = false;
                s
            }
            4 => self.oam[self.oam_addr as usize],
            7 => {
                let a = self.v_addr & 0x3fff;
                let ret;
                if a >= 0x3f00 {
                    ret = self.palette[pal_index(a)];
                    self.read_buf = self.ppu_mem_read(a - 0x1000);
                } else {
                    ret = self.read_buf;
                    self.read_buf = self.ppu_mem_read(a);
                }
                self.v_addr = self.v_addr.wrapping_add(if self.ctrl & 4 != 0 { 32 } else { 1 });
                ret
            }
            _ => 0,
        }
    }

    pub(crate) fn ppu_write_reg(&mut self, r: u16, val: u8) {
        match r {
            0 => {
                let was = self.ctrl & 0x80;
                self.ctrl = val;
                self.t_addr = (self.t_addr & 0x73ff) | ((val as u16 & 3) << 10);
                if was == 0 && val & 0x80 != 0 && self.status & 0x80 != 0 {
                    self.nmi_pending = true;
                }
            }
            1 => self.mask = val,
            3 => self.oam_addr = val,
            4 => {
                self.oam[self.oam_addr as usize] = val;
                self.oam_addr = self.oam_addr.wrapping_add(1);
            }
            5 => {
                if !self.w {
                    self.t_addr = (self.t_addr & 0x7fe0) | (val as u16 >> 3);
                    self.fine_x = val & 7;
                } else {
                    self.t_addr = (self.t_addr & 0x0c1f) | ((val as u16 & 7) << 12) | ((val as u16 & 0xf8) << 2);
                }
                self.w = !self.w;
            }
            6 => {
                if !self.w {
                    self.t_addr = (self.t_addr & 0x00ff) | ((val as u16 & 0x3f) << 8);
                } else {
                    self.t_addr = (self.t_addr & 0x7f00) | val as u16;
                    self.v_addr = self.t_addr;
                }
                self.w = !self.w;
            }
            7 => {
                let a = self.v_addr;
                self.ppu_mem_write(a, val);
                self.v_addr = a.wrapping_add(if self.ctrl & 4 != 0 { 32 } else { 1 });
            }
            _ => {}
        }
    }

    /// Render the background of the current line into `self.line` from `v_addr`.
    fn render_bg(&mut self) {
        let v = self.v_addr;
        let fine_y = (v >> 12) & 7;
        let cy = (v >> 5) & 31;
        let nt_v = (v >> 11) & 1;
        let base = if self.ctrl & 0x10 != 0 { 0x1000u16 } else { 0 };
        for t in 0..33u16 {
            let cx0 = (v & 31) + t;
            let nt_h = ((v >> 10) & 1) ^ ((cx0 >> 5) & 1);
            let cx = cx0 & 31;
            let nt = self.nt_map[(nt_v << 1 | nt_h) as usize] as usize;
            let tile = self.vram[nt + (cy * 32 + cx) as usize] as u16;
            let attr = self.vram[nt + 0x3c0 + ((cy >> 2) * 8 + (cx >> 2)) as usize];
            let pal = (attr >> (((cy & 2) << 1) | (cx & 2))) & 3;
            let addr = base + tile * 16 + fine_y;
            let lo = self.chr_read(addr);
            let hi = self.chr_read(addr + 8);
            let o = (t * 8) as usize;
            let pb = pal << 2;
            for i in 0..8u8 {
                let sh = 7 - i;
                let px = ((lo >> sh) & 1) | (((hi >> sh) & 1) << 1);
                self.line[o + i as usize] = if px == 0 { 0 } else { 0x80 | pb | px };
            }
        }
    }

    /// Does sprite 0 intersect line `y`?
    fn sprite0_on_line(&self, y: u16) -> bool {
        let h = if self.ctrl & 0x20 != 0 { 16 } else { 8 };
        let top = self.oam[0] as u16 + 1;
        y >= top && y < top + h
    }

    /// Compose line `y`. `draw` = write to the framebuffer; otherwise only sprite-0 hit is determined.
    fn render_line(&mut self, y: u16, draw: bool) {
        let rendering = self.mask & 0x18 != 0;
        self.sprite0_hit_x = -1;
        if !rendering {
            if draw {
                let c = self.colors[(self.palette[0] & 0x3f) as usize];
                let o = y as usize * SCREEN_W;
                self.fb[o..o + SCREEN_W].fill(c);
            }
            return;
        }
        let bg_on = self.mask & 0x08 != 0;
        let spr_on = self.mask & 0x10 != 0;
        let s0 = spr_on && bg_on && self.status & 0x40 == 0 && self.sprite0_on_line(y);
        if !draw && !s0 {
            return;
        }
        if bg_on {
            self.render_bg();
        }
        // sprites
        let mut spr = [0u8; 256];
        if spr_on {
            let tall = self.ctrl & 0x20 != 0;
            let h: u16 = if tall { 16 } else { 8 };
            let mut count = 0;
            for i in 0..64usize {
                let sy = self.oam[i * 4] as u16 + 1;
                if y < sy || y >= sy + h {
                    continue;
                }
                count += 1;
                if count > 8 {
                    self.status |= 0x20;
                    break;
                }
                let mut tile = self.oam[i * 4 + 1] as u16;
                let at = self.oam[i * 4 + 2];
                let sx = self.oam[i * 4 + 3] as usize;
                let mut row = y - sy;
                if at & 0x80 != 0 {
                    row = h - 1 - row;
                }
                let (tbl, trow);
                if tall {
                    tbl = (tile & 1) * 0x1000;
                    tile &= 0xfe;
                    if row >= 8 {
                        tile += 1;
                        trow = row - 8;
                    } else {
                        trow = row;
                    }
                } else {
                    tbl = if self.ctrl & 8 != 0 { 0x1000 } else { 0 };
                    trow = row;
                }
                let addr = tbl + tile * 16 + trow;
                let lo = self.chr_read(addr);
                let hi = self.chr_read(addr + 8);
                let pb = 0x10 | ((at & 3) << 2);
                let flag = 0x80 | (at & 0x20) << 1; // bit 6 = behind background
                for px in 0..8usize {
                    let x = sx + px;
                    if x >= 256 {
                        break;
                    }
                    let sh = if at & 0x40 != 0 { px } else { 7 - px } as u8;
                    let p = ((lo >> sh) & 1) | (((hi >> sh) & 1) << 1);
                    if p == 0 || spr[x] != 0 {
                        continue;
                    }
                    spr[x] = flag | pb | p;
                    if i == 0 && s0 && self.sprite0_hit_x < 0 {
                        let left_ok = x >= 8 || self.mask & 6 == 6;
                        if left_ok && x != 255 && self.line[self.fine_x as usize + x] & 0x80 != 0 {
                            self.sprite0_hit_x = x as i16;
                        }
                    }
                }
            }
        }
        if !draw {
            return;
        }
        let left_bg = self.mask & 2 != 0;
        let left_spr = self.mask & 4 != 0;
        let gray = if self.mask & 1 != 0 { 0x30 } else { 0x3f };
        let fx = self.fine_x as usize;
        let o = y as usize * SCREEN_W;
        let backdrop = self.palette[0] & gray;
        for sx in 8..248usize {
            let mut idx = backdrop;
            let mut bg_opaque = false;
            if bg_on && (sx >= 8 || left_bg) {
                let b = self.line[fx + sx];
                if b & 0x80 != 0 {
                    bg_opaque = true;
                    idx = self.palette[(b & 0x1f) as usize] & gray;
                }
            }
            let s = spr[sx];
            if s != 0 && (sx >= 8 || left_spr) && (s & 0x40 == 0 || !bg_opaque) {
                idx = self.palette[(s & 0x1f) as usize] & gray;
            }
            self.fb[o + sx - 8] = self.colors[idx as usize];
        }
    }

    fn end_of_line_scroll(&mut self) {
        if self.mask & 0x18 == 0 {
            return;
        }
        let mut v = self.v_addr;
        if v & 0x7000 != 0x7000 {
            v += 0x1000;
        } else {
            v &= !0x7000;
            let mut cy = (v & 0x3e0) >> 5;
            if cy == 29 {
                cy = 0;
                v ^= 0x800;
            } else if cy == 31 {
                cy = 0;
            } else {
                cy += 1;
            }
            v = (v & !0x3e0) | (cy << 5);
        }
        self.v_addr = (v & !0x41f) | (self.t_addr & 0x41f);
    }

    pub(crate) fn run_frame_impl(&mut self, render: bool) {
        let total: u16 = if self.pal_timing { 312 } else { 262 };
        for sl in 0..total {
            self.scanline = sl;
            let cyc = if self.pal_timing {
                self.line_cycles_acc += 341 * 5;
                let c = self.line_cycles_acc / 16;
                self.line_cycles_acc %= 16;
                c
            } else {
                self.line_cycles_acc += 341;
                let c = self.line_cycles_acc / 3;
                self.line_cycles_acc %= 3;
                c
            } as i32;
            let mut budget = cyc + self.carry;
            if sl < 240 {
                self.render_line(sl, render);
                let irq_clock = self.mask & 0x18 != 0 && ((self.ctrl & 8 != 0) != (self.ctrl & 0x10 != 0) || self.ctrl & 0x20 != 0);
                if irq_clock {
                    self.mapper_scanline();
                }
                if self.sprite0_hit_x >= 0 {
                    let pre = (self.sprite0_hit_x as i32 + 1) / 3;
                    budget = self.run_cpu(pre.min(budget)) + (budget - pre.min(budget));
                    self.status |= 0x40;
                }
                self.carry = self.run_cpu(budget);
                self.end_of_line_scroll();
            } else if sl == 241 {
                self.status |= 0x80;
                if self.ctrl & 0x80 != 0 {
                    self.nmi_pending = true;
                }
                self.carry = self.run_cpu(budget);
            } else if sl == total - 1 {
                self.status &= 0x1f;
                if self.mask & 0x18 != 0 {
                    self.v_addr = (self.v_addr & !0x7be0) | (self.t_addr & 0x7be0);
                    let irq_clock = (self.ctrl & 8 != 0) != (self.ctrl & 0x10 != 0) || self.ctrl & 0x20 != 0;
                    if irq_clock {
                        self.mapper_scanline();
                    }
                }
                self.carry = self.run_cpu(budget);
            } else {
                self.carry = self.run_cpu(budget);
            }
        }
        let _ = SCREEN_H;
        let _ = Mirror::Four;
    }
}

#[inline(always)]
fn pal_index(a: u16) -> usize {
    let i = (a & 0x1f) as usize;
    if i & 0x13 == 0x10 {
        i & 0x0f
    } else {
        i
    }
}
