//! Immediate-mode drawing straight to the LCD; no framebuffer (RAM is scarce).
#![no_std]

use sc_hal::Display;
use sc_nui::plain::{self, Line};

pub mod splash;
pub use sc_nui::plain::forget as forget_glyphs;

pub const FONT_W: u16 = plain::CELL as u16;
pub const FONT_H: u16 = 8;
/// Rows painted by `draw_text`.
pub const TEXT_H: u16 = plain::ROWS as u16;

pub const BLACK: u16 = 0x0000;
pub const WHITE: u16 = 0xFFFF;

pub const fn rgb(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3)
}

/// Clip a rect to the display. Returns None if empty.
fn clip<D: Display>(d: &D, x: u16, y: u16, w: u16, h: u16) -> Option<(u16, u16, u16, u16)> {
    let (dw, dh) = (d.width(), d.height());
    if w == 0 || h == 0 || x >= dw || y >= dh {
        return None;
    }
    Some((x, y, w.min(dw - x), h.min(dh - y)))
}

pub fn fill_rect<D: Display>(d: &mut D, x: u16, y: u16, w: u16, h: u16, c: u16) {
    if let Some((x, y, w, h)) = clip(d, x, y, w, h) {
        d.set_window(x, y, x + w - 1, y + h - 1);
        d.fill(c, w as u32 * h as u32);
    }
}

/// One line of UTF-8 text on an opaque background, in the letters of the user interface. Its place is counted in cells of
/// `FONT_W` x `FONT_H` with the top left corner at (`x`, `y`); tails of letters reach `TEXT_H`. Cut at the screen's edges.
pub fn draw_text<D: Display>(d: &mut D, x: u16, y: u16, s: &[u8], fg: u16, bg: u16) {
    let line = Line::new(s);
    let mut row = [0u16; 240];
    if let Some((x, y, w, h)) = clip(d, x, y, line.width().min(row.len()) as u16, TEXT_H) {
        d.set_window(x, y, x + w - 1, y + h - 1);
        for r in 0..h as usize {
            line.row(r, &mut row[..w as usize], fg, bg);
            d.write_pixels(&row[..w as usize]);
        }
    }
}

/// Draw a `size`x`size` 1bpp bitmap (row-major, MSB first, rows byte-aligned).
pub fn draw_mono<D: Display>(d: &mut D, x: u16, y: u16, size: u16, bits: &[u8], fg: u16, bg: u16) {
    let size = size as usize;
    if size > 32 || x as usize + size > d.width() as usize || y as usize + size > d.height() as usize {
        return;
    }
    let stride = size.div_ceil(8);
    d.set_window(x, y, x + size as u16 - 1, y + size as u16 - 1);
    let mut row = [0u16; 32];
    for r in 0..size {
        for c in 0..size {
            let on = bits.get(r * stride + c / 8).is_some_and(|b| b >> (7 - c % 8) & 1 != 0);
            row[c] = if on { fg } else { bg };
        }
        d.write_pixels(&row[..size]);
    }
}
