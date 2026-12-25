//! On-screen virtual keypad drawn under the LCD in the GUI window.
//! Layout is (key idx, label); idx = firmware keypad matrix index (see keymap.bin).
const COLS: usize = 3;
const BH: usize = 34;
const M: usize = 4;
const ROWS: [[(usize, &str); 3]; 8] = [
    [(6, "L"), (7, "^"), (10, "R")],
    [(5, "<"), (8, "OK"), (9, ">")],
    [(0, "C"), (15, "v"), (30, "E")],
    [(1, "1"), (16, "2"), (11, "3")],
    [(2, "4"), (17, "5"), (12, "6")],
    [(3, "7"), (18, "8"), (13, "9")],
    [(4, "*"), (19, "0"), (14, "#")],
    [(31, "F"), (31, ""), (31, "")],
];
pub const H: usize = ROWS.len() * (BH + M) + M;

fn rect(r: usize, c: usize, pw: usize) -> (usize, usize, usize, usize) {
    let bw = (pw - M * (COLS + 1)) / COLS;
    (M + c * (bw + M), M + r * (BH + M), bw, BH)
}

pub fn hit(x: usize, y: usize, top: usize, pw: usize) -> Option<usize> {
    if y < top { return None; }
    let y = y - top;
    for (r, row) in ROWS.iter().enumerate() {
        if r == ROWS.len() - 1 { break; } // spare row not clickable
        for (c, &(idx, _)) in row.iter().enumerate() {
            let (rx, ry, w, h) = rect(r, c, pw);
            if x >= rx && x < rx + w && y >= ry && y < ry + h { return Some(idx); }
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

pub fn draw(buf: &mut [u32], stride: usize, top: usize, held: &[usize], mouse: Option<usize>) {
    for y in top..top + H { for x in 0..stride { buf[y * stride + x] = 0x202428; } }
    for (r, row) in ROWS.iter().enumerate() {
        for (c, &(idx, label)) in row.iter().enumerate() {
            if label.is_empty() { continue; }
            let (rx, ry, w, h) = rect(r, c, stride);
            let down = held.contains(&idx) || mouse == Some(idx);
            let col = if down { 0x4a90e2 } else { 0x4a5058 };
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
