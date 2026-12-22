//! Software drawing for apps with a look of their own: smooth shapes and baked fonts in an RGB565 picture of the whole screen.
#![cfg_attr(not(test), no_std)]

pub const W: i32 = 240;
pub const H: i32 = 320;
pub const SIZE: usize = (W * H) as usize;
pub type Pixels = [u16; SIZE];

const BAYER: [u8; 16] = [0, 4, 1, 5, 6, 2, 7, 3, 1, 5, 0, 4, 7, 3, 6, 2];

/// Between `a` (t = 0) and `b` (t = 256).
pub fn mix(a: u32, b: u32, t: i32) -> u32 {
    let t = t.clamp(0, 256) as u32;
    let (rb, g) = (0xff00ff, 0x00ff00);
    (((a & rb) * (256 - t) + (b & rb) * t) >> 8 & rb) | (((a & g) * (256 - t) + (b & g) * t) >> 8 & g)
}

/// Sine of an angle in tenths of a degree, times 4096 (Bhaskara's formula: good to a fifth of a percent).
pub fn sin(deg10: i32) -> i32 {
    let a = deg10.rem_euclid(3600);
    let (a, sign) = if a >= 1800 { (a - 1800, -1) } else { (a, 1) };
    let p = a * (1800 - a);
    sign * (p / 16 * 4096 / ((4_050_000 - p) / 64))
}
pub fn cos(deg10: i32) -> i32 {
    sin(deg10 + 900)
}

/// A baked font (tools/app_fonts.swift describes the file).
pub struct Font(pub &'static [u8]);

pub struct Glyph {
    adv: i32,
    pub w: i32,
    pub h: i32,
    x: i32,
    top: i32,
    px: &'static [u8],
}

impl Font {
    fn u16(&self, at: usize) -> usize {
        self.0[at] as usize | (self.0[at + 1] as usize) << 8
    }
    pub fn glyph(&self, c: char) -> Option<Glyph> {
        let (n, code) = (self.u16(0), c as usize);
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.u16(2 + mid * 12) < code { lo = mid + 1 } else { hi = mid }
        }
        let r = 2 + lo * 12;
        if lo == n || self.u16(r) != code {
            return None;
        }
        let at = 2 + n * 12 + self.u16(r + 8) + (self.u16(r + 10) << 16);
        Some(Glyph {
            adv: self.u16(r + 2) as i32,
            w: self.0[r + 4] as i32,
            h: self.0[r + 5] as i32,
            x: self.0[r + 6] as i8 as i32,
            top: self.0[r + 7] as i8 as i32,
            px: &self.0[at..],
        })
    }
    pub fn width(&self, s: &str) -> i32 {
        s.chars().filter_map(|c| self.glyph(c)).map(|g| g.adv).sum::<i32>() / 16
    }
}

pub struct Canvas<'a>(pub &'a mut Pixels);

