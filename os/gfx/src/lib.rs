//! Immediate-mode drawing straight to the LCD; no framebuffer (RAM is scarce).
#![no_std]

use sc_hal::Display;

pub mod splash;

pub const FONT_W: u16 = 8;
pub const FONT_H: u16 = 8;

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

/// 8x8 glyph rows for `ch` (non-ASCII shows `?`); bit `n` of a row is column `n` (bit 0 = leftmost).
pub fn glyph(ch: u8) -> [u8; 8] {
    font8x8::legacy::BASIC_LEGACY[if ch < 128 { ch } else { b'?' } as usize]
}

pub fn draw_char<D: Display>(d: &mut D, x: u16, y: u16, ch: u8, fg: u16, bg: u16) {
    let ch = if ch < 128 { ch } else { b'?' };
    let glyph = &font8x8::legacy::BASIC_LEGACY[ch as usize];
    if x + FONT_W > d.width() || y + FONT_H > d.height() {
        return; // partially visible glyphs are skipped, not clipped (keeps this tiny)
    }
    let mut buf = [0u16; 64];
    for (row, bits) in glyph.iter().enumerate() {
        for col in 0..8 {
            buf[row * 8 + col] = if bits >> col & 1 != 0 { fg } else { bg };
        }
    }
    d.set_window(x, y, x + FONT_W - 1, y + FONT_H - 1);
    d.write_pixels(&buf);
}

pub fn draw_text<D: Display>(d: &mut D, mut x: u16, y: u16, s: &[u8], fg: u16, bg: u16) {
    for &c in s {
        draw_char(d, x, y, c, fg, bg);
        x = x.saturating_add(FONT_W);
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

pub fn text_width(len: usize) -> u16 {
    (len as u16).saturating_mul(FONT_W)
}
