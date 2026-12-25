//! On-screen virtual keypad drawn under the LCD in the GUI window.
//! Layout is (key code, label); the loaded firmware's keymap gives the matrix position.
//! Keys the firmware doesn't have are drawn dark and can't be clicked.
use crate::keymap::{self as k, Keymap, Pos};

const COLS: usize = 3;
const BH: usize = 34;
const M: usize = 4;
const ROWS: [[(u16, &str); 3]; 8] = [
    [(k::SOFT_L, "L"), (k::UP, "^"), (k::SOFT_R, "R")],
    [(k::LEFT, "<"), (k::OK, "OK"), (k::RIGHT, ">")],
    [(k::CALL, "C"), (k::DOWN, "v"), (k::EXT_A, "E")],
    [(b'1' as u16, "1"), (b'2' as u16, "2"), (b'3' as u16, "3")],
    [(b'4' as u16, "4"), (b'5' as u16, "5"), (b'6' as u16, "6")],
    [(b'7' as u16, "7"), (b'8' as u16, "8"), (b'9' as u16, "9")],
    [(b'*' as u16, "*"), (b'0' as u16, "0"), (b'#' as u16, "#")],
    [(k::EXT_B, "F"), (0, ""), (0, "")],
];
pub const H: usize = ROWS.len() * (BH + M) + M;

fn rect(r: usize, c: usize, pw: usize) -> (usize, usize, usize, usize) {
    let bw = (pw - M * (COLS + 1)) / COLS;
    (M + c * (bw + M), M + r * (BH + M), bw, BH)
}

pub fn hit(x: usize, y: usize, top: usize, pw: usize, km: &Keymap) -> Option<Pos> {
    if y < top { return None; }
    let y = y - top;
    for (r, row) in ROWS.iter().enumerate() {
        for (c, &(code, label)) in row.iter().enumerate() {
            if label.is_empty() { continue; }
            let (rx, ry, w, h) = rect(r, c, pw);
            if x >= rx && x < rx + w && y >= ry && y < ry + h { return km.pos(code); }
        }
    }
    None
}

// 3x5 glyphs: digits, * # and a few letters
fn glyph(ch: char) -> [u8; 5] {
    match ch {
        '0' => [7,5,5,5,7], '1' => [2,6,2,2,7], '2' => [7,1,7,4,7], '3' => [7,1,7,1,7],
        '4' => [5,5,7,1,1], '5' => [7,4,7,1,7], '6' => [7,4,7,5,7], '7' => [7,1,1,1,1],
        '8' => [7,5,7,5,7], '9' => [7,5,7,1,7], '*' => [5,2,7,2,5], '#' => [5,7,5,7,5],
        '^' => [2,7,5,0,0], 'v' => [0,0,5,7,2], '<' => [1,3,7,3,1], '>' => [4,6,7,6,4],
        'L' => [4,4,4,4,7], 'R' => [6,5,6,5,5], 'O' => [7,5,5,5,7], 'K' => [5,5,6,5,5],
        'C' => [7,4,4,4,7], 'E' => [7,4,6,4,7], 'F' => [7,4,6,4,4],
        _ => [0; 5],
    }
}

pub fn draw(buf: &mut [u32], stride: usize, top: usize, held: &[Pos], mouse: Option<Pos>, km: &Keymap) {
    for y in top..top + H { for x in 0..stride { buf[y * stride + x] = 0x202428; } }
    for (r, row) in ROWS.iter().enumerate() {
        for (c, &(code, label)) in row.iter().enumerate() {
            if label.is_empty() { continue; }
            let (rx, ry, w, h) = rect(r, c, stride);
            let pos = km.pos(code);
            let down = pos.is_some_and(|p| held.contains(&p) || mouse == Some(p));
            let col = if down { 0x4a90e2 } else if pos.is_some() { 0x4a5058 } else { 0x2a2e33 };
            for y in 0..h { for x in 0..w { buf[(top + ry + y) * stride + rx + x] = col; } }
            let sc = 3;
            let tw = label.len() * 4 * sc - sc;
            let (ox, oy) = (rx + (w - tw) / 2, ry + (h - 5 * sc) / 2);
            for (i, ch) in label.chars().enumerate() {
                for (gy, bits) in glyph(ch).iter().enumerate() {
                    for gx in 0..3 {
                        if bits >> (2 - gx) & 1 == 1 {
                            for dy in 0..sc { for dx in 0..sc {
                                buf[(top + oy + gy * sc + dy) * stride + ox + (i * 4 + gx) * sc + dx] = 0xffffff;
                            } }
                        }
                    }
                }
            }
        }
    }
}
