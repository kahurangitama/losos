//! Z-buffered flat-colour triangle rasteriser. Screen coordinates are Q16 pixels, depth is 1/z in Q12 (bigger = nearer),
//! interpolated linearly across the triangle (exact in screen space for 1/z).

use crate::span::{self, Run};

pub const MAX_W: usize = 240;
pub const MAX_H: usize = 320;

#[derive(Clone, Copy, Default)]
pub struct Pt {
    pub x: i32,
    pub y: i32,
    pub d: i32,
}

pub struct Target<'a> {
    pub w: usize,
    pub h: usize,
    pub fb: &'a mut [u16],
    pub z: &'a mut [u16],
}

/// Divides by the same number again and again, right to a millionth: the core has no division.
pub(crate) struct Divisor {
    /// 2^31 / (the number >> `down`), and its sign.
    part: i64,
    down: i32,
}
impl Divisor {
    #[inline(always)]
    pub fn new(n: i64) -> Divisor {
        let m = n.unsigned_abs();
        let down = (33 - m.leading_zeros() as i32).max(0);
        // a small number is made larger: then its inverse has all its digits
        let up = (m.leading_zeros() as i32 - 33).max(0);
        // 2^30 <= v < 2^31, so 2^62 / v fits into 32 bits
        let v = (m >> down << up) as u32;
        let part = crate::lit::full_inverse(v) as i64;
        Divisor { part: if n < 0 { -part } else { part }, down: down - up }
    }
    #[inline(always)]
    pub fn of(&self, a: i64) -> i64 {
        // a / n = a * part / 2^(62 + down)
        let k = (33 - a.unsigned_abs().leading_zeros() as i32).max(0);
        let s = 62 + self.down - k;
        let v = (a >> k) * self.part;
        if s >= 64 { 0 } else if s >= 0 { v >> s } else { v.saturating_mul(1 << (-s).min(62)) }
    }
}

#[inline]
fn row_of(y: i32) -> i32 {
    // first pixel row whose centre (r + 0.5) is at or below y
    (y + 0x7fff) >> 16
}

/// Fill one triangle. Returns false if nothing could be drawn (degenerate or entirely off screen).
pub fn tri(t: &mut Target, p: [Pt; 3], col: u16) -> bool {
    tri_ex(t, p, col, 0)
}

