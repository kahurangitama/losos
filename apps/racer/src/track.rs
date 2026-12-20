//! The circuit: a closed Catmull-Rom spline through a few control points, sampled into `N` points with tangents,
//! headings and segment lengths. Everything the game asks about the track (where am I, how far off the road, where is
//! the AI car at sample position s) is answered from these tables.
use sc_3d::math::isqrt;

pub const PER: usize = 8; // samples per control-point span
const CTRL: [[f32; 2]; 13] = [
    [0.0, -80.0],
    [50.0, -80.0],
    [90.0, -50.0],
    [95.0, 0.0],
    [65.0, 35.0],
    [70.0, 75.0],
    [30.0, 95.0],
    [-20.0, 80.0],
    [-30.0, 40.0],
    [-70.0, 30.0],
    [-95.0, -10.0],
    [-80.0, -55.0],
    [-45.0, -75.0],
];
pub const N: usize = CTRL.len() * PER;
/// Half the road width, the kerb width beside it (Q16).
pub const HALF_W: i32 = 5 << 16;
pub const KERB: i32 = 58982; // 0.9

pub struct Track {
    /// Centre line x, z (Q16).
    pub p: [[i32; 2]; N],
    /// Unit tangent, Q14.
    pub t: [[i32; 2]; N],
    /// Heading as an angle (4096 per turn, forward = (sin, cos)).
    pub heading: [i32; N],
    /// Distance from sample i to i+1 (Q16).
    pub seg: [i32; N],
    /// Speed the AI can carry through the corner ahead (Q16 units/s).
    pub corner_cap: [i32; N],
    pub length: i32,
}

/// Arc tangent for |x| <= 1 (max error about 1e-5 rad).
fn atan_unit(x: f32) -> f32 {
    let x2 = x * x;
    x * (0.999866 - x2 * (0.3302995 - x2 * (0.180141 - x2 * (0.085133 - x2 * 0.0208351))))
}

/// Angle of the direction (`x`, `z`) with forward = +z, in 4096ths of a turn (0..4095).
pub fn heading_of(x: f32, z: f32) -> i32 {
    // atan2(x, z): angle measured from +z towards +x
    let (ax, az) = (if x < 0.0 { -x } else { x }, if z < 0.0 { -z } else { z });
    let a = if ax <= az { if az == 0.0 { 0.0 } else { atan_unit(ax / az) } } else { core::f32::consts::FRAC_PI_2 - atan_unit(az / ax) };
    let a = if z < 0.0 { core::f32::consts::PI - a } else { a };
    let a = if x < 0.0 { -a } else { a };
    ((a * (4096.0 / core::f32::consts::TAU)) as i32) & 4095
}

/// Shortest signed difference `a - b` of two angles.
pub fn angle_diff(a: i32, b: i32) -> i32 {
    ((a - b + 2048) & 4095) - 2048
}

impl Track {
    #[cfg(test)]
    pub const ZERO: Track = Track { p: [[0; 2]; N], t: [[0; 2]; N], heading: [0; N], seg: [0; N], corner_cap: [0; N], length: 0 };

    pub fn build(&mut self) {
        let c = |i: usize, k: isize| CTRL[((i as isize + k).rem_euclid(CTRL.len() as isize)) as usize];
        for i in 0..CTRL.len() {
            let (p0, p1, p2, p3) = (c(i, -1), c(i, 0), c(i, 1), c(i, 2));
            for k in 0..PER {
                let t = k as f32 / PER as f32;
                let (t2, t3) = (t * t, t * t * t);
                let mut o = [0i32; 2];
                for d in 0..2 {
                    let v = 0.5 * (2.0 * p1[d] + (-p0[d] + p2[d]) * t + (2.0 * p0[d] - 5.0 * p1[d] + 4.0 * p2[d] - p3[d]) * t2 + (-p0[d] + 3.0 * p1[d] - 3.0 * p2[d] + p3[d]) * t3);
                    o[d] = (v * 65536.0) as i32;
                }
                self.p[i * PER + k] = o;
            }
        }
        let mut total = 0i64;
        for i in 0..N {
            let (a, b, z) = (self.p[(i + N - 1) % N], self.p[(i + 1) % N], self.p[(i + 1) % N]);
            let (dx, dz) = ((b[0] - a[0]) as i64, (b[1] - a[1]) as i64);
            let len = isqrt((dx * dx + dz * dz) as u64).max(1) as i64;
            self.t[i] = [((dx << 14) / len) as i32, ((dz << 14) / len) as i32];
            self.heading[i] = heading_of(dx as f32, dz as f32);
            let (sx, sz) = ((z[0] - self.p[i][0]) as i64, (z[1] - self.p[i][1]) as i64);
            self.seg[i] = isqrt((sx * sx + sz * sz) as u64) as i32;
            total += self.seg[i] as i64;
        }
        self.length = total as i32;
        for i in 0..N {
            let ahead = angle_diff(self.heading[(i + 6) % N], self.heading[i]).abs();
            let slow = ((ahead - 400).max(0) as i64 * 65536 / 30) as i32;
            self.corner_cap[i] = ((33 << 16) - slow).max(12 << 16);
        }
    }

