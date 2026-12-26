//! One line of text drawn row by row in two colours, for screens without widgets: the apps' `text` call, the boot screen,
//! the service pages and the crash screen. No frame buffer and no allocator needed.
use crate::font::{self, F11, OUTLINE};
use crate::gfx::{mix, spread, GLYPH_W};

/// Callers place their texts by cells of this width; a line is painted at least as wide as its cells.
pub const CELL: usize = 8;
/// Rows of a line, and the baseline counted from the top one. Capitals and digits fill rows 1 to 8.
pub const ROWS: usize = 12;
const BASE: i32 = 9;
const MAX: usize = 80;

pub struct Line {
    /// Glyph and pen position.
    at: [(u16, i16); MAX],
    n: usize,
    width: usize,
}

impl Line {
    /// Lay out UTF-8 text; what the font lacks shows as `?`. After two spaces the pen returns to the cells: columns stay columns.
    pub fn new(s: &[u8]) -> Line {
        let mut l = Line { at: [(0, 0); MAX], n: 0, width: 0 };
        let (mut i, mut cells, mut pen, mut spaces) = (0, 0, 0i32, 0);
        while i < s.len() && l.n < MAX {
            let c = font::next_char(s, &mut i);
            if c == 0x20 {
                spaces += 1;
            } else {
                if spaces > 1 {
                    pen = (cells * CELL) as i32;
                }
                spaces = 0;
            }
            let g = match F11.gid(c) {
                0 => F11.gid(b'?' as u32),
                g => g,
            };
            l.at[l.n] = ((g & !OUTLINE) as u16, pen as i16);
            l.n += 1;
            pen += font::whole(F11.advance(g));
            cells += 1;
        }
        l.width = (cells * CELL).max(pen.max(0) as usize);
        l
    }

    /// Pixels painted in each row.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Row `y` (below `ROWS`) of the line into `out`, cut at its end.
    pub fn row(&self, y: usize, out: &mut [u16], fg: u16, bg: u16) {
        out.fill(bg);
        let ink = spread(fg);
        for &(g, pen) in &self.at[..self.n] {
            let b = crate::svf::bitmap(F11.slot as usize, F11.ppem, g as usize);
            let r = y as i32 - (BASE - b.top as i32);
            if r < 0 || r >= b.h as i32 {
                continue;
            }
            let bytes = (b.w as usize).div_ceil(2);
            // SAFETY: the bitmap holds `h` rows of `bytes` bytes and stays until the next call of `bitmap`.
            let bits = unsafe { core::slice::from_raw_parts(b.bits.add(r as usize * bytes), bytes) };
            for k in 0..b.w as usize {
                let a = bits[k / 2] >> (4 - 4 * (k & 1)) & 15;
                let x = pen as i32 + b.x as i32 + k as i32;
                if a != 0 && x >= 0 {
                    if let Some(p) = out.get_mut(x as usize) {
                        *p = mix(ink, *p, GLYPH_W[a as usize] as u32);
                    }
                }
            }
        }
    }
}

/// Forget the drawn glyphs. For the crash screen: the crash may have come in the middle of drawing one.
pub fn forget() {
    crate::svf::forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_covers_its_cells_and_keeps_columns() {
        let _g = crate::tests::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let l = Line::new(b"ill  42");
        assert_eq!(l.width(), 7 * CELL);
        assert_eq!(l.at[5].1, 5 * CELL as i16);
        assert!(l.at[1].1 < CELL as i16);
    }

    #[test]
    fn letters_fit_the_rows_and_cyrillic_is_drawn() {
        let _g = crate::tests::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for s in ["Hjgpqy|()$", "Їжак Ґуд щ"] {
            let l = Line::new(s.as_bytes());
            let mut ink = 0;
            for y in 0..ROWS {
                let mut out = [0u16; 240];
                l.row(y, &mut out, 0xffff, 0);
                ink += out.iter().filter(|&&p| p != 0).count();
                assert!(out[l.width()..].iter().all(|&p| p == 0));
            }
            assert!(ink > 100);
            for &(g, _) in &l.at[..l.n] {
                let b = crate::svf::bitmap(F11.slot as usize, F11.ppem, g as usize);
                assert!(b.h == 0 || (BASE - b.top as i32 >= -1 && BASE - b.top as i32 + b.h as i32 <= ROWS as i32), "{s} {g} {} {}", b.top, b.h);
            }
        }
        assert_eq!(Line::new("☃".as_bytes()).at[0].0, Line::new(b"?").at[0].0);
    }
}
