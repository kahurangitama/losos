//! Meshes live in one shared vertex/triangle pool. Build them once at start-up with the `Pool` builders (or by hand with
//! `begin` / `vert` / `tri` / `end`); drawing refers to them by the small `Mesh` handle. Triangles are wound automatically
//! so their stored normal faces away from a point you give (a point inside a solid, or far behind a surface).
use crate::math::{isqrt, Trig, HALF, ONE, TURN};

/// Pool sizes; the feature `big-pool` doubles them for apps with large worlds (it costs 115 KB more RAM).
#[cfg(not(feature = "big-pool"))]
pub const MAXV: usize = 4096;
#[cfg(not(feature = "big-pool"))]
pub const MAXT: usize = 5120;
#[cfg(feature = "big-pool")]
pub const MAXV: usize = 8192;
#[cfg(feature = "big-pool")]
pub const MAXT: usize = 10240;
/// Largest vertex count of one mesh that can be drawn (the per-draw transform buffers are this big).
pub const MAX_MESH_V: usize = 512;

/// Handle to a mesh in the pool, with its bounding sphere (model space, Q16) used to skip it when off screen.
#[derive(Clone, Copy, Default)]
pub struct Mesh {
    pub v0: usize,
    pub nv: usize,
    pub t0: usize,
    pub nt: usize,
    pub cen: [i32; 3],
    pub rad: i32,
}

