//! Font tables (generated, see tools/gen_fonts.py) and text metrics.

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
    /// Pixels per em of the outline font the text comes from (`vector-font`); the tables then only hold what it lacks. 0 = tables only.
    #[cfg_attr(not(feature = "vector-font"), allow(dead_code))]
    pub ppem: u8,
    /// Number of this size, for the cache of drawn glyphs.
    #[cfg_attr(not(feature = "vector-font"), allow(dead_code))]
    pub slot: u8,
    pub line: u8,
    pub base: u8,
    pub kern_scale: u8,
    /// Number of right-hand kerning classes (row length of `pairs`).
    pub rcnt: u8,
    pub glyphs: &'static [Glyph],
    pub bitmap: &'static [u8],
    /// Code points above 0x7e, sorted: (code point, glyph id).
    pub extra: &'static [(u16, u16)],
    pub left: &'static [u8],
    pub right: &'static [u8],
    pub pairs: &'static [i8],
}

/// Marks a glyph id of the outline font.
#[cfg(feature = "vector-font")]
pub const OUTLINE: usize = 1 << 15;

impl Font {
    /// Glyph id of a code point, 0 if the font has none.
    #[inline]
    pub fn gid(&self, cp: u32) -> usize {
        #[cfg(feature = "vector-font")]
        if self.ppem != 0 {
            let g = crate::svf::gid(cp);
            if g != 0 {
                return g | OUTLINE;
            }
            return self.extra.binary_search_by_key(&(cp.min(0xffff) as u16), |e| e.0).map_or(0, |i| self.extra[i].1 as usize);
        }
        if (0x20..0x7f).contains(&cp) {
            return (cp - 0x1f) as usize;
        }
        if cp > 0xffff {
            return 0;
        }
        match self.extra.binary_search_by_key(&(cp as u16), |e| e.0) {
            Ok(i) => self.extra[i].1 as usize,
            Err(_) => 0,
        }
    }

    /// Kerning between two glyphs in 1/16 pixel.
    #[inline]
    pub fn kern(&self, l: usize, r: usize) -> i32 {
        let (lc, rc) = (self.left[l] as usize, self.right[r] as usize);
        if lc == 0 || rc == 0 {
            return 0;
        }
        (self.pairs[(lc - 1) * self.rcnt as usize + rc - 1] as i32 * self.kern_scale as i32) >> 4
    }

    /// Advance in whole pixels of glyph `g` followed by glyph `next` (0 = none), as LVGL rounds it.
    #[inline]
    pub fn advance(&self, g: usize, next: usize) -> i32 {
        #[cfg(feature = "vector-font")]
        if self.ppem != 0 {
            let adv = if g & OUTLINE != 0 { crate::svf::advance(self.ppem, g ^ OUTLINE) } else { self.glyphs[g].adv as i32 };
            return (adv + 8) >> 4;
        }
        let k = if next != 0 { self.kern(g, next) } else { 0 };
        (self.glyphs[g].adv as i32 + k + 8) >> 4
    }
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
    if s.is_empty() {
        return 0;
    }
    let mut i = 0;
    let mut w = 0;
    let mut g = f.gid(next_char(s, &mut i));
    loop {
        let more = i < s.len();
        let n = if more { f.gid(next_char(s, &mut i)) } else { 0 };
        if g != 0 {
            w += f.advance(g, n);
        }
        if !more {
            return w;
        }
        g = n;
    }
}
