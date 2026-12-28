//! Tiny 3x5 pixel font for on-screen readouts (digits, capitals, a little punctuation).

const GLYPHS: &[(u8, [&str; 5])] = &[
    (b'0', ["111", "101", "101", "101", "111"]),
    (b'1', ["010", "110", "010", "010", "111"]),
    (b'2', ["111", "001", "111", "100", "111"]),
    (b'3', ["111", "001", "111", "001", "111"]),
    (b'4', ["101", "101", "111", "001", "001"]),
    (b'5', ["111", "100", "111", "001", "111"]),
    (b'6', ["111", "100", "111", "101", "111"]),
    (b'7', ["111", "001", "001", "001", "001"]),
    (b'8', ["111", "101", "111", "101", "111"]),
    (b'9', ["111", "101", "111", "001", "111"]),
    (b'A', ["010", "101", "111", "101", "101"]),
    (b'B', ["110", "101", "110", "101", "110"]),
    (b'C', ["011", "100", "100", "100", "011"]),
    (b'D', ["110", "101", "101", "101", "110"]),
    (b'E', ["111", "100", "110", "100", "111"]),
    (b'F', ["111", "100", "110", "100", "100"]),
    (b'G', ["011", "100", "101", "101", "011"]),
    (b'H', ["101", "101", "111", "101", "101"]),
    (b'I', ["111", "010", "010", "010", "111"]),
    (b'J', ["001", "001", "001", "101", "010"]),
    (b'K', ["101", "101", "110", "101", "101"]),
    (b'L', ["100", "100", "100", "100", "111"]),
    (b'M', ["101", "111", "111", "101", "101"]),
    (b'N', ["110", "101", "101", "101", "101"]),
    (b'O', ["010", "101", "101", "101", "010"]),
    (b'P', ["110", "101", "110", "100", "100"]),
    (b'Q', ["010", "101", "101", "111", "011"]),
    (b'R', ["110", "101", "110", "101", "101"]),
    (b'S', ["011", "100", "010", "001", "110"]),
    (b'T', ["111", "010", "010", "010", "010"]),
    (b'U', ["101", "101", "101", "101", "111"]),
    (b'V', ["101", "101", "101", "101", "010"]),
    (b'W', ["101", "101", "111", "111", "101"]),
    (b'X', ["101", "101", "010", "101", "101"]),
    (b'Y', ["101", "101", "010", "010", "010"]),
    (b'Z', ["111", "001", "010", "100", "111"]),
    (b'.', ["000", "000", "000", "000", "010"]),
    (b':', ["000", "010", "000", "010", "000"]),
    (b'/', ["001", "001", "010", "100", "100"]),
    (b'-', ["000", "000", "111", "000", "000"]),
    (b'!', ["010", "010", "010", "000", "010"]),
    (b'<', ["001", "010", "100", "010", "001"]),
    (b'>', ["100", "010", "001", "010", "100"]),
    (b'+', ["000", "010", "111", "010", "000"]),
    (b'(', ["010", "100", "100", "100", "010"]),
    (b')', ["010", "001", "001", "001", "010"]),
    (b',', ["000", "000", "000", "010", "100"]),
    (b'\'', ["010", "010", "000", "000", "000"]),
    (b'*', ["000", "101", "010", "101", "000"]),
    (b'#', ["101", "111", "101", "111", "101"]),
    (b'?', ["111", "001", "010", "000", "010"]),
    (b'%', ["101", "001", "010", "100", "101"]),
    (b'=', ["000", "111", "000", "111", "000"]),
];

pub fn glyph(c: u8) -> Option<&'static [&'static str; 5]> {
    GLYPHS.iter().find(|g| g.0 == c.to_ascii_uppercase()).map(|g| &g.1)
}

