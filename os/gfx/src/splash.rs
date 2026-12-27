//! The boot splash: the OS logo, run-length coded RGB565, made by `tools/logo_to_splash.py` (format described there).
use crate::{draw_text, fill_rect};
use sc_hal::Display;

const LEN: usize = include_bytes!("../assets/splash.bin").len();
/// Drawn once at the start: read in place from the flash (vendor/ergo/e281/cold.x), not copied to RAM.
#[cfg_attr(target_os = "none", link_section = ".rodata.once")]
static PICTURE: [u8; LEN] = *include_bytes!("../assets/splash.bin");
static SPLASH: &[u8] = &PICTURE;

/// Size in pixels of the picture.
pub fn size() -> (u16, u16) {
    header(SPLASH).map_or((0, 0), |(w, h)| (w, h))
}

fn header(d: &[u8]) -> Option<(u16, u16)> {
    let w = u16::from_le_bytes([*d.first()?, *d.get(1)?]);
    let h = u16::from_le_bytes([*d.get(2)?, *d.get(3)?]);
    (w > 0 && h > 0).then_some((w, h))
}

/// Decode `data`, handing the pixels to `out` in chunks, in order. False if the data is damaged or ends early.
fn decode(data: &[u8], mut out: impl FnMut(&[u16])) -> bool {
    let Some((w, h)) = header(data) else { return false };
    let mut left = w as usize * h as usize;
    let mut buf = [0u16; 128];
    let mut i = 4;
    while left > 0 {
        let Some(&c) = data.get(i) else { return false };
        i += 1;
        let n = (c & 0x7f) as usize + 1;
        if n > left {
            return false;
        }
        if c & 0x80 != 0 {
            let Some(p) = data.get(i..i + 2) else { return false };
            i += 2;
            buf[..n].fill(u16::from_le_bytes([p[0], p[1]]));
        } else {
            let Some(p) = data.get(i..i + n * 2) else { return false };
            i += n * 2;
            for (k, b) in p.chunks_exact(2).enumerate() {
                buf[k] = u16::from_le_bytes([b[0], b[1]]);
            }
        }
        out(&buf[..n]);
        left -= n;
    }
    true
}

/// The picture alone, as `w * h` RGB565 pixels in chunks (see [`size`]).
pub fn pixels(out: impl FnMut(&[u16])) -> bool {
    decode(SPLASH, out)
}

/// Black screen with the logo in the middle and `version` (for example "0.1.0.0042") centred near the bottom. Call `flush`
/// afterwards on a display that has a frame buffer.
pub fn show<D: Display>(d: &mut D, version: &str) {
    let (dw, dh) = (d.width(), d.height());
    fill_rect(d, 0, 0, dw, dh, 0);
    let Some((w, h)) = header(SPLASH) else { return };
    if w > dw || h > dh {
        return;
    }
    let (x, y) = ((dw - w) / 2, (dh - h) / 2);
    d.set_window(x, y, x + w - 1, y + h - 1);
    decode(SPLASH, |px| d.write_pixels(px));
    let text = version.as_bytes();
    let tw = (sc_nui::text_width(sc_nui::Font::Caption, text) as u16).min(dw);
    draw_text(d, (dw - tw) / 2, dh.saturating_sub(crate::FONT_H + 14), text, VERSION_COLOR, 0);
}

/// Dim grey: the number is for whoever has to tell builds apart, not part of the picture.
const VERSION_COLOR: u16 = crate::rgb(120, 126, 140);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_picture_decodes_to_exactly_its_size() {
        let (w, h) = size();
        assert_eq!(w, 134, "22% padding on each side of 240 px");
        let mut n = 0usize;
        let mut lit = 0usize;
        assert!(decode(SPLASH, |p| {
            n += p.len();
            lit += p.iter().filter(|&&c| c != 0).count();
        }));
        assert_eq!(n, w as usize * h as usize);
        assert!(lit > n / 4, "the logo is not blank");
    }

    #[test]
    fn damaged_data_is_refused() {
        assert!(!decode(&[], |_| {}));
        assert!(!decode(&[2, 0, 2, 0, 0x84, 0, 0], |_| {}), "a run longer than the picture");
        assert!(!decode(&[2, 0, 2, 0, 0x01, 0xff], |_| {}), "ends in the middle of a packet");
        assert!(decode(&[2, 0, 2, 0, 0x83, 0x34, 0x12], |_| {}));
    }
}
