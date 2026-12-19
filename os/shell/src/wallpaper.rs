//! The wallpapers the firmware brings along. The first is a picture in flash; the others are gradients, painted on demand.
use sc_image::{Frame, H, W};

pub const BUILT_IN: [&str; 5] = ["Mountains", "Aurora", "Sunset", "Ocean", "Midnight"];

pub static MOUNTAINS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wallpaper.bin"));

/// Top, middle and bottom colour.
const GRADIENTS: [[u32; 3]; 4] =
    [[0x0b1e3a, 0x127a6e, 0x3b2a6e], [0x2b1b4e, 0xb3486b, 0xe8935c], [0x06243f, 0x0f5c8c, 0x1b9aa5], [0x05070f, 0x141c33, 0x2b3152]];

pub fn paint(index: usize, out: &mut Frame) {
    if index == 0 {
        for (p, b) in out.iter_mut().zip(MOUNTAINS.chunks_exact(2)) {
            *p = u16::from_le_bytes([b[0], b[1]]);
        }
        return;
    }
    // ordered dithering: RGB565 bands visibly in slow gradients otherwise
    const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let stops = GRADIENTS[index - 1];
    for y in 0..H {
        let t = (y * 512 / H) as i32;
        let (a, b, t) = if t < 256 { (stops[0], stops[1], t) } else { (stops[1], stops[2], t - 256) };
        for x in 0..W {
            let d = BAYER[y & 3][x & 3];
            let ch = |shift: u32, bits: u32| {
                let (p, q) = ((a >> shift & 255) as i32, (b >> shift & 255) as i32);
                let v = p + (q - p) * t / 256;
                let step = 256 >> bits;
                ((v + d * step / 16).clamp(0, 255) as u16) >> (8 - bits)
            };
            out[y * W + x] = ch(16, 5) << 11 | ch(8, 6) << 5 | ch(0, 5);
        }
    }
}

/// Darken a photo a little, so that the white clock and labels stay readable on it.
pub fn darken(frame: &mut Frame) {
    for p in frame.iter_mut() {
        let (r, g, b) = (*p >> 11, *p >> 5 & 63, *p & 31);
        *p = (r * 3 / 4) << 11 | (g * 3 / 4) << 5 | b * 3 / 4;
    }
}
