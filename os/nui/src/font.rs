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
    /// Pixels per em of the letters, which come from the outline font (`svf`); the tables only hold what it lacks: icons.
    pub ppem: u8,
    /// Number of this size, for the cache of drawn glyphs.
    pub slot: u8,
    pub line: u8,
    pub base: u8,
    pub glyphs: &'static [Glyph],
    pub bitmap: &'static [u8],
    /// Sorted: (code point, glyph id).
    pub extra: &'static [(u16, u16)],
}

/// Marks a glyph id of the outline font.
pub const OUTLINE: usize = 1 << 15;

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

    /// Advance of glyph `g` in whole pixels.
    #[inline]
    pub fn advance(&self, g: usize) -> i32 {
        let adv = if g & OUTLINE != 0 { crate::svf::advance(self.ppem, g ^ OUTLINE) } else { self.glyphs[g].adv as i32 };
        (adv + 8) >> 4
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
    let (mut i, mut w) = (0, 0);
    while i < s.len() {
        let g = f.gid(next_char(s, &mut i));
        if g != 0 {
            w += f.advance(g);
        }
    }
    w
}
