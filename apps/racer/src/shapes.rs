//! Mesh pieces that add to an open mesh (`Pool::begin` .. `Pool::end`), so that one prop or one car body is a single
//! mesh with one bounding sphere: boxes, cylinders, cones, lumpy blobs, lofts through cross sections, flat panels.
use sc_3d::math::{Trig, HALF, TURN};
use sc_3d::mesh::mulq;
use sc_3d::Pool;

pub fn q(x: f32) -> i32 {
    (x * 65536.0) as i32
}

/// Box centred on `c` with half extents `h`; `cols` = slots of the faces -z, +z, -y, +y, -x, +x.
pub fn add_box(p: &mut Pool, c: [i32; 3], h: [i32; 3], cols: [u8; 6]) {
    let mut idx = [0usize; 8];
    for (i, e) in idx.iter_mut().enumerate() {
        let s = |bit: usize, k: usize| if i & bit == 0 { c[k] - h[k] } else { c[k] + h[k] };
        *e = p.vert(s(1, 0), s(2, 1), s(4, 2));
    }
    const F: [[usize; 4]; 6] = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    for (f, qd) in F.iter().enumerate() {
        p.quad(idx[qd[0]], idx[qd[1]], idx[qd[2]], idx[qd[3]], cols[f], c);
    }
}

/// Upright cylinder standing on `base` (radius `r`, height `h`); side slot, top slot. No bottom.
pub fn add_cyl(p: &mut Pool, tr: &Trig, base: [i32; 3], r: i32, h: i32, sides: usize, cols: [u8; 2]) {
    let n = sides.clamp(3, 24);
    let mut ring = [[0usize; 2]; 24];
    for (i, e) in ring.iter_mut().enumerate().take(n) {
        let a = i as i32 * TURN / n as i32;
        let (x, z) = (base[0] + mulq(r, tr.cos(a)), base[2] + mulq(r, tr.sin(a)));
        *e = [p.vert(x, base[1], z), p.vert(x, base[1] + h, z)];
    }
    let top = p.vert(base[0], base[1] + h, base[2]);
    let mid = [base[0], base[1] + h / 2, base[2]];
    for i in 0..n {
        let j = (i + 1) % n;
        p.quad(ring[i][0], ring[j][0], ring[j][1], ring[i][1], cols[0], mid);
        p.tri(top, ring[i][1], ring[j][1], cols[1], mid);
    }
}

/// Wheel: cylinder along x centred on `c`, radius `r`, width `w`; tread slot, hub slot.
pub fn add_wheel(p: &mut Pool, tr: &Trig, c: [i32; 3], r: i32, w: i32, sides: usize, cols: [u8; 2]) {
    let n = sides.clamp(3, 24);
    let mut ring = [[0usize; 2]; 24];
    for (i, e) in ring.iter_mut().enumerate().take(n) {
        let a = i as i32 * TURN / n as i32;
        let (y, z) = (c[1] + mulq(r, tr.cos(a)), c[2] + mulq(r, tr.sin(a)));
        *e = [p.vert(c[0] - w / 2, y, z), p.vert(c[0] + w / 2, y, z)];
    }
    let (l, rr) = (p.vert(c[0] - w / 2, c[1], c[2]), p.vert(c[0] + w / 2, c[1], c[2]));
    for i in 0..n {
        let j = (i + 1) % n;
        p.quad(ring[i][0], ring[j][0], ring[j][1], ring[i][1], cols[0], c);
        p.tri(l, ring[j][0], ring[i][0], cols[1], c);
        p.tri(rr, ring[i][1], ring[j][1], cols[1], c);
    }
}

/// Cone standing on `base`: radius `r`, height `h`; side slot, base slot.
pub fn add_cone(p: &mut Pool, tr: &Trig, base: [i32; 3], r: i32, h: i32, sides: usize, cols: [u8; 2]) {
    let n = sides.clamp(3, 24);
    let mut ring = [0usize; 24];
    for (i, e) in ring.iter_mut().enumerate().take(n) {
        let a = i as i32 * TURN / n as i32 + 77;
        *e = p.vert(base[0] + mulq(r, tr.cos(a)), base[1], base[2] + mulq(r, tr.sin(a)));
    }
    let apex = p.vert(base[0], base[1] + h, base[2]);
    let bc = p.vert(base[0], base[1], base[2]);
    let inside = [base[0], base[1] + h / 3, base[2]];
    for i in 0..n {
        let j = (i + 1) % n;
        p.tri(ring[i], ring[j], apex, cols[0], inside);
        p.tri(bc, ring[j], ring[i], cols[1], inside);
    }
}

