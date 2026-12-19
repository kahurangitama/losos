//! Compact non-zero register dump shared by `audiolab` (our state) and `audiohook` (the stock firmware's state),
//! so the two can be compared photo to photo. Read-only: every access here is a register read.
use sc_gfx::{draw_text, fill_rect, rgb};
use sc_hal::Display;
use soc_sc6531e::hw;

pub struct Group {
    pub name: &'static [u8],
    pub base: u32,
    pub words: u32,
    /// 16-bit analog-die registers read over ADI (4-byte stride) instead of 32-bit APB/AHB words.
    pub adi: bool,
}

pub static GROUPS: [Group; 19] = [
    Group { name: b"glb 8b000000", base: 0x8b00_0000, words: 128, adi: false },
    Group { name: b"glb 8b000200", base: 0x8b00_0200, words: 98, adi: false },
    Group { name: b"efuse 82002000", base: 0x8200_2000, words: 8, adi: false },
    // VBC through the AHB/DSP-matrix path: half-word access only (datasheet 6.7.5.1). Hook-only, see `collect`.
    Group { name: b"vbc ahb 10630000", base: AHB_VBC, words: 64, adi: false },
    Group { name: b"AUD 8a002000", base: 0x8a00_2000, words: 11, adi: false },
    Group { name: b"vbc 82003000", base: 0x8200_3000, words: 64, adi: false },
    Group { name: b"vbc 820031c0", base: 0x8200_31c0, words: 8, adi: false },
    Group { name: b"clkgen 8d200000", base: 0x8d20_0000, words: 32, adi: false },
    Group { name: b"ahb 20500000", base: 0x2050_0000, words: 64, adi: false },
    Group { name: b"aud_if 10c0", base: 0x8200_10c0, words: 16, adi: true },
    Group { name: b"aud_dig 1280", base: 0x8200_1280, words: 32, adi: true },
    Group { name: b"aud_ana 1380", base: 0x8200_1380, words: 32, adi: true },
    Group { name: b"ana 1000 wdg/pwm", base: 0x8200_1000, words: 48, adi: true },
    Group { name: b"ana 1100 pin/rtc", base: 0x8200_1100, words: 64, adi: true },
    Group { name: b"ana 1200 eic", base: 0x8200_1200, words: 32, adi: true },
    Group { name: b"ana 1300 auxadc", base: 0x8200_1300, words: 32, adi: true },
    Group { name: b"ana glb 1400", base: 0x8200_1400, words: 12, adi: true },
    Group { name: b"ana glb 1480", base: 0x8200_1480, words: 32, adi: true },
    Group { name: b"ana glb 1540", base: 0x8200_1540, words: 24, adi: true },
];

pub const AHB_VBC: u32 = 0x1063_0000;

pub const MAXE: usize = 480;

pub struct Dump {
    pub n: usize,
    pub overflow: bool,
    grp: [u8; MAXE],
    off: [u16; MAXE],
    val: [u32; MAXE],
}

impl Dump {
    pub const fn new() -> Self {
        Dump { n: 0, overflow: false, grp: [0; MAXE], off: [0; MAXE], val: [0; MAXE] }
    }

    /// Read every group and keep the non-zero registers.
    /// `ahb_path`: also read the half-word-only VBC window at 0x10630000 (the stock capture does; the lab has its own key).
    pub fn collect(&mut self, ahb_path: bool) {
        self.n = 0;
        self.overflow = false;
        for (gi, g) in GROUPS.iter().enumerate() {
            if g.base == AHB_VBC && !ahb_path {
                continue;
            }
            for i in 0..g.words {
                let a = g.base + i * if g.base == AHB_VBC { 2 } else { 4 };
                let v = if g.adi {
                    hw::adi_read(a)
                } else if g.base == AHB_VBC {
                    unsafe { core::ptr::read_volatile(a as *const u16) as u32 }
                } else {
                    hw::rd(a as usize)
                };
                if v == 0 {
                    continue;
                }
                if self.n == MAXE {
                    self.overflow = true;
                    return;
                }
                self.grp[self.n] = gi as u8;
                self.off[self.n] = (i * if g.base == AHB_VBC { 2 } else { 4 }) as u16;
                self.val[self.n] = v;
                self.n += 1;
            }
        }
    }

    fn put<D: Display>(&self, d: &mut D, x: u16, y: u16, i: usize, fg: u16, bg: u16) {
        let adi = GROUPS[self.grp[i] as usize].adi;
        let digits = if adi || GROUPS[self.grp[i] as usize].base == AHB_VBC { 4 } else { 8 };
        let mut b = [b' '; 13];
        hex(self.off[i] as u32, 3, &mut b);
        b[3] = b':';
        hex(self.val[i], digits, &mut b[4..]);
        draw_text(d, x, y, &b[..4 + digits], fg, bg);
    }

    /// Draw lines `scroll..scroll+rows`; returns the total line count.
    pub fn render<D: Display>(&self, d: &mut D, y0: u16, rows: usize, scroll: usize) -> usize {
        let (bg, fg, hi) = (rgb(0, 0, 0), rgb(220, 220, 220), rgb(255, 200, 0));
        fill_rect(d, 0, y0, 240, (rows * 10) as u16, bg);
        let (mut line, mut i) = (0usize, 0usize);
        while i < self.n {
            if i == 0 || self.grp[i] != self.grp[i - 1] {
                if line >= scroll && line < scroll + rows {
                    draw_text(d, 0, y0 + ((line - scroll) * 10) as u16, GROUPS[self.grp[i] as usize].name, hi, bg);
                }
                line += 1;
            }
            let two = i + 1 < self.n && self.grp[i + 1] == self.grp[i];
            if line >= scroll && line < scroll + rows {
                let y = y0 + ((line - scroll) * 10) as u16;
                self.put(d, 0, y, i, fg, bg);
                if two {
                    self.put(d, 120, y, i + 1, fg, bg);
                }
            }
            line += 1;
            i += 1 + two as usize;
        }
        line
    }
}

pub fn hex(v: u32, digits: usize, out: &mut [u8]) {
    for i in 0..digits {
        out[i] = b"0123456789abcdef"[(v >> ((digits - 1 - i) * 4) & 0xf) as usize];
    }
}
