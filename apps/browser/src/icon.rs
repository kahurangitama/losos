//! The small picture of a site: PNG, JPEG, BMP, or a Windows icon file.
use sc_image::{decode_on, Mode, Scratch};

pub const SIDE: usize = 32;
pub type Icon = [u16; SIDE * SIDE];

fn mix(c: u32, a: u32, under: u16) -> u16 {
    let (ur, ug, ub) = ((under >> 11) as u32 * 255 / 31, (under >> 5 & 63) as u32 * 255 / 63, (under & 31) as u32 * 255 / 31);
    let m = |c: u32, u: u32| (c * a + u * (255 - a)) / 255;
    let (r, g, b) = (m(c >> 16 & 255, ur), m(c >> 8 & 255, ug), m(c & 255, ub));
    ((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16
}

/// Draw the icon in `file` on `ground`.
pub fn decode(file: &[u8], ground: u16, out: &mut Icon, scratch: &mut Scratch) -> bool {
    let picture = |mut data: &[u8], out: &mut Icon, scratch: &mut Scratch| decode_on(&mut data, Mode::Whole, SIDE, SIDE, ground, out, scratch);
    if !file.starts_with(&[0, 0, 1, 0]) {
        return picture(file, out, scratch);
    }
    let Some(data) = best(file) else { return false };
    if data.starts_with(&[0x89, b'P']) { picture(data, out, scratch) } else { bitmap(data, ground, out).is_some() }
}

/// The picture of an icon file whose size fits best.
fn best(file: &[u8]) -> Option<&[u8]> {
    let n = u16::from_le_bytes([*file.get(4)?, *file.get(5)?]) as usize;
    let entries = file.get(6..)?.chunks_exact(16).take(n.min(32));
    let side = |e: &[u8]| if e[0] == 0 { 256 } else { e[0] as i32 };
    // as large as ours or larger, but not much; else the largest
    let e = entries.min_by_key(|e| (if side(e) >= SIDE as i32 { side(e) } else { 1000 - side(e) }, -(e[6] as i32)))?;
    let word = |o: usize| u32::from_le_bytes([e[o], e[o + 1], e[o + 2], e[o + 3]]) as usize;
    file.get(word(12)..word(12).checked_add(word(8))?)
}

/// A bitmap without a file header, twice as high as it says: under it lies the mask of what is seen.
fn bitmap(d: &[u8], ground: u16, out: &mut Icon) -> Option<()> {
    let word = |o: usize| Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize);
    let (head, w, h) = (word(0)?, word(4)?, word(8)? / 2);
    let bits = u16::from_le_bytes([*d.get(14)?, *d.get(15)?]) as usize;
    if word(16)? != 0 || !(1..=256).contains(&w) || !(1..=256).contains(&h) || !matches!(bits, 1 | 4 | 8 | 24 | 32) {
        return None;
    }
    let colors = if bits <= 8 { Some(word(32)?).filter(|&c| c > 0).unwrap_or(1 << bits).min(256) } else { 0 };
    let palette = d.get(head..head.checked_add(colors * 4)?)?;
    let pixels = d.get(head + colors * 4..)?;
    let (row, mask_row) = ((w * bits).div_ceil(32) * 4, w.div_ceil(32) * 4);
    let mask = pixels.get(row * h..).unwrap_or(&[]);
    let clear = |x: usize, y: usize| mask.get(y * mask_row + x / 8).is_some_and(|b| b >> (7 - x % 8) & 1 == 1);
    // some have an empty alpha channel and mean the mask
    let alpha = bits == 32 && pixels.get(..row * h)?.chunks_exact(4).any(|p| p[3] != 0);
    for ty in 0..SIDE {
        for tx in 0..SIDE {
            let (x, y) = (tx * w / SIDE, h - 1 - ty * h / SIDE);
            let line = pixels.get(y * row..(y + 1) * row)?;
            let (c, a) = match bits {
                24 | 32 => {
                    let p = &line[x * bits / 8..];
                    ((p[2] as u32) << 16 | (p[1] as u32) << 8 | p[0] as u32, if alpha { p[3] as u32 } else { 255 })
                }
                _ => {
                    let i = (line[x * bits / 8] >> (8 - bits - x * bits % 8)) as usize & ((1 << bits) - 1);
                    let p = palette.get(i * 4..i * 4 + 3).unwrap_or(&[0; 3]);
                    ((p[2] as u32) << 16 | (p[1] as u32) << 8 | p[0] as u32, 255)
                }
            };
            let a = if !alpha && clear(x, y) { 0 } else { a };
            out[ty * SIDE + tx] = mix(c, a, ground);
        }
    }
    Some(())
}

/// Half as large, for the address bar.
pub fn half(from: &Icon, to: &mut [u16; SIDE * SIDE / 4]) {
    for (i, t) in to.iter_mut().enumerate() {
        let (x, y) = (i % (SIDE / 2) * 2, i / (SIDE / 2) * 2);
        let four = [from[y * SIDE + x], from[y * SIDE + x + 1], from[(y + 1) * SIDE + x], from[(y + 1) * SIDE + x + 1]];
        let mean = |shift: u32, mask: u32| (four.iter().map(|&p| p as u32 >> shift & mask).sum::<u32>() + 2) / 4;
        *t = (mean(11, 31) << 11 | mean(5, 63) << 5 | mean(0, 31)) as u16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(bits: u16, palette: &[u8], rows: &[u8], mask: &[u8]) -> Vec<u8> {
        let mut d = vec![];
        for n in [40u32, 2, 4] {
            d.extend(n.to_le_bytes());
        }
        d.extend([1, 0]);
        d.extend(bits.to_le_bytes());
        d.extend([0; 24]);
        d.extend(palette);
        d.extend(rows);
        d.extend(mask);
        let mut f = vec![0, 0, 1, 0, 2, 0];
        // a smaller one first, which leads nowhere
        f.extend([1, 1, 0, 0, 1, 0, 1, 0, 9, 0, 0, 0, 0xff, 0xff, 0, 0]);
        f.extend([2, 2, 0, 0, 1, 0, bits as u8, 0]);
        f.extend((d.len() as u32).to_le_bytes());
        f.extend(38u32.to_le_bytes());
        f.extend(d);
        f
    }

    #[test]
    fn windows_icons() {
        let mut out = [0; SIDE * SIDE];
        let corners = |o: &Icon| [o[0], o[SIDE - 1], o[SIDE * (SIDE - 1)], o[SIDE * SIDE - 1]];
        let mut scratch = Box::new(Scratch::new());
        // bottom row first: blue, half white; above it red, nothing
        let f = file(32, &[], &[255, 0, 0, 255, 255, 255, 255, 128, 0, 0, 255, 255, 9, 9, 9, 0], &[0; 8]);
        assert!(decode(&f, 0, &mut out, &mut scratch));
        let c = corners(&out);
        assert_eq!(c[..3], [0xf800, 0, 0x001f]);
        assert!((c[3] >> 11).abs_diff(16) <= 1);
        // 4 bits with a palette of two; the mask hides the pixel at the top right
        let mut palette = [0; 64];
        palette[4..7].copy_from_slice(&[0, 255, 0]);
        let f = file(4, &palette, &[0x01, 0, 0, 0, 0x10, 0, 0, 0], &[0, 0, 0, 0, 0x40, 0, 0, 0]);
        assert!(decode(&f, 0xffff, &mut out, &mut scratch));
        assert_eq!(corners(&out), [0x07e0, 0xffff, 0, 0x07e0]);
        let mut small = [0; SIDE * SIDE / 4];
        half(&out, &mut small);
        assert_eq!((small[0], small[15]), (0x07e0, 0xffff));
        // cut off anywhere
        (0..f.len()).for_each(|n| {
            decode(&f[..n], 0, &mut out, &mut scratch);
        });
    }
}
