//! Font tables (generated, see tools/gen_fonts.py) and text metrics.

use crate::kern;

/// One glyph. `adv` is the advance in 1/16 pixel; `off` points into the font's 4 bpp bitmap, rows of `(w + 1) / 2` bytes.
pub struct Glyph {
    pub off: u32,
    pub adv: u16,
    pub w: u8,
    pub h: u8,
    pub xo: i8,
    pub yo: i8,
}

pub struct Font {
    /// Pixels per em of the letters, which come from the outline font (`svf`); the tables only hold what it lacks: icons.
    pub ppem: u8,
    /// Number of this size, for the cache of drawn glyphs.
    pub slot: u8,
    pub line: u8,
    pub base: u8,
    /// Taken off every advance, in 1/16 px (the letter spacing of the display sizes).
    pub tight: u8,
    pub glyphs: &'static [Glyph],
    pub bitmap: &'static [u8],
    /// Sorted: (code point, glyph id).
    pub extra: &'static [(u16, u16)],
}

/// Marks a glyph id of the outline font.
pub const OUTLINE: usize = 1 << 15;

/// A size of the design system: letters only, all of them from the outline.
const fn plain(ppem: u8, slot: u8, line: u8, base: u8, tight: u8) -> Font {
    Font { ppem, slot, line, base, tight, glyphs: &[], bitmap: &[], extra: &[] }
}
pub static F8: Font = plain(8, 6, 10, 2, 0);
pub static F9: Font = plain(9, 7, 11, 2, 0);
pub static F10: Font = plain(10, 8, 12, 2, 0);
pub static F11_TIME: Font = plain(11, 9, 12, 2, 0);
pub static F11: Font = plain(11, 9, 14, 3, 0);
pub static F12_PILL: Font = plain(12, 0, 14, 3, 0);
pub static F12_BODY: Font = plain(12, 0, 16, 4, 0);
pub static F13_KEY: Font = plain(13, 10, 16, 3, 0);
pub static F13: Font = plain(13, 10, 17, 4, 0);
pub static F14_BODY: Font = plain(14, 1, 18, 4, 0);
pub static F15: Font = plain(15, 11, 18, 3, 0);
pub static F16_HEAD: Font = plain(16, 2, 20, 4, 0);
pub static F22: Font = plain(22, 12, 26, 5, 8);
pub static F30: Font = plain(30, 14, 34, 7, 8);
pub static F40: Font = plain(40, 13, 44, 7, 8);

/// Texts of lists and long texts, one pixel apart (`tree::sized`). Those of 11, 12 and 13 px are the ones of the design.
pub static R9: Font = plain(9, 7, 12, 3, 0);
pub static R10: Font = plain(10, 8, 13, 3, 0);
pub static R11: Font = plain(11, 9, 14, 3, 0);
pub static R12: Font = plain(12, 0, 16, 4, 0);
pub static R13: Font = plain(13, 10, 17, 4, 0);
pub static R14: Font = plain(14, 1, 18, 4, 0);
pub static R15: Font = plain(15, 11, 19, 4, 0);
pub static R16: Font = plain(16, 2, 21, 5, 0);
pub static R17: Font = plain(17, 15, 22, 5, 0);
pub static R18: Font = plain(18, 3, 23, 5, 0);

impl Font {
    /// Glyph id of a code point, 0 if the font has none.
    #[inline]
    pub fn gid(&self, cp: u32) -> usize {
        let g = crate::svf::gid(cp);
        if g != 0 {
            return g | OUTLINE;
        }
        self.extra.binary_search_by_key(&(cp.min(0xffff) as u16), |e| e.0).map_or(0, |i| self.extra[i].1 as usize)
    }

    /// Advance of glyph `g` in 1/16 pixel. Sum them up and round the sum ([`whole`]): rounding each one makes long texts too wide or too narrow.
    #[inline]
    pub fn advance(&self, g: usize) -> i32 {
        let adv = if g & OUTLINE != 0 { crate::svf::advance(self.ppem, g ^ OUTLINE) } else { self.glyphs[g].adv as i32 };
        adv - self.tight as i32
    }

    /// Change of the distance between glyph `a` and the glyph `b` after it, in 1/16 pixel.
    #[inline]
    pub fn kern(&self, a: usize, b: usize) -> i32 {
        if a & b & OUTLINE == 0 {
            return 0;
        }
        let (a, b) = (kern::LEFT.get(a ^ OUTLINE), kern::RIGHT.get(b ^ OUTLINE));
        let (row, column) = (a.map_or(0, |&v| v as usize), b.map_or(0, |&v| v as usize));
        let v = kern::PAIRS[row * kern::COLUMNS + column] as i32 * self.ppem as i32 * 16;
        (v + if v < 0 { -250 } else { 250 }) / 500
    }
}

/// 1/16 pixels to the nearest whole pixel.
#[inline]
pub fn whole(x: i32) -> i32 {
    (x + 8) >> 4
}

/// UTF-8 decoder over a byte slice (the input is a `&str`, so it is valid).
#[inline]
pub fn next_char(s: &[u8], i: &mut usize) -> u32 {
    let b = s[*i];
    if b < 0x80 {
        *i += 1;
        return b as u32;
    }
    let (n, init) = if b >= 0xf0 {
        (3, (b & 7) as u32)
    } else if b >= 0xe0 {
        (2, (b & 15) as u32)
    } else {
        (1, (b & 31) as u32)
    };
    let mut c = init;
    for k in 1..=n {
        c = (c << 6) | (s.get(*i + k).copied().unwrap_or(0x80) & 0x3f) as u32;
    }
    *i += n + 1;
    c
}

/// Width in pixels of `s` (one line).
pub fn text_width(f: &Font, s: &[u8]) -> i32 {
    let (mut i, mut w, mut last) = (0, 0, 0);
    while i < s.len() {
        let g = f.gid(next_char(s, &mut i));
        if g != 0 {
            w += f.kern(last, g) + f.advance(g);
        }
        last = g;
    }
    whole(w)
}
