//! A circuit: a closed Catmull-Rom spline through the control points of a `TrackDef`, sampled into `n` points with
//! tangents, headings, segment lengths and road heights. Everything the game asks about the track (where am I, how far
//! off the road, how high is the ground here, where is the AI car at sample position s) is answered from these tables.
//!
//! The land around the road is a smooth height field (`TrackDef::hills`); the road follows it, smoothed, and the ground
//! near the road is flattened to the road so that the road lies on it. Further out the hills come back, and `walls`
//! raises the land into canyon or valley sides.
use sc_3d::math::{isqrt, Trig};

pub const PER: usize = 8; // samples per control-point span
pub const MAX_CTRL: usize = 24;
pub const MAX_N: usize = MAX_CTRL * PER;
/// Half the road width, the kerb width beside it (Q16).
pub const HALF_W: i32 = 5 << 16;
pub const KERB: i32 = 58982; // 0.9
/// Ground within this distance of the centre line is exactly at road height (Q16); hills return by `HILLS_BACK`.
pub const FLAT: i32 = 20 << 16;
const HILLS_BACK: i32 = 16 << 16;
/// The canyon walls start this far from the centre line.
const WALLS_FROM: i32 = 34 << 16;

/// One wave of the height field: amplitude (units), wavelength along x and z (units), phase (angle units).
#[derive(Clone, Copy)]
pub struct Hill {
    pub amp: f32,
    pub wx: f32,
    pub wz: f32,
    pub phase: i32,
}

pub struct TrackDef {
    /// For messages of the tests.
    #[allow(dead_code)]
    pub name: &'static str,
    pub ctrl: &'static [[i16; 2]],
    pub hills: [Hill; 3],
    /// Rise of the land per unit of distance beyond `WALLS_FROM`, in 1/256.
    pub walls: i32,
}

pub struct Track {
    pub n: usize,
    /// Centre line x, z (Q16).
    pub p: [[i32; 2]; MAX_N],
    /// Road height (Q16).
    pub y: [i32; MAX_N],
    /// Unit tangent, Q14.
    pub t: [[i32; 2]; MAX_N],
    /// Heading as an angle (4096 per turn, forward = (sin, cos)).
    pub heading: [i32; MAX_N],
    /// Pitch of the road (angle units, positive = climbing).
    pub slope: [i32; MAX_N],
    /// Distance from sample i to i+1 (Q16).
    pub seg: [i32; MAX_N],
    /// Speed the AI can carry through the corner ahead (Q16 units/s).
    pub corner_cap: [i32; MAX_N],
    /// How sharp the bend ahead of this sample is (angle units over the next few samples, signed: + = right).
    pub bend: [i32; MAX_N],
    pub length: i32,
    pub hills: [Hill; 3],
    pub walls: i32,
    /// Bounding box of the centre line (Q16): min x, min z, max x, max z.
    pub bbox: [i32; 4],
    /// A lap at the corner speeds with brisk acceleration and braking (ms): what the medal times are measured by.
    pub ideal_ms: i32,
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

/// Square root by Newton's method (no FPU instructions are assumed; runs at build time only).
fn sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut r = if x > 1.0 { x / 2.0 } else { 1.0 };
    for _ in 0..12 {
        r = 0.5 * (r + x / r);
    }
    r
}

/// Smooth 0..1 (Q16) ramp of `x` between `a` and `b`.
fn smooth(x: i32, a: i32, b: i32) -> i32 {
    if x <= a {
        return 0;
    }
    if x >= b {
        return 65536;
    }
    let t = (x - a) as i64 * 65536 / (b - a) as i64;
    ((t * t * (3 * 65536 - 2 * t)) >> 32) as i32
}