/// Like `tri`; `dither` 1 or 2 fills only every other pixel in a checker pattern (the two phases complement each
/// other): a cheap see-through look for ghosts. Skipped pixels keep their depth too.
pub fn tri_ex(t: &mut Target, p: [Pt; 3], col: u16, dither: u8) -> bool {
    let (a, b, c) = (p[0], p[1], p[2]);
    let (w, h) = (t.w as i32, t.h as i32);
    let (miny, maxy) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
    let (minx, maxx) = (a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x));
    if maxy < 0 || miny > h << 16 || maxx < 0 || minx > w << 16 {
        return false;
    }
    let (abx, aby) = ((b.x as i64 - a.x as i64), (b.y as i64 - a.y as i64));
    let (acx, acy) = ((c.x as i64 - a.x as i64), (c.y as i64 - a.y as i64));
    let area = (abx * acy - acx * aby) >> 16;
    if area == 0 {
        return false;
    }
    // plane of 1/z: d(x, y) = a.d + ddx (x - a.x) + ddy (y - a.y), per pixel
    let (dbd, dcd) = ((b.d - a.d) as i64, (c.d - a.d) as i64);
    let by = Divisor::new(area);
    let ddx = by.of(dbd * acy - dcd * aby).clamp(-(1 << 30), 1 << 30);
    let ddy = by.of(dcd * abx - dbd * acx).clamp(-(1 << 30), 1 << 30);

    let mut v = [a, b, c];
    if v[0].y > v[1].y {
        v.swap(0, 1);
    }
    if v[1].y > v[2].y {
        v.swap(1, 2);
    }
    if v[0].y > v[1].y {
        v.swap(0, 1);
    }
    let (top, mid, bot) = (v[0], v[1], v[2]);
    if bot.y <= top.y {
        return false;
    }
    let slope = |p: Pt, q: Pt| Divisor::new(q.y as i64 - p.y as i64).of((q.x as i64 - p.x as i64) << 16);
    let sl_long = slope(top, bot);
    for (p, q) in [(top, mid), (mid, bot)] {
        if q.y <= p.y {
            continue;
        }
        let r0 = row_of(p.y).max(0);
        let r1 = row_of(q.y).min(h);
        if r0 >= r1 {
            continue;
        }
        let sl = slope(p, q);
        let yc = ((r0 as i64) << 16) + 0x8000;
        let mut xe = p.x as i64 + ((sl * (yc - p.y as i64)) >> 16);
        let mut xl = top.x as i64 + ((sl_long * (yc - top.y as i64)) >> 16);
        for r in r0..r1 {
            let (l, rt) = if xe < xl { (xe, xl) } else { (xl, xe) };
            let x0 = (((l + 0x7fff) >> 16).max(0)) as i32;
            let x1 = (((rt + 0x7fff) >> 16).min(w as i64)) as i32;
            if x0 < x1 {
                let yr = ((r as i64) << 16) + 0x8000;
                let xr = ((x0 as i64) << 16) + 0x8000;
                let d0 = a.d as i64 + ((ddx * (xr - a.x as i64) + ddy * (yr - a.y as i64)) >> 16);
                let base = r as usize * t.w;
                if dither == 0 {
                    let zr = t.z[base + x0 as usize..base + x1 as usize].as_mut_ptr();
                    let fr = t.fb[base + x0 as usize..base + x1 as usize].as_mut_ptr_range();
                    let run = Run { at: fr.start, end: fr.end, d: d0 as i32, dd: ddx as i32, ..Run::NONE };
                    // SAFETY: both rows were cut out of the buffers above and are equally long.
                    unsafe { span::flat(&run, col, (zr as usize).wrapping_sub(fr.start as usize)) };
                } else {
                    let zr = &mut t.z[base + x0 as usize..base + x1 as usize];
                    let fr = &mut t.fb[base + x0 as usize..base + x1 as usize];
                    let (mut d, step) = (d0 as i32, ddx as i32);
                    let mut on = ((x0 + r) as u32).wrapping_add(dither as u32) & 1 == 0;
                    for (zp, fp) in zr.iter_mut().zip(fr.iter_mut()) {
                        let v = d >> 12;
                        if on && v > *zp as i32 {
                            *fp = col;
                        }
                        on = !on;
                        d = d.wrapping_add(step);
                    }
                }
            }
            xe += sl;
            xl += sl_long;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn division_by_multiplication_is_right() {
        for n in [1i64, 3, 7, 1000, 65_537, 1 << 24, 987_654_321, 1 << 40, -5, -123_456_789] {
            for a in [0i64, 1, -1, 12_345, -99_999_999, 1 << 40, -(1 << 55) + 3] {
                let (is, want) = (Divisor::new(n).of(a), a / n);
                assert!((is - want).abs() <= 1 + want.abs() / 400_000, "{a} / {n}: {is} {want}");
            }
        }
    }

    fn pt(x: f32, y: f32, d: i32) -> Pt {
        Pt { x: (x * 65536.0) as i32, y: (y * 65536.0) as i32, d: d << 12 }
    }

    fn run(w: usize, h: usize, f: impl FnOnce(&mut Target)) -> (Vec<u16>, Vec<u16>) {
        let (mut fb, mut z) = (vec![0u16; w * h], vec![0u16; w * h]);
        f(&mut Target { w, h, fb: &mut fb, z: &mut z });
        (fb, z)
    }

    #[test]
    fn right_triangle_covers_half_of_a_square() {
        let (fb, _) = run(16, 16, |t| {
            assert!(tri(t, [pt(0.0, 0.0, 100), pt(16.0, 0.0, 100), pt(0.0, 16.0, 100)], 7));
        });
        let n = fb.iter().filter(|&&p| p == 7).count();
        assert!((n as i32 - 128).abs() <= 16, "{n}");
        assert_eq!(fb[0], 7);
        assert_eq!(fb[15 * 16 + 15], 0);
    }

    #[test]
    fn both_windings_draw_and_agree() {
        let a = run(16, 16, |t| {
            tri(t, [pt(2.0, 2.0, 50), pt(14.0, 3.0, 50), pt(5.0, 13.0, 50)], 1);
        });
        let b = run(16, 16, |t| {
            tri(t, [pt(2.0, 2.0, 50), pt(5.0, 13.0, 50), pt(14.0, 3.0, 50)], 1);
        });
        assert!(a.0.iter().any(|&p| p == 1));
        assert_eq!(a.0, b.0);
    }

    #[test]
    fn nearer_triangle_wins_regardless_of_order() {
        let near = [pt(0.0, 0.0, 900), pt(16.0, 0.0, 900), pt(0.0, 16.0, 900)];
        let far = [pt(0.0, 0.0, 300), pt(16.0, 0.0, 300), pt(0.0, 16.0, 300)];
        let (fb1, _) = run(16, 16, |t| {
            tri(t, near, 1);
            tri(t, far, 2);
        });
        let (fb2, _) = run(16, 16, |t| {
            tri(t, far, 2);
            tri(t, near, 1);
        });
        assert_eq!(fb1, fb2);
        assert_eq!(fb1[1], 1);
    }

    #[test]
    fn depth_interpolates_across_the_triangle() {
        // 1/z falls from 1000 at the left to 200 at the right edge
        let (_, z) = run(32, 8, |t| {
            tri(t, [pt(0.0, 0.0, 1000), pt(32.0, 0.0, 200), pt(0.0, 8.0, 1000)], 1);
        });
        assert!(z[0] > 950, "{}", z[0]);
        assert!(z[10] < z[2]);
    }

    #[test]
    fn dithered_triangle_fills_half_and_writes_no_depth() {
        let (fb, z) = run(16, 16, |t| {
            assert!(tri_ex(t, [pt(-1.0, -1.0, 100), pt(40.0, -1.0, 100), pt(-1.0, 40.0, 100)], 9, 1));
        });
        let n = fb.iter().filter(|&&p| p == 9).count();
        assert_eq!(n, 128);
        assert!(z.iter().all(|&d| d == 0));
        assert_ne!(fb[0] == 9, fb[1] == 9);
    }

    #[test]
    fn clipping_to_the_screen_and_degenerate_input() {
        let (fb, _) = run(16, 16, |t| {
            assert!(tri(t, [pt(-100.0, -100.0, 10), pt(400.0, -50.0, 10), pt(100.0, 500.0, 10)], 3));
            assert!(!tri(t, [pt(1.0, 1.0, 10), pt(5.0, 5.0, 10), pt(9.0, 9.0, 10)], 4));
            assert!(!tri(t, [pt(-50.0, 2.0, 10), pt(-40.0, 2.0, 10), pt(-45.0, 9.0, 10)], 5));
        });
        assert!(fb.iter().all(|&p| p == 3));
    }
}