/// Draw `s` into an RGB565 buffer of `w`×`h` at (`x`, `y`), each font pixel `unit`×`unit`, with a one-unit black shadow.
pub fn draw(fb: &mut [u16], w: usize, h: usize, x: i32, y: i32, s: &str, unit: i32, col: u16) {
    for pass in 0..2 {
        let (off, c) = if pass == 0 { (unit, 0u16) } else { (0, col) };
        let mut cx = x + off;
        for ch in s.bytes() {
            if let Some(g) = glyph(ch) {
                for (r, row) in g.iter().enumerate() {
                    for (k, b) in row.bytes().enumerate() {
                        if b == b'1' {
                            fill(fb, w, h, cx + k as i32 * unit, y + off + r as i32 * unit, unit, unit, c);
                        }
                    }
                }
            }
            cx += 4 * unit;
        }
    }
}

/// Width in pixels of `n` characters.
pub fn width(n: usize, unit: i32) -> i32 {
    n as i32 * 4 * unit - unit
}

/// Filled rectangle, clipped.
pub fn fill(fb: &mut [u16], w: usize, h: usize, x: i32, y: i32, rw: i32, rh: i32, c: u16) {
    let (x0, x1) = (x.max(0), (x + rw).min(w as i32));
    let (y0, y1) = (y.max(0), (y + rh).min(h as i32));
    if x0 >= x1 {
        return;
    }
    for yy in y0..y1 {
        fb[yy as usize * w + x0 as usize..yy as usize * w + x1 as usize].fill(c);
    }
}

/// Small text builder without allocation: `Txt::new().s("LAP ").n(2).s("/3")`.
#[derive(Clone, Copy)]
pub struct Txt {
    buf: [u8; 40],
    len: usize,
}

impl Txt {
    pub const fn new() -> Txt {
        Txt { buf: [0; 40], len: 0 }
    }

    pub fn s(mut self, s: &str) -> Txt {
        for b in s.bytes() {
            if self.len < self.buf.len() {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        self
    }

    pub fn n(self, v: u32) -> Txt {
        self.n_pad(v, 1)
    }

    /// Decimal with at least `min` digits (zero padded).
    pub fn n_pad(mut self, mut v: u32, min: usize) -> Txt {
        let mut tmp = [0u8; 10];
        let mut n = 0;
        while v > 0 || n < min.max(1) {
            tmp[n] = b'0' + (v % 10) as u8;
            v /= 10;
            n += 1;
        }
        for i in (0..n).rev() {
            if self.len < self.buf.len() {
                self.buf[self.len] = tmp[i];
                self.len += 1;
            }
        }
        self
    }

    /// `v` tenths as "12.3".
    pub fn tenths(self, v: u32) -> Txt {
        self.n(v / 10).s(".").n(v % 10)
    }

    /// Milliseconds as "m:ss.d".
    pub fn time_ms(self, ms: u32) -> Txt {
        let t = ms / 100;
        self.n(t / 600).s(":").n_pad(t / 10 % 60, 2).s(".").n(t % 10)
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }

    pub fn len(&self) -> usize {
        self.len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_is_3_by_5_binary() {
        for (c, g) in GLYPHS {
            for row in g {
                assert!(row.len() == 3 && row.bytes().all(|b| b == b'0' || b == b'1'), "{}", *c as char);
            }
        }
        assert!(glyph(b'a').is_some() && glyph(b'~').is_none());
    }

    #[test]
    fn text_builder() {
        assert_eq!(Txt::new().s("LAP ").n(2).s("/").n(3).as_str(), "LAP 2/3");
        assert_eq!(Txt::new().tenths(274).as_str(), "27.4");
        assert_eq!(Txt::new().time_ms(83_400).as_str(), "1:23.4");
        assert_eq!(Txt::new().time_ms(5_000).as_str(), "0:05.0");
    }

    #[test]
    fn draws_white_with_shadow_and_clips() {
        let mut fb = vec![0x1234u16; 64 * 16];
        draw(&mut fb, 64, 16, 1, 1, "A1", 2, 0xFFFF);
        assert!(fb.iter().any(|&p| p == 0xFFFF) && fb.iter().any(|&p| p == 0));
        draw(&mut fb, 64, 16, 60, 14, "WW", 3, 0xFFFF); // partly off screen: must not panic
        fill(&mut fb, 64, 16, -5, -5, 8, 8, 7);
        assert_eq!(fb[0], 7);
    }
}