impl Track {
    #[cfg(test)]
    pub const ZERO: Track = Track {
        n: 0,
        p: [[0; 2]; MAX_N],
        y: [0; MAX_N],
        t: [[0; 2]; MAX_N],
        heading: [0; MAX_N],
        slope: [0; MAX_N],
        seg: [0; MAX_N],
        corner_cap: [0; MAX_N],
        bend: [0; MAX_N],
        length: 0,
        hills: [Hill { amp: 0.0, wx: 1.0, wz: 1.0, phase: 0 }; 3],
        walls: 0,
        bbox: [0; 4],
        ideal_ms: 0,
    };

    /// Build from a definition; `reverse` drives it the other way round.
    pub fn build(&mut self, def: &TrackDef, reverse: bool, tr: &Trig) {
        let nc = def.ctrl.len().min(MAX_CTRL);
        let ctrl = |i: usize| {
            let k = if reverse { (nc - i % nc) % nc } else { i % nc };
            let c = def.ctrl[k];
            [c[0] as f32, c[1] as f32]
        };
        let c = |i: usize, k: isize| ctrl(((i as isize + k).rem_euclid(nc as isize)) as usize);
        self.n = nc * PER;
        self.hills = def.hills;
        self.walls = def.walls;
        let n = self.n;
        for i in 0..nc {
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
        self.bbox = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
        for i in 0..n {
            let (a, b) = (self.p[(i + n - 1) % n], self.p[(i + 1) % n]);
            let (dx, dz) = ((b[0] - a[0]) as i64, (b[1] - a[1]) as i64);
            let len = isqrt((dx * dx + dz * dz) as u64).max(1) as i64;
            self.t[i] = [((dx << 14) / len) as i32, ((dz << 14) / len) as i32];
            self.heading[i] = heading_of(dx as f32, dz as f32);
            let (sx, sz) = ((b[0] - self.p[i][0]) as i64, (b[1] - self.p[i][1]) as i64);
            self.seg[i] = isqrt((sx * sx + sz * sz) as u64) as i32;
            total += self.seg[i] as i64;
            let p = self.p[i];
            self.bbox = [self.bbox[0].min(p[0]), self.bbox[1].min(p[1]), self.bbox[2].max(p[0]), self.bbox[3].max(p[1])];
        }
        self.length = total as i32;
        // road heights: the land under the centre line, smoothed so that the road rolls instead of bumping
        for i in 0..n {
            self.y[i] = self.hill(tr, self.p[i]);
        }
        let mut tmp = [0i32; MAX_N];
        for _ in 0..6 {
            for i in 0..n {
                tmp[i] = (self.y[(i + n - 1) % n] + 2 * self.y[i] + self.y[(i + 1) % n]) / 4;
            }
            self.y[..n].copy_from_slice(&tmp[..n]);
        }
        for i in 0..n {
            let dy = (self.y[(i + 1) % n] - self.y[(i + n - 1) % n]) as f32;
            let ds = (self.seg[i] + self.seg[(i + n - 1) % n]).max(1) as f32;
            self.slope[i] = (atan_unit((dy / ds).clamp(-1.0, 1.0)) * (4096.0 / core::f32::consts::TAU)) as i32;
        }
        for i in 0..n {
            let ahead = angle_diff(self.heading[(i + 6) % n], self.heading[i]);
            self.bend[i] = ahead;
            let slow = ((ahead.abs() - 400).max(0) as i64 * 65536 / 30) as i32;
            self.corner_cap[i] = ((33 << 16) - slow).max(12 << 16);
        }
        // ideal lap: the corner speeds joined by acceleration (18 units/s²) and braking (30 units/s²)
        let mut v = [0f32; MAX_N];
        for i in 0..n {
            v[i] = self.corner_cap[i] as f32 / 65536.0;
        }
        for _ in 0..2 {
            for i in 0..n {
                let j = (i + 1) % n;
                let s = self.seg[i] as f32 / 65536.0;
                v[j] = v[j].min(sqrt(v[i] * v[i] + 2.0 * 18.0 * s));
            }
            for i in (0..n).rev() {
                let j = (i + 1) % n;
                let s = self.seg[i] as f32 / 65536.0;
                v[i] = v[i].min(sqrt(v[j] * v[j] + 2.0 * 30.0 * s));
            }
        }
        let mut t = 0f32;
        for i in 0..n {
            t += (self.seg[i] as f32 / 65536.0) / ((v[i] + v[(i + 1) % n]) / 2.0).max(1.0);
        }
        self.ideal_ms = (t * 1000.0) as i32;
    }

    /// The raw height field (Q16) at `pos` (x, z in Q16).
    pub fn hill(&self, tr: &Trig, pos: [i32; 2]) -> i32 {
        let mut h = 0i64;
        for w in &self.hills {
            if w.amp == 0.0 {
                continue;
            }
            let ax = (pos[0] as i64 * 4096 / ((w.wx * 65536.0) as i64).max(1)) as i32 + w.phase;
            let az = (pos[1] as i64 * 4096 / ((w.wz * 65536.0) as i64).max(1)) as i32 + w.phase * 3;
            h += ((w.amp * 65536.0) as i64 * tr.sin(ax) as i64 >> 14) * tr.cos(az) as i64 >> 14;
        }
        h as i32
    }

    /// Height of the ground at `pos`, given the distance `d` to the centre line and the road height `yr` there.
    pub fn ground(&self, tr: &Trig, pos: [i32; 2], d: i32, yr: i32) -> i32 {
        let b = smooth(d, FLAT, FLAT + HILLS_BACK) as i64;
        let h = self.hill(tr, pos);
        let wall = if d > WALLS_FROM { ((d - WALLS_FROM) as i64 * self.walls as i64 >> 8) as i32 } else { 0 };
        yr + (((h - yr) as i64 * b) >> 16) as i32 + wall
    }

    /// Distance from `pos` to the centre line (Q16) and the road height at the nearest point. Searches every segment.
    pub fn distance(&self, pos: [i32; 2]) -> (i32, i32) {
        let n = self.n;
        let mut best = (i64::MAX, 0i32);
        for i in 0..n {
            let (a, b) = (self.p[i], self.p[(i + 1) % n]);
            let (apx, apz) = ((pos[0] - a[0]) as i64 >> 4, (pos[1] - a[1]) as i64 >> 4);
            // quick reject: this segment's start is further away along x or z than the best found so far allows
            if best.0 != i64::MAX {
                let lim = isqrt(best.0 as u64) as i64 + (1 << 16);
                if apx.abs() > lim || apz.abs() > lim {
                    continue;
                }
            }
            let (abx, abz) = ((b[0] - a[0]) as i64 >> 4, (b[1] - a[1]) as i64 >> 4);
            let len2 = (abx * abx + abz * abz).max(1);
            let t = ((apx * abx + apz * abz) * 65536 / len2).clamp(0, 65536);
            let (cx, cz) = (apx - (abx * t >> 16), apz - (abz * t >> 16));
            let d2 = cx * cx + cz * cz;
            if d2 < best.0 {
                let yr = self.y[i] + (((self.y[(i + 1) % n] - self.y[i]) as i64 * t) >> 16) as i32;
                best = (d2, yr);
            }
        }
        ((isqrt(best.0 as u64) << 4) as i32, best.1)
    }

    /// Centre line position, tangent, heading and height at fractional sample `s` (Q16 sample index, wraps).
    pub fn at(&self, s: i32) -> ([i32; 2], [i32; 2], i32, i32) {
        let n = self.n as i32;
        let whole = (s >> 16).rem_euclid(n) as usize;
        let f = (s & 0xffff) as i64;
        let (a, b) = (whole, (whole + 1) % self.n);
        let lerp = |x: i32, y: i32| (x as i64 + (((y - x) as i64 * f) >> 16)) as i32;
        let pos = [lerp(self.p[a][0], self.p[b][0]), lerp(self.p[a][1], self.p[b][1])];
        let tan = [lerp(self.t[a][0], self.t[b][0]), lerp(self.t[a][1], self.t[b][1])];
        let hd = self.heading[a] + (((angle_diff(self.heading[b], self.heading[a]) as i64 * f) >> 16) as i32);
        (pos, tan, hd & 4095, lerp(self.y[a], self.y[b]))
    }

    /// Road height and slope near sample `i` at `pos` (interpolated along the road).
    pub fn height_near(&self, i: usize, pos: [i32; 2]) -> (i32, i32) {
        let n = self.n;
        let along = (((pos[0] - self.p[i][0]) as i64 * self.t[i][0] as i64 + (pos[1] - self.p[i][1]) as i64 * self.t[i][1] as i64) >> 14) as i32;
        let (j, f) = if along >= 0 { ((i + 1) % n, along) } else { ((i + n - 1) % n, -along) };
        let seg = if along >= 0 { self.seg[i] } else { self.seg[j] }.max(1);
        let f = (f as i64 * 65536 / seg as i64).clamp(0, 65536);
        let y = self.y[i] + (((self.y[j] - self.y[i]) as i64 * f) >> 16) as i32;
        let sl = self.slope[i] + (((self.slope[j] - self.slope[i]) as i64 * f) >> 16) as i32;
        (y, sl)
    }

    /// Right-hand normal of sample `i` (unit, Q14).
    pub fn right(&self, i: usize) -> [i32; 2] {
        [self.t[i][1], -self.t[i][0]]
    }

    /// Point at lateral offset `off` (Q16, + = right) of sample `i`.
    pub fn beside(&self, i: usize, off: i32) -> [i32; 2] {
        let r = self.right(i);
        [self.p[i][0] + ((r[0] as i64 * off as i64) >> 14) as i32, self.p[i][1] + ((r[1] as i64 * off as i64) >> 14) as i32]
    }

    /// Nearest sample to `pos` searching around `hint`, and the signed lateral offset from the centre line
    /// (positive = right of the direction of travel, Q16).
    pub fn nearest(&self, hint: usize, pos: [i32; 2]) -> (usize, i32) {
        let n = self.n as i32;
        let mut best = (hint % self.n, i64::MAX);
        for k in -8i32..=8 {
            let i = (hint as i32 + k).rem_euclid(n) as usize;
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
pub mod tests {
    use super::*;
    use crate::tracks::TRACKS;

    pub fn trig() -> Trig {
        let mut t = Trig::ZERO;
        t.init();
        t
    }

    pub fn track(k: usize, reverse: bool) -> Box<Track> {
        let mut t = Box::new(Track::ZERO);
        t.build(&TRACKS[k].def, reverse, &trig());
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
    fn every_circuit_is_closed_smooth_wide_enough_and_does_not_cross_itself() {
        for k in 0..TRACKS.len() {
            for rev in [false, true] {
                let t = track(k, rev);
                let n = t.n;
                let name = TRACKS[k].def.name;
                let len_units = t.length as f64 / 65536.0;
                assert!(len_units > 400.0 && len_units < 1300.0, "{name}: length {len_units}");
                let mut min_r = f64::MAX;
                for i in 0..n {
                    let s = t.seg[i] as f64 / 65536.0;
                    assert!(s > 2.0 && s < 9.5, "{name}: segment {i} is {s}");
                    let dh = angle_diff(t.heading[(i + 1) % n], t.heading[i]).abs() as f64 * core::f64::consts::TAU / 4096.0;
                    if dh > 1e-3 {
                        min_r = min_r.min(s / dh);
                    }
                    let (sn, cs) = ((t.heading[i] as f64 * core::f64::consts::TAU / 4096.0).sin(), (t.heading[i] as f64 * core::f64::consts::TAU / 4096.0).cos());
                    assert!((t.t[i][0] as f64 / 16384.0 - sn).abs() < 0.02 && (t.t[i][1] as f64 / 16384.0 - cs).abs() < 0.02, "{name}: sample {i}");
                    // the road never climbs steeper than about 1 in 6
                    assert!(t.slope[i].abs() < 110, "{name}: slope {} at {i}", t.slope[i]);
                }
                assert!(min_r > 11.0, "{name}: tightest radius {min_r}");
                // parts of the road that are far apart along it stay well apart on the ground
                for i in (0..n).step_by(2) {
                    for j in (0..n).step_by(2) {
                        let gap = (i as i32 - j as i32).rem_euclid(n as i32).min((j as i32 - i as i32).rem_euclid(n as i32));
                        if gap < 14 {
                            continue;
                        }
                        let (dx, dz) = ((t.p[i][0] - t.p[j][0]) as f64 / 65536.0, (t.p[i][1] - t.p[j][1]) as f64 / 65536.0);
                        let d = (dx * dx + dz * dz).sqrt();
                        assert!(d > 38.0, "{name}: samples {i} and {j} only {d:.1} apart");
                    }
                }
            }
        }
    }

    #[test]
    fn reverse_runs_the_same_line_the_other_way() {
        let (f, r) = (track(0, false), track(0, true));
        assert_eq!(f.n, r.n);
        assert!((f.length - r.length).abs() < f.length / 50);
        assert_eq!(f.p[0], r.p[0]);
        assert!(angle_diff(f.heading[0], r.heading[0] + 2048).abs() < 40);
    }

    #[test]
    fn nearest_lateral_offset_and_ground() {
        let tr = trig();
        let t = track(1, false);
        for i in [0usize, 17, 52, t.n - 1] {
            let off = 3 << 16;
            let pos = t.beside(i, off);
            let (j, lat) = t.nearest((i + 3) % t.n, pos);
            assert_eq!(j, i);
            assert!((lat - off).abs() < 2000, "lateral {lat}");
            let (d, yr) = t.distance(pos);
            assert!((d - off).abs() < 4000, "distance {d}");
            assert!((yr - t.y[i]).abs() < 1 << 14);
            // on and beside the road the ground is the road
            assert_eq!(t.ground(&tr, pos, d, yr), yr);
            let (yh, _) = t.height_near(i, pos);
            assert!((yh - yr).abs() < 1 << 14);
        }
    }

    #[test]
    fn interpolation_between_samples() {
        let t = track(0, false);
        let (p, _, h, y) = t.at(5 << 16);
        assert_eq!(p, t.p[5]);
        assert_eq!(h, t.heading[5]);
        assert_eq!(y, t.y[5]);
        let (mid, _, _, _) = t.at((5 << 16) + 0x8000);
        assert!((mid[0] - (t.p[5][0] + t.p[6][0]) / 2).abs() < 2);
        let (w, _, _, _) = t.at(((t.n as i32) << 16) + (3 << 16)); // wraps
        assert_eq!(w, t.p[3]);
    }

    /// `TRACK_PPM=/tmp/t cargo test -p app-racer top_down` writes /tmp/t0.ppm.. with the circuits from above.
    #[test]
    fn top_down_pictures() {
        let Ok(path) = std::env::var("TRACK_PPM") else { return };
        for k in 0..TRACKS.len() {
            let t = track(k, false);
            let mut img = vec![255u8; 300 * 300 * 3];
            for i in 0..t.n {
                for s in -5..=5 {
                    let pos = t.beside(i, s << 16);
                    let x = (pos[0] as f64 / 65536.0 + 150.0) as usize;
                    let z = (pos[1] as f64 / 65536.0 + 150.0) as usize;
                    let kk = (z.min(299) * 300 + x.min(299)) * 3;
                    let c = if i == 0 { [255, 0, 0] } else { let v = (128 + (t.y[i] >> 14)).clamp(0, 255) as u8; [v / 2, v / 2, v] };
                    img[kk..kk + 3].copy_from_slice(&c);
                }
            }
            let mut out = b"P6\n300 300\n255\n".to_vec();
            out.extend(img);
            std::fs::write(format!("{path}{k}.ppm"), out).unwrap();
        }
    }
}