/// Lumpy ball (rocks, bushes, tree crowns): `seg` around, `rings` from top to bottom, radius `r` (x/z) and `ry` (y),
/// each vertex pushed out or in by up to `jitter` percent. Faces alternate between `cols`.
#[allow(clippy::too_many_arguments)]
pub fn add_blob(p: &mut Pool, tr: &Trig, c: [i32; 3], r: i32, ry: i32, seg: usize, rings: usize, jitter: i32, seed: &mut u32, cols: [u8; 2]) {
    let (seg, rings) = (seg.clamp(3, 12), rings.clamp(2, 8));
    let mut ids = [[0usize; 13]; 9];
    for i in 0..=rings {
        let phi = i as i32 * HALF / rings as i32;
        for j in 0..seg {
            let lon = j as i32 * TURN / seg as i32 + i as i32 * 170;
            let k = if i == 0 || i == rings { 100 } else { 100 - jitter + (rnd(seed) % (2 * jitter as u32 + 1)) as i32 };
            let rr = mulq(r, tr.sin(phi)) * k / 100;
            let y = mulq(ry, tr.cos(phi)) * k / 100;
            ids[i][j] = p.vert(c[0] + mulq(rr, tr.cos(lon)), c[1] + y, c[2] + mulq(rr, tr.sin(lon)));
        }
    }
    for i in 0..rings {
        for j in 0..seg {
            let jn = (j + 1) % seg;
            let col = cols[(i + j) & 1];
            if i > 0 {
                p.tri(ids[i][j], ids[i + 1][j], ids[i][jn], col, c);
            }
            if i + 1 < rings {
                p.tri(ids[i][jn], ids[i + 1][j], ids[i + 1][jn], col, c);
            }
        }
    }
}

/// One cross section of a loft at `z`: bottom y, top y, half width at the bottom and at the top.
#[derive(Clone, Copy)]
pub struct Sec {
    pub z: f32,
    pub y0: f32,
    pub y1: f32,
    pub w0: f32,
    pub w1: f32,
}

/// A solid through cross sections ordered by z (rear first), symmetric about x = `cx`, with end caps.
/// `slots` = side, bottom, rear cap, front cap; `tops[i]` is the slot of the top between sections i and i+1 (the last
/// entry repeats).
pub fn add_loft(p: &mut Pool, secs: &[Sec], cx: f32, slots: [u8; 4], tops: &[u8]) {
    let [side, bottom, rear, front] = slots;
    let mut ids = [[0usize; 4]; 12];
    let n = secs.len().min(12);
    let (mut zmin, mut zmax, mut ymin, mut ymax) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (i, s) in secs.iter().enumerate().take(n) {
        ids[i] = [
            p.vert(q(cx - s.w0), q(s.y0), q(s.z)),
            p.vert(q(cx + s.w0), q(s.y0), q(s.z)),
            p.vert(q(cx + s.w1), q(s.y1), q(s.z)),
            p.vert(q(cx - s.w1), q(s.y1), q(s.z)),
        ];
        zmin = zmin.min(s.z);
        zmax = zmax.max(s.z);
        ymin = ymin.min(s.y0);
        ymax = ymax.max(s.y1);
    }
    let c = [q(cx), q((ymin + ymax) / 2.0), q((zmin + zmax) / 2.0)];
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (ids[i], ids[i + 1]);
        let t = tops[i.min(tops.len() - 1)];
        p.quad(a[0], b[0], b[3], a[3], side, c);
        p.quad(a[1], b[1], b[2], a[2], side, c);
        p.quad(a[3], b[3], b[2], a[2], t, c);
        p.quad(a[0], b[0], b[1], a[1], bottom, c);
    }
    let (r, f) = (ids[0], ids[n - 1]);
    p.quad(r[0], r[1], r[2], r[3], rear, c);
    p.quad(f[0], f[1], f[2], f[3], front, c);
}

/// Flat rectangle facing +z (towards the viewer standing at +z) centred on `c`, half sizes `hx`, `hy`.
pub fn add_panel(p: &mut Pool, c: [i32; 3], hx: i32, hy: i32, slot: u8, facing_z: i32) {
    let a = p.vert(c[0] - hx, c[1] - hy, c[2]);
    let b = p.vert(c[0] + hx, c[1] - hy, c[2]);
    let cc = p.vert(c[0] + hx, c[1] + hy, c[2]);
    let d = p.vert(c[0] - hx, c[1] + hy, c[2]);
    p.quad(a, b, cc, d, slot, [c[0], c[1], c[2] - facing_z.signum() * (1 << 20)]);
}

/// Flat rectangle facing +x or -x (`facing_x` sign) centred on `c`, half sizes along z and y.
pub fn add_panel_x(p: &mut Pool, c: [i32; 3], hz: i32, hy: i32, slot: u8, facing_x: i32) {
    let a = p.vert(c[0], c[1] - hy, c[2] - hz);
    let b = p.vert(c[0], c[1] - hy, c[2] + hz);
    let cc = p.vert(c[0], c[1] + hy, c[2] + hz);
    let d = p.vert(c[0], c[1] + hy, c[2] - hz);
    p.quad(a, b, cc, d, slot, [c[0] - facing_x.signum() * (1 << 20), c[1], c[2]]);
}

/// Flat quad lying on y = `y`, facing up, half extents `hx`, `hz`.
pub fn add_flat(p: &mut Pool, c: [i32; 3], hx: i32, hz: i32, slot: u8) {
    let a = p.vert(c[0] - hx, c[1], c[2] - hz);
    let b = p.vert(c[0] + hx, c[1], c[2] - hz);
    let cc = p.vert(c[0] + hx, c[1], c[2] + hz);
    let d = p.vert(c[0] - hx, c[1], c[2] + hz);
    p.quad(a, b, cc, d, slot, [c[0], c[1] - (1 << 20), c[2]]);
}

/// Small xorshift random numbers for building the world (the same seed always builds the same world).
pub fn rnd(s: &mut u32) -> u32 {
    let mut x = *s | 1;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *s = x;
    x
}