impl Canvas<'_> {
    /// An opaque pixel, dithered to 16 bits.
    #[inline]
    pub fn put(&mut self, x: i32, y: i32, rgb: u32) {
        if (0..W).contains(&x) && (0..H).contains(&y) {
            let d = BAYER[((y & 3) * 4 + (x & 3)) as usize] as u32;
            let r = ((rgb >> 16) + d).min(255) >> 3;
            let g = ((rgb >> 8 & 255) + d / 2).min(255) >> 2;
            let b = ((rgb & 255) + d).min(255) >> 3;
            self.0[(y * W + x) as usize] = (r << 11 | g << 5 | b) as u16;
        }
    }
    /// `a`: opacity, 0..=256.
    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, rgb: u32, a: i32) {
        if a >= 256 {
            self.put(x, y, rgb);
        } else if a > 0 && (0..W).contains(&x) && (0..H).contains(&y) {
            let p = self.0[(y * W + x) as usize] as u32;
            let old = (p >> 11) << 19 | (p >> 5 & 63) << 10 | (p & 31) << 3;
            self.put(x, y, mix(old, rgb, a));
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, a: i32) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.blend(xx, yy, rgb, a);
            }
        }
    }
    /// A rounded rectangle; `paint` gives the colour at a place inside it.
    pub fn round(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, a: i32, paint: impl Fn(i32, i32) -> u32) {
        for yy in 0..h {
            let dy = (r - yy).max(yy + 1 - (h - r)).max(0) * 2 - 1;
            for xx in 0..w {
                let dx = (r - xx).max(xx + 1 - (w - r)).max(0) * 2 - 1;
                let c = if dx > 0 && dy > 0 { edge(dx * 8, dy * 8, r * 16) } else { 256 };
                if c > 0 {
                    self.blend(x + xx, y + yy, paint(xx, yy), c * a >> 8);
                }
            }
        }
    }
    /// The centre is the corner between pixels at (cx, cy); `r` in pixels. `paint` gets the distance from the centre in 1/16 px.
    pub fn disc(&mut self, cx: i32, cy: i32, r: i32, paint: impl Fn(i32, i32) -> u32) {
        for y in -r..r {
            for x in -r..r {
                let (dx, dy) = (x * 16 + 8, y * 16 + 8);
                let c = edge(dx, dy, r * 16);
                if c > 0 {
                    self.blend(cx + x, cy + y, paint(dx, dy), c);
                }
            }
        }
    }
    /// From and to in 1/16 px, `w`: the width in 1/16 px.
    pub fn line(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), w: i32, rgb: u32) {
        let (vx, vy) = (x1 - x0, y1 - y0);
        let len = ((vx * vx + vy * vy) as u32).isqrt().max(1) as i32;
        for y in (y0.min(y1) - w >> 4)..=(y0.max(y1) + w >> 4) {
            for x in (x0.min(x1) - w >> 4)..=(x0.max(x1) + w >> 4) {
                let (dx, dy) = (x * 16 + 8 - x0, y * 16 + 8 - y0);
                let along = (dx * vx + dy * vy) / len;
                let across = ((dx * vy - dy * vx) / len).abs();
                let c = (w / 2 + 8 - across).min(along + 8).min(len + 8 - along);
                self.blend(x, y, rgb, c.clamp(0, 16) * 16);
            }
        }
    }
    pub fn glyph(&mut self, g: &Glyph, x: i32, base: i32, paint: impl Fn(i32) -> u32) {
        let stride = (g.w as usize).div_ceil(2);
        for yy in 0..g.h {
            for xx in 0..g.w {
                let b = g.px[yy as usize * stride + xx as usize / 2];
                let a = if xx & 1 == 0 { b >> 4 } else { b & 15 } as i32;
                if a != 0 {
                    self.blend(x + g.x + xx, base - g.top + yy, paint(yy), a * 17 + 1);
                }
            }
        }
    }
    /// A faint copy of a glyph.
    pub fn glow(&mut self, g: &Glyph, x: i32, base: i32, rgb: u32, a: i32) {
        let stride = (g.w as usize).div_ceil(2);
        for yy in 0..g.h {
            for xx in 0..g.w {
                let b = g.px[yy as usize * stride + xx as usize / 2];
                if if xx & 1 == 0 { b >> 4 } else { b & 15 } > 4 {
                    self.blend(x + g.x + xx, base - g.top + yy, rgb, a);
                }
            }
        }
    }
    /// Text from `x` on, on the line `base`, not beyond `max` pixels.
    pub fn text(&mut self, f: &Font, x: i32, base: i32, max: i32, rgb: u32, s: &str) {
        let mut at = 0;
        for g in s.chars().filter_map(|c| f.glyph(c)) {
            if (at + g.adv) / 16 > max {
                return;
            }
            self.glyph(&g, x + at / 16, base, |_| rgb);
            at += g.adv;
        }
    }
    pub fn text_centered(&mut self, f: &Font, cx: i32, base: i32, rgb: u32, s: &str) {
        self.text(f, cx - f.width(s) / 2, base, W, rgb, s);
    }
    /// An icon with its middle at (cx, cy).
    pub fn icon(&mut self, f: &Font, c: char, cx: i32, cy: i32, rgb: u32) {
        if let Some(g) = f.glyph(c) {
            self.glyph(&g, cx - g.adv / 32, cy + g.adv / 32, |_| rgb);
        }
    }
    /// Half as bright.
    pub fn dim(&mut self) {
        for p in self.0.iter_mut() {
            *p = *p >> 1 & 0x7bef;
        }
    }
}

/// Coverage (0..=256) of a pixel at (dx, dy) by a disc of radius `r`; all in 1/16 px.
fn edge(dx: i32, dy: i32, r: i32) -> i32 {
    let d2 = dx * dx + dy * dy;
    if d2 <= (r - 8) * (r - 8) {
        256
    } else if d2 >= (r + 8) * (r + 8) {
        0
    } else {
        (r + 8 - (d2 as u32).isqrt() as i32) * 16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sines() {
        for a in (-3600..7200).step_by(7) {
            let want = (a as f64 / 10.0).to_radians().sin() * 4096.0;
            assert!((sin(a) as f64 - want).abs() < 14.0, "{a}: {} {want}", sin(a));
        }
    }

    #[test]
    fn colours_mix() {
        assert_eq!(mix(0x102030, 0xffffff, 0), 0x102030);
        assert_eq!(mix(0x102030, 0xfedcba, 256), 0xfedcba);
        assert_eq!(mix(0x000000, 0xfe80fe, 128), 0x7f407f);
    }
}