pub struct Pool {
    pub v: [[i32; 3]; MAXV],
    pub tri: [[u16; 3]; MAXT],
    /// Unit face normal in the model's own space, Q14.
    pub nrm: [[i16; 3]; MAXT],
    /// Palette slot (0..3) of each triangle.
    pub col: [u8; MAXT],
    pub nv: usize,
    pub nt: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Pool {
    pub const ZERO: Pool = Pool { v: [[0; 3]; MAXV], tri: [[0; 3]; MAXT], nrm: [[0; 3]; MAXT], col: [0; MAXT], nv: 0, nt: 0 };

    pub fn begin(&self) -> Mesh {
        Mesh { v0: self.nv, t0: self.nt, ..Mesh::default() }
    }

    /// Close a mesh: counts and bounding sphere.
    pub fn end(&self, m: Mesh) -> Mesh {
        let (nv, nt) = (self.nv - m.v0, self.nt - m.t0);
        let vs = &self.v[m.v0..m.v0 + nv];
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        for v in vs {
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        if nv == 0 {
            return Mesh { nv, nt, ..m };
        }
        let cen = [0, 1, 2].map(|i| ((lo[i] as i64 + hi[i] as i64) / 2) as i32);
        let r2 = vs.iter().map(|v| (0..3).map(|i| (v[i] as i64 - cen[i] as i64).pow(2)).sum::<i64>()).max().unwrap_or(0);
        Mesh { nv, nt, cen, rad: isqrt(r2 as u64) as i32 + 1, ..m }
    }

    pub fn vert(&mut self, x: i32, y: i32, z: i32) -> usize {
        self.v[self.nv] = [x, y, z];
        self.nv += 1;
        self.nv - 1
    }

    /// Add a triangle with palette slot `col`; it is flipped if its normal does not point away from `centre`.
    /// Degenerate triangles are dropped. Indices are pool-global (what `vert` returned).
    pub fn tri(&mut self, a: usize, b: usize, c: usize, col: u8, centre: [i32; 3]) {
        let (pa, pb, pc) = (self.v[a], self.v[b], self.v[c]);
        let e1 = [(pb[0] - pa[0]) as i64 >> 4, (pb[1] - pa[1]) as i64 >> 4, (pb[2] - pa[2]) as i64 >> 4];
        let e2 = [(pc[0] - pa[0]) as i64 >> 4, (pc[1] - pa[1]) as i64 >> 4, (pc[2] - pa[2]) as i64 >> 4];
        let mut n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        while n.iter().any(|c| c.abs() > 1 << 28) {
            n = [n[0] >> 1, n[1] >> 1, n[2] >> 1];
        }
        let len = isqrt((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as u64) as i64;
        if len == 0 || self.nt >= MAXT {
            return;
        }
        let mid = [
            (pa[0] as i64 + pb[0] as i64 + pc[0] as i64) / 3 - centre[0] as i64,
            (pa[1] as i64 + pb[1] as i64 + pc[1] as i64) / 3 - centre[1] as i64,
            (pa[2] as i64 + pb[2] as i64 + pc[2] as i64) / 3 - centre[2] as i64,
        ];
        let flip = n[0] * (mid[0] >> 6) + n[1] * (mid[1] >> 6) + n[2] * (mid[2] >> 6) < 0;
        let (b, c) = if flip { (c, b) } else { (b, c) };
        let s = if flip { -1 } else { 1 };
        let k = self.nt;
        self.tri[k] = [a as u16, b as u16, c as u16];
        self.nrm[k] = [(s * n[0] * ONE as i64 / len) as i16, (s * n[1] * ONE as i64 / len) as i16, (s * n[2] * ONE as i64 / len) as i16];
        self.col[k] = col;
        self.nt += 1;
    }

    /// Two triangles for the quad a-b-c-d (in order around it), facing away from `centre`.
    pub fn quad(&mut self, a: usize, b: usize, c: usize, d: usize, col: u8, centre: [i32; 3]) {
        self.tri(a, b, c, col, centre);
        self.tri(a, c, d, col, centre);
    }

    /// Box with half extents (Q16) centred on the origin. `cols` = palette slot of the faces -z, +z, -y, +y, -x, +x.
    pub fn boxm(&mut self, hx: i32, hy: i32, hz: i32, cols: [u8; 6]) -> Mesh {
        let m = self.begin();
        let mut idx = [0usize; 8];
        for (i, e) in idx.iter_mut().enumerate() {
            *e = self.vert(if i & 1 == 0 { -hx } else { hx }, if i & 2 == 0 { -hy } else { hy }, if i & 4 == 0 { -hz } else { hz });
        }
        const F: [[usize; 4]; 6] = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
        for (f, q) in F.iter().enumerate() {
            self.quad(idx[q[0]], idx[q[1]], idx[q[2]], idx[q[3]], cols[f], [0; 3]);
        }
        self.end(m)
    }

    /// Cube of edge 1 with alternating palette slots on the faces.
    pub fn cube(&mut self) -> Mesh {
        self.boxm(32768, 32768, 32768, [0, 1, 0, 1, 0, 1])
    }

    /// Flat grid of `nx`×`nz` tiles of `tile` (Q16) edge, its corner at (`ox`, `oz`) at height `y`, facing up.
    /// Tiles alternate palette slots 0 and 1 (`slot0` shifts the pattern); `cols` picks the two slots.
    pub fn grid(&mut self, nx: usize, nz: usize, tile: i32, ox: i32, oz: i32, y: i32, cols: [u8; 2], phase: usize) -> Mesh {
        let m = self.begin();
        let base = self.nv;
        for j in 0..=nz {
            for i in 0..=nx {
                self.vert(ox + i as i32 * tile, y, oz + j as i32 * tile);
            }
        }
        let at = |i: usize, j: usize| base + j * (nx + 1) + i;
        let below = [ox, y - (1 << 20), oz];
        for j in 0..nz {
            for i in 0..nx {
                let c = cols[(i + j + phase) & 1];
                self.quad(at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j), c, below);
            }
        }
        self.end(m)
    }

    /// Centred square floor of `n`×`n` tiles.
    pub fn floor(&mut self, n: usize, tile: i32) -> Mesh {
        let half = n as i32 * tile / 2;
        self.grid(n, n, tile, -half, -half, 0, [0, 1], 0)
    }

    /// UV sphere of radius `r` (Q16).
    pub fn sphere(&mut self, tr: &Trig, seg: usize, rings: usize, r: i32) -> Mesh {
        let m = self.begin();
        let base = self.nv;
        for i in 0..=rings {
            let phi = (i as i32 * HALF) / rings as i32;
            let (y, rr) = (mulq(r, tr.cos(phi)), mulq(r, tr.sin(phi)));
            for j in 0..=seg {
                let lon = (j as i32 * TURN) / seg as i32;
                self.vert(mulq(rr, tr.cos(lon)), y, mulq(rr, tr.sin(lon)));
            }
        }
        let at = |i: usize, j: usize| base + i * (seg + 1) + j;
        for i in 0..rings {
            for j in 0..seg {
                let c = ((i + j) & 1) as u8;
                self.tri(at(i, j), at(i + 1, j), at(i, j + 1), c, [0; 3]);
                self.tri(at(i, j + 1), at(i + 1, j), at(i + 1, j + 1), c, [0; 3]);
            }
        }
        self.end(m)
    }

    /// Torus in the xz plane: ring radius `big`, tube radius `small` (Q16).
    pub fn torus(&mut self, tr: &Trig, seg: usize, tube: usize, big: i32, small: i32) -> Mesh {
        let m = self.begin();
        let base = self.nv;
        for i in 0..=seg {
            let u = (i as i32 * TURN) / seg as i32;
            for j in 0..=tube {
                let v = (j as i32 * TURN) / tube as i32;
                let rad = big + mulq(small, tr.cos(v));
                self.vert(mulq(rad, tr.cos(u)), mulq(small, tr.sin(v)), mulq(rad, tr.sin(u)));
            }
        }
        let at = |i: usize, j: usize| base + i * (tube + 1) + j;
        for i in 0..seg {
            let u = (i as i32 * TURN) / seg as i32;
            let ring = [mulq(big, tr.cos(u)), 0, mulq(big, tr.sin(u))];
            for j in 0..tube {
                let c = ((i + j) & 1) as u8;
                self.tri(at(i, j), at(i + 1, j), at(i, j + 1), c, ring);
                self.tri(at(i, j + 1), at(i + 1, j), at(i + 1, j + 1), c, ring);
            }
        }
        self.end(m)
    }

    /// Closed cylinder of radius `r`, length `len` (Q16), with `sides` facets. Along y it stands on the origin
    /// (y = 0..len); along x it is centred on the origin (a wheel: spin it with `Mat::rot_x`).
    /// `cols` = palette slots of the side and of the end caps.
    pub fn cylinder(&mut self, tr: &Trig, axis: Axis, r: i32, len: i32, sides: usize, cols: [u8; 2]) -> Mesh {
        let m = self.begin();
        let (lo, hi) = if axis == Axis::Y { (0, len) } else { (-len / 2, len / 2) };
        let mk = |p: &mut Pool, along: i32, ang: i32| {
            let (a, b) = (mulq(r, tr.cos(ang)), mulq(r, tr.sin(ang)));
            if axis == Axis::Y {
                p.vert(a, along, b)
            } else {
                p.vert(along, a, b)
            }
        };
        let mid = if axis == Axis::Y { [0, len / 2, 0] } else { [0; 3] };
        let mut ring = [[0usize; 2]; 64];
        let n = sides.min(64);
        for i in 0..n {
            let ang = (i as i32 * TURN) / n as i32;
            ring[i] = [mk(self, lo, ang), mk(self, hi, ang)];
        }
        let (c_lo, c_hi) = if axis == Axis::Y { (self.vert(0, lo, 0), self.vert(0, hi, 0)) } else { (self.vert(lo, 0, 0), self.vert(hi, 0, 0)) };
        for i in 0..n {
            let j = (i + 1) % n;
            self.quad(ring[i][0], ring[j][0], ring[j][1], ring[i][1], cols[0], mid);
            self.tri(c_lo, ring[j][0], ring[i][0], cols[1], mid);
            self.tri(c_hi, ring[i][1], ring[j][1], cols[1], mid);
        }
        self.end(m)
    }

    /// Cone standing on the origin: base radius `r`, height `h`. `cols` = side, base.
    pub fn cone(&mut self, tr: &Trig, r: i32, h: i32, sides: usize, cols: [u8; 2]) -> Mesh {
        let m = self.begin();
        let n = sides.min(64);
        let mut ring = [0usize; 64];
        for i in 0..n {
            let ang = (i as i32 * TURN) / n as i32;
            ring[i] = self.vert(mulq(r, tr.cos(ang)), 0, mulq(r, tr.sin(ang)));
        }
        let apex = self.vert(0, h, 0);
        let base_c = self.vert(0, 0, 0);
        let inside = [0, h / 3, 0];
        for i in 0..n {
            let j = (i + 1) % n;
            self.tri(ring[i], ring[j], apex, cols[0], inside);
            self.tri(base_c, ring[j], ring[i], cols[1], inside);
        }
        self.end(m)
    }
}

/// Q16 value times a Q14 factor.
pub fn mulq(a: i32, q14: i32) -> i32 {
    ((a as i64 * q14 as i64) >> 14) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> (Box<Pool>, Trig) {
        let mut tr = Trig::ZERO;
        tr.init();
        (Box::new(Pool::ZERO), tr)
    }

    /// Every triangle's normal must point away from the mesh centre (for convex solids).
    fn all_outward(p: &Pool, m: &Mesh) {
        for k in m.t0..m.t0 + m.nt {
            let t = p.tri[k];
            let c = [0, 1, 2].map(|i| (0..3).map(|a| p.v[t[a] as usize][i] as i64).sum::<i64>() / 3 - m.cen[i] as i64);
            let d: i64 = (0..3).map(|i| c[i] * p.nrm[k][i] as i64).sum();
            assert!(d > 0, "triangle {k} faces inwards");
        }
    }

    #[test]
    fn cube_has_12_outward_triangles() {
        let (mut p, _) = pool();
        let m = p.cube();
        assert_eq!((m.nv, m.nt), (8, 12));
        all_outward(&p, &m);
        for k in m.t0..m.t0 + m.nt {
            let len2: i64 = p.nrm[k].iter().map(|&x| x as i64 * x as i64).sum();
            assert!((len2 - (ONE as i64 * ONE as i64)).abs() < 1 << 20);
        }
        assert!((m.rad - 56756).abs() < 4, "bounding radius {}", m.rad); // half the diagonal
    }

    #[test]
    fn floor_faces_up_and_counts() {
        let (mut p, _) = pool();
        let m = p.floor(16, 98304);
        assert_eq!((m.nv, m.nt), (17 * 17, 512));
        assert!(p.nrm[m.t0..m.t0 + m.nt].iter().all(|n| n[1] > 16000));
    }

    #[test]
    fn box_uses_its_face_slots() {
        let (mut p, _) = pool();
        let m = p.boxm(65536, 16384, 32768, [0, 1, 2, 3, 0, 1]);
        let used: std::collections::BTreeSet<u8> = p.col[m.t0..m.t0 + m.nt].iter().copied().collect();
        assert_eq!(used.len(), 4);
        all_outward(&p, &m);
    }

    #[test]
    fn round_solids_face_outwards() {
        let (mut p, tr) = pool();
        let s = p.sphere(&tr, 16, 10, 65536);
        all_outward(&p, &s);
        let cy = p.cylinder(&tr, Axis::Y, 20000, 80000, 8, [0, 1]);
        assert_eq!(cy.nt, 8 * 4);
        all_outward(&p, &cy);
        let cx = p.cylinder(&tr, Axis::X, 20000, 12000, 10, [0, 1]);
        assert!(cx.cen[0].abs() < 2 && cx.cen[1].abs() < 20000);
        all_outward(&p, &cx);
        let co = p.cone(&tr, 30000, 90000, 8, [0, 1]);
        assert_eq!(co.nt, 16);
        all_outward(&p, &co);
        let to = p.torus(&tr, 16, 10, 65536, 26214);
        assert!(to.nt > 250);
    }

    #[test]
    fn grid_is_placed_at_its_corner() {
        let (mut p, _) = pool();
        let m = p.grid(3, 2, 65536, 100 << 16, -50 << 16, 7, [2, 3], 1);
        assert_eq!(m.nt, 12);
        assert_eq!(p.v[m.v0], [100 << 16, 7, -50 << 16]);
        assert!(p.nrm[m.t0][1] > 16000);
        assert_eq!(p.col[m.t0], 3); // phase 1 flips the first tile
    }
}