    /// Centre line position and tangent at fractional sample `s` (Q16 sample index, wraps).
    pub fn at(&self, s: i32) -> ([i32; 2], [i32; 2], i32) {
        let n = N as i32;
        let whole = (s >> 16).rem_euclid(n) as usize;
        let f = (s & 0xffff) as i64;
        let (a, b) = (whole, (whole + 1) % N);
        let lerp = |x: i32, y: i32| (x as i64 + (((y - x) as i64 * f) >> 16)) as i32;
        let pos = [lerp(self.p[a][0], self.p[b][0]), lerp(self.p[a][1], self.p[b][1])];
        let tan = [lerp(self.t[a][0], self.t[b][0]), lerp(self.t[a][1], self.t[b][1])];
        let hd = self.heading[a] + (((angle_diff(self.heading[b], self.heading[a]) as i64 * f) >> 16) as i32);
        (pos, tan, hd & 4095)
    }

    /// Right-hand normal of sample `i` (unit, Q14).
    pub fn right(&self, i: usize) -> [i32; 2] {
        [self.t[i][1], -self.t[i][0]]
    }

    /// Nearest sample to `pos` searching around `hint`, and the signed lateral offset from the centre line
    /// (positive = right of the direction of travel, Q16).
    pub fn nearest(&self, hint: usize, pos: [i32; 2]) -> (usize, i32) {
        let mut best = (hint, i64::MAX);
        for k in -8i32..=8 {
            let i = (hint as i32 + k).rem_euclid(N as i32) as usize;
            let (dx, dz) = ((pos[0] - self.p[i][0]) as i64, (pos[1] - self.p[i][1]) as i64);
            let d = dx * dx + dz * dz;
            if d < best.1 {
                best = (i, d);
            }
        }
        let i = best.0;
        let r = self.right(i);
        let lat = (((pos[0] - self.p[i][0]) as i64 * r[0] as i64 + (pos[1] - self.p[i][1]) as i64 * r[1] as i64) >> 14) as i32;
        (i, lat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Box<Track> {
        let mut t = Box::new(Track::ZERO);
        t.build();
        t
    }

    #[test]
    fn heading_matches_directions() {
        assert_eq!(heading_of(0.0, 1.0), 0);
        assert!((heading_of(1.0, 0.0) - 1024).abs() <= 1);
        assert!((heading_of(0.0, -1.0) - 2048).abs() <= 1);
        assert!((heading_of(-1.0, 0.0) - 3072).abs() <= 1);
        assert!((heading_of(1.0, 1.0) - 512).abs() <= 2);
        assert_eq!(angle_diff(10, 4090), 16);
        assert_eq!(angle_diff(4090, 10), -16);
    }

    #[test]
    fn circuit_is_closed_smooth_and_wide_enough() {
        let t = track();
        let len_units = t.length as f64 / 65536.0;
        assert!(len_units > 450.0 && len_units < 900.0, "length {len_units}");
        let mut min_r = f64::MAX;
        for i in 0..N {
            // consecutive samples evenly spaced within a factor, heading change per sample bounded
            let s = t.seg[i] as f64 / 65536.0;
            assert!(s > 2.0 && s < 9.0, "segment {i} is {s}");
            let dh = angle_diff(t.heading[(i + 1) % N], t.heading[i]).abs() as f64 * core::f64::consts::TAU / 4096.0;
            if dh > 1e-3 {
                min_r = min_r.min(s / dh);
            }
            // the tangent agrees with the heading
            let (sn, cs) = ((t.heading[i] as f64 * core::f64::consts::TAU / 4096.0).sin(), (t.heading[i] as f64 * core::f64::consts::TAU / 4096.0).cos());
            assert!((t.t[i][0] as f64 / 16384.0 - sn).abs() < 0.02 && (t.t[i][1] as f64 / 16384.0 - cs).abs() < 0.02, "sample {i}");
        }
        // the road is 10 wide; the inside edge must not fold over
        assert!(min_r > 11.0, "tightest radius {min_r}");
    }

    #[test]
    fn nearest_and_lateral_offset() {
        let t = track();
        for i in [0usize, 17, 52, N - 1] {
            let r = t.right(i);
            let off = 3 << 16;
            let pos = [t.p[i][0] + ((r[0] as i64 * off as i64) >> 14) as i32, t.p[i][1] + ((r[1] as i64 * off as i64) >> 14) as i32];
            let (j, lat) = t.nearest((i + 3) % N, pos);
            assert_eq!(j, i);
            assert!((lat - off).abs() < 2000, "lateral {lat}");
        }
    }

    #[test]
    fn interpolation_between_samples() {
        let t = track();
        let (p, _, h) = t.at(5 << 16);
        assert_eq!(p, t.p[5]);
        assert_eq!(h, t.heading[5]);
        let (mid, _, _) = t.at((5 << 16) + 0x8000);
        assert!((mid[0] - (t.p[5][0] + t.p[6][0]) / 2).abs() < 2);
        let (w, _, _) = t.at(((N as i32) << 16) + (3 << 16)); // wraps
        assert_eq!(w, t.p[3]);
    }

    #[test]
    fn top_down_picture() {
        let Ok(path) = std::env::var("TRACK_PPM") else { return };
        let t = track();
        let mut img = vec![255u8; 220 * 220 * 3];
        for i in 0..N {
            for s in -5..=5 {
                let r = t.right(i);
                let x = ((t.p[i][0] as f64 / 65536.0) + s as f64 * r[0] as f64 / 16384.0 + 110.0) as usize;
                let z = ((t.p[i][1] as f64 / 65536.0) + s as f64 * r[1] as f64 / 16384.0 + 110.0) as usize;
                let k = (z.min(219) * 220 + x.min(219)) * 3;
                let c = if i == 0 { [255, 0, 0] } else { [60, 60, 60] };
                img[k..k + 3].copy_from_slice(&c);
            }
        }
        let mut out = b"P6\n220 220\n255\n".to_vec();
        out.extend(img);
        std::fs::write(path, out).unwrap();
    }
}
