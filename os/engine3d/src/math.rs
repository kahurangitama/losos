//! Fixed-point maths: angles are 4096 units per turn, matrix entries are Q14, positions Q16 (65536 = 1 unit).

pub const ONE: i32 = 1 << 14;
/// Angle units per full turn, per half turn and per quarter turn.
pub const TURN: i32 = 4096;
pub const HALF: i32 = 2048;
pub const QUARTER: i32 = 1024;

pub struct Trig {
    q: [i16; 1025],
}

impl Trig {
    pub const ZERO: Trig = Trig { q: [0; 1025] };

    /// One quarter wave in Q14, from a Taylor series (the only floating-point use; runs once, 257 entries).
    pub fn init(&mut self) {
        for i in 0..=1024usize {
            let x = i as f32 * (core::f32::consts::FRAC_PI_2 / 1024.0);
            let x2 = x * x;
            let s = x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0 * (1.0 - x2 / 72.0 * (1.0 - x2 / 110.0)))));
            let v = (s * 16384.0 + 0.5) as i32;
            self.q[i] = v.min(16384) as i16;
        }
    }

    pub fn sin(&self, a: i32) -> i32 {
        let a = a & (TURN - 1);
        let (q, i) = (a >> 10, (a & 1023) as usize);
        (match q {
            0 => self.q[i],
            1 => self.q[1024 - i],
            2 => -self.q[i],
            _ => -self.q[1024 - i],
        }) as i32
    }

    pub fn cos(&self, a: i32) -> i32 {
        self.sin(a + QUARTER)
    }
}

pub fn isqrt(n: u64) -> u64 {
    let mut r = 0u64;
    let mut bit = 1u64 << 62;
    let mut n = n;
    while bit > n {
        bit >>= 2;
    }
    while bit != 0 {
        if n >= r + bit {
            n -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    r
}

/// Rotation (Q14) plus translation (Q16).
#[derive(Clone, Copy)]
pub struct Mat {
    pub r: [[i32; 3]; 3],
    pub t: [i32; 3],
}

impl Mat {
    pub const IDENT: Mat = Mat { r: [[ONE, 0, 0], [0, ONE, 0], [0, 0, ONE]], t: [0; 3] };

    /// About the y axis: x' = c x + s z, z' = -s x + c z.
    pub fn rot_y(tr: &Trig, a: i32) -> Mat {
        let (s, c) = (tr.sin(a), tr.cos(a));
        Mat { r: [[c, 0, s], [0, ONE, 0], [-s, 0, c]], t: [0; 3] }
    }

    /// About the x axis: y' = c y - s z, z' = s y + c z.
    pub fn rot_x(tr: &Trig, a: i32) -> Mat {
        let (s, c) = (tr.sin(a), tr.cos(a));
        Mat { r: [[ONE, 0, 0], [0, c, -s], [0, s, c]], t: [0; 3] }
    }

    /// About the z axis: x' = c x - s y, y' = s x + c y.
    pub fn rot_z(tr: &Trig, a: i32) -> Mat {
        let (s, c) = (tr.sin(a), tr.cos(a));
        Mat { r: [[c, -s, 0], [s, c, 0], [0, 0, ONE]], t: [0; 3] }
    }

    /// The same rotation moved to `t` (Q16).
    pub fn at(mut self, t: [i32; 3]) -> Mat {
        self.t = t;
        self
    }

    pub fn apply(&self, v: [i32; 3]) -> [i32; 3] {
        let mut o = [0; 3];
        for i in 0..3 {
            let s = self.r[i][0] as i64 * v[0] as i64 + self.r[i][1] as i64 * v[1] as i64 + self.r[i][2] as i64 * v[2] as i64;
            o[i] = (s >> 14) as i32 + self.t[i];
        }
        o
    }

    /// `self` after `b`: (self * b)(v) = self(b(v)).
    pub fn mul(&self, b: &Mat) -> Mat {
        let mut r = [[0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = (self.r[i][0] * b.r[0][j] + self.r[i][1] * b.r[1][j] + self.r[i][2] * b.r[2][j]) >> 14;
            }
        }
        Mat { r, t: self.apply(b.t) }
    }

    pub fn scaled(mut self, s: i32) -> Mat {
        for row in self.r.iter_mut() {
            for e in row.iter_mut() {
                *e = ((*e as i64 * s as i64) >> 14) as i32;
            }
        }
        self
    }

    /// Rotation part transposed applied to `v` (inverse rotation for an unscaled rotation).
    pub fn apply_t(&self, v: [i32; 3]) -> [i32; 3] {
        let mut o = [0; 3];
        for i in 0..3 {
            let s = self.r[0][i] as i64 * v[0] as i64 + self.r[1][i] as i64 * v[1] as i64 + self.r[2][i] as i64 * v[2] as i64;
            o[i] = (s >> 14) as i32;
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_table() {
        let mut t = Trig::ZERO;
        t.init();
        assert_eq!(t.sin(0), 0);
        assert_eq!(t.sin(1024), 16384);
        assert_eq!(t.sin(2048), 0);
        assert_eq!(t.sin(3072), -16384);
        assert_eq!(t.cos(0), 16384);
        for a in 0..4096 {
            let want = (a as f64 * core::f64::consts::TAU / 4096.0).sin() * 16384.0;
            assert!((t.sin(a) as f64 - want).abs() <= 2.0, "angle {a}");
        }
    }

    #[test]
    fn isqrt_exact() {
        for n in [0u64, 1, 2, 3, 4, 15, 16, 17, 1 << 40, (1 << 40) - 1, u64::MAX >> 2] {
            let r = isqrt(n);
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "{n}");
        }
    }

    #[test]
    fn rotation_composes() {
        let mut t = Trig::ZERO;
        t.init();
        let m = Mat::rot_y(&t, 1024); // quarter turn: (0,0,1) -> (1,0,0)
        let v = m.apply([0, 0, 65536]);
        assert!((v[0] - 65536).abs() < 8 && v[1] == 0 && v[2].abs() < 8);
        let id = m.mul(&Mat::rot_y(&t, -1024));
        assert!((id.r[0][0] - ONE).abs() < 4 && id.r[0][2].abs() < 4);
        let back = m.apply_t(m.apply([65536, 0, 0]));
        assert!((back[0] - 65536).abs() < 16);
    }
}
