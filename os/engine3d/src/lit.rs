//! Textures and light for each pixel, made for a core without FPU and with 8 KiB of data cache.
//!
//! Two kinds of surface:
//! - **relief** (`strip`, `relief`): floors and walls. A texel holds a colour and the slope of the stone there; the light of the corners is
//!   bent by that slope at every pixel, so the relief turns with a lamp that moves. Colours go through a `Tones` table, one row a level of light.
//! - **solid** (`solid`, `cast`): rounded models with a normal at each corner, a detail texture and a `Ramp` for each of their four colours.
//!
//! `strip` takes the order of drawing on itself (far to near); solids use the depth buffer. `glow` and `flare` add light to the picture.
use crate::math::{isqrt, Mat};
use crate::{Engine, NEAR};
use sc_sdk::rgb;

// ---- light and colours

/// Levels of light in `Tones`: 0..64, then room for what the relief adds and takes. 48 is the full light of a lamp, above it it blinds.
pub const LEVELS: usize = 128;
/// Colours of one relief texture.
pub const COLOURS: usize = 32;
/// Unit of light in relief: 1024 = one level.
pub const LEVEL: i32 = 1024;

/// What each colour of a texture looks like at each level of light.
pub struct Tones(pub [u16; LEVELS * COLOURS]);

/// How light changes a colour, all in 1/256: `cold` is added to the shade, `warm` multiplies the full light.
#[derive(Clone, Copy)]
pub struct Mood {
    pub cold: [i32; 3],
    pub warm: [i32; 3],
}

/// `level` of 48 = full; the shade is bluish, the light has the colour of the lamp, more than full goes to white.
fn toned(c: [u8; 3], level: i32, m: &Mood) -> u16 {
    let t = level.min(48) * 256 / 48;
    let over = (level - 48).max(0) * 6;
    let one = |i: usize| {
        let k = (m.cold[i] * t.min(64) / 64 * (256 - t) + m.warm[i] * t) >> 8;
        let v = (c[i] as i32 * k) >> 8;
        (v + (((270 - v).max(0) * over) >> 8)).clamp(0, 255) as u8
    };
    rgb(one(0), one(1), one(2))
}

impl Tones {
    /// The last `glowing` colours shine by themselves.
    pub fn fill(&mut self, colours: &[[u8; 3]; COLOURS], glowing: usize, m: &Mood) {
        for (level, row) in self.0.chunks_exact_mut(COLOURS).enumerate() {
            let level = match level as i32 { l @ 0..64 => l, l @ 64..96 => l.min(63), _ => 0 };
            for (i, (o, c)) in row.iter_mut().zip(colours).enumerate() {
                *o = if i >= COLOURS - glowing { rgb(c[0], c[1], c[2]) } else { toned(*c, level, m) };
            }
        }
    }
}

/// One colour at 128 levels of light; the rest of the table keeps indexes that run over in it.
#[derive(Clone, Copy)]
pub struct Ramp(pub [u16; 256]);
impl Ramp {
    pub const ZERO: Ramp = Ramp([0; 256]);
    pub fn fill(&mut self, c: [u8; 3], m: &Mood) {
        for (i, o) in self.0.iter_mut().enumerate() {
            let l = match i as i32 { l @ 0..128 => l, l @ 128..192 => l.min(127), _ => 0 };
            *o = if l & 1 == 0 || l >= 126 { toned(c, l / 2, m) } else { between(toned(c, l / 2, m), toned(c, l / 2 + 1, m)) };
        }
    }
}
impl Ramp {
    /// For `glow` and `flare`: from nothing through `dark` and `middle` to `bright`.
    pub fn shine(&mut self, dark: [u8; 3], middle: [u8; 3], bright: [u8; 3]) {
        for (i, o) in self.0.iter_mut().enumerate() {
            let i = i as i32 & 127;
            let (a, b, t) = if i < 40 { ([0; 3], dark, i * 256 / 40) } else if i < 90 { (dark, middle, (i - 40) * 256 / 50) } else { (middle, bright, (i - 90) * 256 / 38) };
            let one = |k: usize| (a[k] as i32 + ((b[k] as i32 - a[k] as i32) * t >> 8)) as u8;
            *o = rgb(one(0), one(1), one(2));
        }
    }
}
fn between(a: u16, b: u16) -> u16 {
    (a & b) + (((a ^ b) & 0xf7de) >> 1)
}

/// `a + b`, each colour stops at its most.
#[inline(always)]
fn add(a: u32, b: u32) -> u32 {
    let low = (a ^ b) & 0x0821;
    let sum = a + b - low;
    let carry = sum & 0x1_0820;
    (sum - carry) | (carry - (carry >> 5))
}

// ---- textures and models

/// Texel: bits 1..6 colour, 6..11 slope along u, 11..16 slope along v (signed; bit 0 is free). Sides are powers of two, u at most 128.
#[derive(Clone, Copy)]
pub struct Relief<'a> {
    pub px: &'a [u16],
    pub wide: u32,
    pub high: u32,
}

/// 64x64 of what a surface adds to its light, in levels of a `Ramp`.
pub type Detail = [i8; 4096];

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Vert {
    /// 4096 = 1 unit
    pub p: [i16; 3],
    /// 127 = 1
    pub n: [i8; 3],
    pub uv: [u8; 2],
}
/// A closed model. Corners of a triangle go so that `(b - a) x (c - a)` points outwards.
pub struct Solid {
    pub verts: &'static [Vert],
    pub tris: &'static [[u16; 3]],
    /// Where the triangles of the colours 1, 2 and 3 begin.
    pub slots: [u16; 3],
    /// Around the origin, Q16.
    pub rad: i32,
}

/// Light on a solid: from where (world, Q16) and how much, in levels of a `Ramp` (96 = full).
#[derive(Clone, Copy, Default)]
pub struct Lamp {
    pub at: [i32; 3],
    pub power: i32,
}

/// How a solid is to look.
pub struct Paint<'a> {
    pub ramps: [&'a Ramp; 4],
    pub detail: &'a Detail,
    /// Light from everywhere, levels of a `Ramp`.
    pub ambient: i32,
    pub lamps: [Lamp; 2],
    /// Light along the edge of the figure, levels.
    pub rim: i32,
    /// Highlight, levels.
    pub gloss: i32,
    /// Half transparent.
    pub ghost: bool,
}

/// The light at a point of a relief surface: `l` straight on it, `u` and `v` along the texture (all in `LEVEL`s; `u`, `v` for one step of slope).
#[derive(Clone, Copy, Default)]
pub struct Lum {
    pub l: i32,
    pub u: i32,
    pub v: i32,
}

/// One long edge of a strip: height, depth and row of the texture (Q16 texels), the light at each column.
pub struct Edge<'a> {
    pub y: i32,
    pub z: i32,
    pub v: i32,
    pub light: &'a [Lum],
}

/// Corner of a relief triangle in the world.
#[derive(Clone, Copy, Default)]
pub struct Corner {
    pub p: [i32; 3],
    pub u: i32,
    pub v: i32,
    pub light: Lum,
}

/// Most columns of a strip.
pub const COLUMNS: usize = 48;
/// Most corners of a solid.
pub const MOST: usize = 600;

/// Corner on the screen: x, y in 1/16 pixel; `d` like `raster::Pt`; u, v in 1/256 texel; light in 1/256 level.
#[derive(Clone, Copy, Default)]
pub struct Spot {
    x: i32,
    y: i32,
    d: i32,
    u: i32,
    v: i32,
    l: i32,
}

impl Spot {
    const NONE: Spot = Spot { x: 0, y: 0, d: 0, u: 0, v: 0, l: 0 };
}

/// Work space of one draw.
pub struct Desk {
    spots: [Spot; MOST],
}
impl Desk {
    pub const ZERO: Desk = Desk { spots: [Spot::NONE; MOST] };
}

/// What the triangle filler does with a pixel.
mod mode {
    /// Lit texture, tests and writes depth.
    pub const SOLID: u8 = 0;
    /// The same, mixed half with what is there.
    pub const GHOST: u8 = 1;
    /// Darkens what is there, once: a pixel with no depth yet gets the least depth there is.
    pub const SHADOW: u8 = 2;
    /// Relief; writes depth without asking.
    pub const RELIEF: u8 = 3;
    /// Adds light; tests depth.
    pub const GLOW: u8 = 4;
}

/// What a filler reads: only the parts its mode needs are set.
struct Ink<'a> {
    detail: &'a [i8],
    ramp: &'a [u16],
    relief: Relief<'a>,
    /// Light along u and v, packed: low and high half.
    along: i32,
}
const NO_RELIEF: Relief = Relief { px: &[], wide: 0, high: 0 };

impl Engine {
    /// Levels are clamped to what `Tones` can hold together with the relief.
    fn row_light(a: &Lum) -> [i32; 3] {
        [a.l.clamp(0, 63 * LEVEL), a.u.clamp(-1100, 1100), a.v.clamp(-1100, 1100)]
    }

    /// A strip of squares from the edge `far` to the edge `near`: floor, top or front of a wall. The camera must not be turned (yaw 0), then each
    /// row of pixels has one depth and one row of the texture, and nothing is to be divided inside. `x` is the first column, `step` the way
    /// to the next one, `texels` its length on the texture; bit n of `mask`: draw the square between the columns n and n + 1.
    /// `far` must be above `near` on the screen. Nothing is tested: draw from far to near. `solid`: write the depth.
    #[allow(clippy::too_many_arguments)]
    pub fn strip(&mut self, x: i32, step: i32, texels: i32, first_texel: i32, far: &Edge, near: &Edge, mask: u64, tex: &Relief, tones: &Tones, solid: bool) {
        let columns = far.light.len().min(near.light.len()).min(COLUMNS);
        if columns < 2 || mask == 0 || tex.wide != 7 {
            return;
        }
        let (a, b) = (self.view.apply([x, far.y, far.z]), self.view.apply([x, near.y, near.z]));
        if a[2] < NEAR || b[2] < NEAR {
            return;
        }
        let f = self.focal as i64;
        // x and the width of a column on the screen, Q16, and 1/z: all of them go evenly from row to row
        let edge = |p: [i32; 3]| {
            let inv = (1i64 << 40) / p[2] as i64;
            let to = |v: i32| (v as i64 * inv >> 24) * f;
            (((self.w as i64 / 2) << 16) + to(p[0]), to(step), ((self.h as i64 / 2) << 16) - to(p[1]), inv << 2)
        };
        let (ta, tb) = (edge(a), edge(b));
        let high = tb.2 - ta.2;
        if high < 256 || ta.2 >= (self.h as i64) << 16 || tb.2 <= 0 {
            return;
        }
        let (r0, r1) = (((ta.2 + 0x7fff) >> 16).max(0) as usize, ((tb.2 + 0x7fff) >> 16).min(self.h as i64) as usize);
        if r0 >= r1 {
            return;
        }
        let per_row = |from: i64, to: i64| (to - from) * 65536 / high;
        let begin = ((r0 as i64) << 16) + 0x8000 - ta.2;
        let (dx, dw, dd) = (per_row(ta.0, tb.0), per_row(ta.1, tb.1), per_row(ta.3, tb.3));
        let (mut xa, mut wd, mut d) = (ta.0 + (dx * begin >> 16), ta.1 + (dw * begin >> 16), ta.3 + (dd * begin >> 16));
        let mut now = [[0i32; 3]; COLUMNS];
        let mut by = [[0i32; 3]; COLUMNS];
        // light in 1/16 of its unit, so that small steps are not lost
        let part = ((1i64 << 32) / high) as i32; // of the way in a row, Q16
        for c in 0..columns {
            let (p, q) = (Self::row_light(&far.light[c]), Self::row_light(&near.light[c]));
            for i in 0..3 {
                by[c][i] = (((q[i] - p[i]) as i64 * part as i64) >> 12) as i32;
                now[c][i] = (p[i] << 4) + ((by[c][i] as i64 * begin) >> 16) as i32;
            }
        }
        // 1/z in 14 bits or so: the way over the strip, right in perspective
        let shift = (64 - ta.3.max(tb.3).leading_zeros()).saturating_sub(14);
        let near_d = (tb.3 >> shift) as u32;
        let mut t = (begin << 12) / high; // Q12
        let (mut fine, further) = (((begin << 24) / high) as u32, ((1i64 << 40) / high) as u32); // Q24
        for r in r0..r1 {
            let depth = ((d >> shift) as u32).max(1);
            let way = ((t.clamp(0, 4096) as u32 * near_d) << 4) / depth; // Q16
            let v = far.v + (((near.v - far.v) as i64 * way as i64) >> 16) as i32;
            let row = ((v >> 16) as usize & ((1 << tex.high) - 1)) << 7;
            let texture: &[u16; 128] = tex.px[row..row + 128].try_into().unwrap();
            let w = (wd as u32).max(1 << 12);
            let inv = (inverse(w >> 4) << 1) as i32; // 1/w, Q20
            // of the texture, a turn of 128 texels = 2^32
            let du = (texels as i64 * ((inv as i64) << 5)) as i32;
            let base = r * self.w;
            // SAFETY: `r < h`, so this row lies inside the picture; `x0..x1` is cut to `0..w` below.
            let (fr, zr) = unsafe { (self.fb.as_mut_ptr().add(base), self.z.as_mut_ptr().add(base)) };
            let depth = (d >> 12) as u16;
            let mut left = mask & ((1u64 << (columns - 1)) - 1);
            while left != 0 {
                let c = left.trailing_zeros() as usize;
                left &= left - 1;
                let xl = xa + wd * c as i64;
                let x0 = ((xl + 0x7fff) >> 16).max(0) as i32;
                let x1 = ((xl + wd + 0x7fff) >> 16).min(self.w as i64) as i32;
                if x0 >= x1 {
                    if xl >> 16 >= self.w as i64 { break } else { continue }
                }
                let into = (((x0 as i64) << 16) + 0x8000 - xl) as i32; // Q16 pixels past the column
                let (p, q) = (&now[c], &now[c + 1]);
                let slope = |i: usize| (((q[i] - p[i]) as i64 * inv as i64) >> 20) as i32; // per pixel, in 1/16
                let s = [slope(0), slope(1), slope(2)];
                let at = |i: usize| (p[i] + ((s[i] as i64 * into as i64) >> 16) as i32) >> 4;
                let u = (((first_texel + texels * c as i32) as u32) << 25).wrapping_add(((du as i64 * into as i64) >> 16) as u32);
                let along = pack(at(1), at(2));
                let turn = pack(s[1] >> 4, s[2] >> 4);
                // SAFETY: as above.
                unsafe {
                    let n = (x1 - x0) as usize;
                    if solid {
                        core::slice::from_raw_parts_mut(zr.add(x0 as usize), n).fill(depth);
                    }
                    span(fr.add(x0 as usize), n, texture, tones, u, du as u32, at(0) << 4, s[0], along, turn);
                }
            }
            xa += dx;
            wd += dw;
            d += dd;
            fine = fine.wrapping_add(further);
            t = (fine >> 12) as i64;
            for c in now[..columns].iter_mut().zip(&by) {
                c.0[0] += c.1[0];
                c.0[1] += c.1[1];
                c.0[2] += c.1[2];
            }
        }
    }

    /// Two triangles for the square a-b-c-d of a relief surface that does not lie along the rows of the screen. Not tested, but writes its depth.
    pub fn relief(&mut self, c: &[Corner; 4], tex: &Relief, tones: &Tones) {
        let mut s = [Spot::NONE; 4];
        for (s, c) in s.iter_mut().zip(c) {
            let v = self.view.apply(c.p);
            if v[2] < NEAR {
                return;
            }
            *s = self.spot(v);
            (s.u, s.v, s.l) = (c.u >> 8, c.v >> 8, c.light.l.clamp(0, 63 * LEVEL) >> 2);
        }
        let mean = |f: fn(&Lum) -> i32| (c.iter().map(|c| f(&c.light)).sum::<i32>() / 4).clamp(-1100, 1100);
        let ink = Ink { detail: &[], ramp: &tones.0, relief: *tex, along: pack(mean(|l| l.u), mean(|l| l.v)) };
        for t in [[0, 1, 2], [0, 2, 3]] {
            let p = t.map(|i| s[i]);
            let p = if area(&p) > 0 { p } else { [p[0], p[2], p[1]] };
            self.drawn += self.fill::<{ mode::RELIEF }>(&p, &ink) as u32;
        }
    }

    #[inline(always)]
    fn spot(&self, v: [i32; 3]) -> Spot {
        let r = inverse(v[2] as u32 >> 3); // 2^34 / z
        let k = r as i64 * self.focal as i64;
        let lim = 900 << 4; // so that an area fits into 32 bits
        Spot {
            x: ((self.w as i32) << 3) + ((v[0] as i64 * k) >> 30).clamp(-lim, lim) as i32,
            y: ((self.h as i32) << 3) - ((v[1] as i64 * k) >> 30).clamp(-lim, lim) as i32,
            d: (r << 8) as i32,
            ..Spot::NONE
        }
    }

    /// Is a ball of the world on the screen?
    fn sees(&self, c: [i32; 3], rad: i32) -> bool {
        let half = |side: i32, at: i32| (at.abs() as i64 - rad as i64 * 5 / 4) * self.focal as i64 <= c[2] as i64 * (side as i64 / 2);
        c[2] - rad > NEAR && half(self.w as i32, c[0]) && half(self.h as i32, c[1])
    }

    /// Draw a solid. `m` may be stretched; its light is then only about right.
    pub fn solid(&mut self, s: &Solid, m: &Mat, p: &Paint) {
        if s.verts.len() > MOST || !self.sees(self.view.apply(m.t), s.rad) {
            return;
        }
        let vm = self.view.mul(m);
        // the lamps and the eye as the model sees them, scaled so that a full hit gives the light in 1/256 levels after >> 7
        let mut lamps = [[0i32; 3]; 2];
        for (o, l) in lamps.iter_mut().zip(&p.lamps) {
            if l.power > 0 {
                // `m` may be stretched: so its length is set right after the turn
                *o = unit(m.apply_t(unit([0, 1, 2].map(|i| l.at[i] - m.t[i])))).map(|c| c * l.power >> 6);
            }
        }
        let eye = unit([0, 1, 2].map(|i| self.cam[i] - m.t[i]));
        let lamp = unit([0, 1, 2].map(|i| p.lamps[0].at[i] - m.t[i]));
        let half = unit(m.apply_t([0, 1, 2].map(|i| eye[i] + lamp[i]))).map(|c| c >> 7);
        let eye = unit(m.apply_t(eye)).map(|c| c >> 7);
        let gloss = if p.lamps[0].power > 0 { p.gloss } else { 0 };
        for (v, i) in s.verts.iter().zip(0..MOST) {
            let q = turned(&vm, v.p);
            let mut o = self.spot(q);
            let n = v.n.map(|c| c as i32);
            let dot = |l: &[i32; 3]| n[0] * l[0] + n[1] * l[1] + n[2] * l[2];
            let mut l = (p.ambient << 8) + (dot(&lamps[0]).max(0) >> 7) + (dot(&lamps[1]).max(0) >> 7);
            if p.rim > 0 {
                let e = 127 - (dot(&eye) >> 7).clamp(0, 127);
                l += (e * e * e >> 13) * p.rim;
            }
            if gloss > 0 {
                let e = (dot(&half) >> 7).clamp(0, 127);
                let e = e * e >> 7;
                let e = e * e >> 7;
                l += (e * e >> 6) * gloss;
            }
            (o.u, o.v, o.l) = ((v.uv[0] as i32) << 8, (v.uv[1] as i32) << 8, l.min(112 << 8));
            self.desk.spots[i] = o;
        }
        let mut from = 0;
        for slot in 0..4 {
            let to = if slot < 3 { s.slots[slot] as usize } else { s.tris.len() };
            let ink = Ink { detail: p.detail, ramp: &p.ramps[slot].0, relief: NO_RELIEF, along: 0 };
            for t in &s.tris[from..to] {
                let p3 = t.map(|i| self.desk.spots[i as usize]);
                if area(&p3) > 0 {
                    self.drawn += if p.ghost { self.fill::<{ mode::GHOST }>(&p3, &ink) } else { self.fill::<{ mode::SOLID }>(&p3, &ink) } as u32;
                }
            }
            from = to;
        }
    }

    /// The shadow of a solid on the ground (y = 0), away from `lamp`. Between the ground and all that stands on it: a pixel is darkened only
    /// once, as long as nothing with a depth is drawn there.
    pub fn cast(&mut self, s: &Solid, m: &Mat, lamp: [i32; 3]) {
        if s.verts.len() > MOST || !self.sees(self.view.apply([m.t[0], 0, m.t[2]]), s.rad * 3) {
            return;
        }
        for (v, i) in s.verts.iter().zip(0..MOST) {
            let q = turned(m, v.p);
            let y = q[1].clamp(0, lamp[1] * 3 / 4);
            let k = (lamp[1] as i64 * 4096 / (lamp[1] - y) as i64) as i32; // Q12
            let on = |i: usize| lamp[i] + (((q[i] - lamp[i]) as i64 * k as i64) >> 12) as i32;
            let q = self.view.apply([on(0), 0, on(2)]);
            if q[2] < NEAR {
                return;
            }
            self.desk.spots[i] = self.spot(q);
        }
        let ink = Ink { detail: &[], ramp: &[], relief: NO_RELIEF, along: 0 };
        for t in s.tris {
            let p3 = t.map(|i| self.desk.spots[i as usize]);
            // the light comes from above, so its near sides are those that the eye above sees too
            if area(&p3) > 0 {
                self.fill::<{ mode::SHADOW }>(&p3, &ink);
            }
        }
    }

    /// Add light: a square a-b-c-d of the world with the texture `detail` (0..127) through `ramp`. `flat` ones lie on the ground: no depth is
    /// asked. A square that goes far into the picture is cut into smaller ones, or its middle would slide towards the eye.
    pub fn glow(&mut self, corners: [[i32; 3]; 4], detail: &Detail, uv: [[i32; 2]; 4], ramp: &Ramp, dim: i32, flat: bool) {
        let z = corners.map(|c| self.view.apply(c)[2]);
        let (near, far) = (*z.iter().min().unwrap(), *z.iter().max().unwrap());
        if far < NEAR {
            return;
        }
        let n = if near < NEAR || far > near / 2 * 3 { 5 } else if far > near / 8 * 9 { 3 } else { 1 };
        let at = |i: i32, j: i32| -> Spot {
            // between the corners, i along a-b, j along a-d
            let part = |a: i32, b: i32, c: i32, d: i32| {
                let (top, low) = (a as i64 * (n - i) as i64 + b as i64 * i as i64, d as i64 * (n - i) as i64 + c as i64 * i as i64);
                ((top * (n - j) as i64 + low * j as i64) / (n * n) as i64) as i32
            };
            let v = self.view.apply([0, 1, 2].map(|k| part(corners[0][k], corners[1][k], corners[2][k], corners[3][k])));
            if v[2] < NEAR {
                return Spot::NONE;
            }
            let to = |k: usize| part(uv[0][k] << 8, uv[1][k] << 8, uv[2][k] << 8, uv[3][k] << 8);
            let s = self.spot(v);
            Spot { u: to(0), v: to(1), l: dim << 8, d: if flat { i32::MAX } else { s.d }, ..s }
        };
        let mut net = [[Spot::NONE; 6]; 6];
        for (j, row) in net[..=n as usize].iter_mut().enumerate() {
            for (i, s) in row[..=n as usize].iter_mut().enumerate() {
                *s = at(i as i32, j as i32);
            }
        }
        for j in 0..n as usize {
            for i in 0..n as usize {
                let s = [net[j][i], net[j][i + 1], net[j + 1][i + 1], net[j + 1][i]];
                if s.iter().all(|s| s.d != 0) {
                    self.add_square(&s, detail, ramp);
                }
            }
        }
    }

    /// Add light around a point of the world, always facing the eye. `size`: half of its width and height, Q16; `up`: how far the middle is
    /// moved up on the screen. `mirror`: the texture from right to left.
    #[allow(clippy::too_many_arguments)]
    pub fn flare(&mut self, at: [i32; 3], size: [i32; 2], up: i32, detail: &Detail, part: [i32; 4], ramp: &Ramp, dim: i32) {
        let v = self.view.apply(at);
        if v[2] < NEAR {
            return;
        }
        let c = self.spot(v);
        let k = c.d as i64 >> 8;
        let px = |w: i32| ((w as i64 * k * self.focal as i64) >> 30) as i32;
        let (w, h, up) = (px(size[0]), px(size[1]), px(up));
        let near = c.d + (c.d >> 5);
        let one = |x: i32, y: i32, u: i32, v: i32| Spot { x: c.x + x, y: c.y - up + y, d: near, u: u << 8, v: v << 8, l: dim << 8 };
        let [u0, v0, u1, v1] = part;
        self.add_square(&[one(-w, -h, u0, v0), one(w, -h, u1, v0), one(w, h, u1, v1), one(-w, h, u0, v1)], detail, ramp);
    }

    fn add_square(&mut self, s: &[Spot; 4], detail: &Detail, ramp: &Ramp) {
        let ink = Ink { detail, ramp: &ramp.0, relief: NO_RELIEF, along: 0 };
        for t in [[0, 1, 2], [0, 2, 3]] {
            let p = t.map(|i| s[i]);
            let p = if area(&p) > 0 { p } else { [p[0], p[2], p[1]] };
            self.fill::<{ mode::GLOW }>(&p, &ink);
        }
    }

    /// Fill a triangle whose `area` is positive. All values go evenly over it: enough for triangles that are small or far.
    fn fill<const MODE: u8>(&mut self, p: &[Spot; 3], ink: &Ink) -> bool {
        let (w, h) = (self.w as i32, self.h as i32);
        let [a, b, c] = p;
        let rows = |y: i32| (y + 7) >> 4; // the first row whose middle is at or below y
        let (top, bottom) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
        if rows(top) >= rows(bottom).min(h) || rows(bottom) <= 0 {
            return false;
        }
        let (lo, hi) = (a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x));
        if rows(lo) >= rows(hi).min(w) || rows(hi) <= 0 {
            return false;
        }
        let (abx, aby, acx, acy) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
        let area = abx * acy - acx * aby;
        // how much of b and of c there is more, a pixel to the right and a pixel down: Q16
        let part = if area < 1 << 16 { inverse(area as u32) } else { 0 };
        let share = |n: i32| -> i32 {
            // n / area * 2^20
            if area < 1 << 16 { ((n as i64 * part as i64) >> 11) as i32 } else { (((n as i64) << 20) / area as i64) as i32 }
        };
        let flat = MODE == mode::SHADOW;
        let (bx, by, cx, cy) = if flat { (0, 0, 0, 0) } else { (share(acy), share(-acx), share(-aby), share(abx)) };
        let slopes = |a: i32, b: i32, c: i32| {
            let (b, c) = ((b - a) as i64, (c - a) as i64);
            (((b * bx as i64 + c * cx as i64) >> 16) as i32, ((b * by as i64 + c * cy as i64) >> 16) as i32)
        };
        let (dx, dy) = if flat { (0, 0) } else { slopes(a.d, b.d, c.d) };
        let (ux, uy) = if flat { (0, 0) } else { slopes(a.u, b.u, c.u) };
        let (vx, vy) = if flat { (0, 0) } else { slopes(a.v, b.v, c.v) };
        let (lx, ly) = if flat { (0, 0) } else { slopes(a.l, b.l, c.l) };
        // edges: a -> b -> c -> a turns with the clock, so an edge that goes down is a right one
        let mut left = [(0i32, 0i32); 2]; // x in Q16 at the middle of the first row, and its step
        let mut right = [(0i32, 0i32); 2];
        let mut spans = [(0i32, 0i32); 4];
        let (mut nl, mut nr) = (0, 0);
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let (r0, r1) = (rows(from.y.min(to.y)), rows(from.y.max(to.y)));
            if r0 >= r1 {
                continue;
            }
            let (hi, lo) = if from.y < to.y { (from, to) } else { (to, from) };
            let (dx, dy) = (lo.x - hi.x, lo.y - hi.y);
            let step = if dy < 1024 { ((dx as i64 * PART[dy as usize] as i64) >> 10) as i32 } else { (dx << 16) / dy };
            let first = r0.max(0);
            let x = (hi.x << 12) + ((step as i64 * ((first << 4) + 8 - hi.y) as i64) >> 4) as i32;
            if from.y < to.y {
                if nr < 2 {
                    right[nr] = (x, step);
                    spans[2 + nr] = (r0, r1);
                    nr += 1;
                }
            } else if nl < 2 {
                left[nl] = (x, step);
                spans[nl] = (r0, r1);
                nl += 1;
            }
        }
        if nl == 0 || nr == 0 {
            return false;
        }
        // of two edges on a side the upper one is first
        if nl == 2 && spans[0].0 > spans[1].0 {
            left.swap(0, 1);
            spans.swap(0, 1);
        }
        if nr == 2 && spans[2].0 > spans[3].0 {
            right.swap(0, 1);
            spans.swap(2, 3);
        }
        let (mut il, mut ir) = (0, 0);
        let (r0, r1) = (rows(top).max(0), rows(bottom).min(h));
        for r in r0..r1 {
            while il + 1 < nl && r >= spans[il].1 {
                il += 1;
            }
            while ir + 1 < nr && r >= spans[2 + ir].1 {
                ir += 1;
            }
            let (xl, xr) = (left[il].0, right[ir].0);
            left[il].0 += left[il].1;
            right[ir].0 += right[ir].1;
            let x0 = ((xl + 0x7fff) >> 16).max(0);
            let x1 = ((xr + 0x7fff) >> 16).min(w);
            if x0 >= x1 {
                continue;
            }
            // from corner a to the middle of the first pixel, 1/16
            let (ox, oy) = ((x0 << 4) + 8 - a.x, (r << 4) + 8 - a.y);
            let at = |a: i32, x: i32, y: i32| a + (((x as i64 * ox as i64) + (y as i64 * oy as i64)) >> 4) as i32;
            let base = (r * w) as usize;
            // SAFETY: `0 <= r < h` and `0 <= x0 < x1 <= w`: the row lies inside both buffers, and they do not overlap.
            unsafe {
                let fb = self.fb.as_mut_ptr().add(base + x0 as usize);
                let z = self.z.as_mut_ptr().add(base + x0 as usize);
                let n = (x1 - x0) as usize;
                let go = Go { d: at(a.d, dx, dy), u: at(a.u, ux, uy), v: at(a.v, vx, vy), l: at(a.l, lx, ly), dx, ux, vx, lx };
                match MODE {
                    mode::SOLID | mode::GHOST => solid_span::<{ mode::GHOST }, MODE>(fb, z, n, go, ink),
                    mode::SHADOW => shadow_span(fb, z, n),
                    mode::RELIEF => relief_span(fb, z, n, go, ink),
                    _ => glow_span(fb, z, n, go, ink),
                }
            }
        }
        true
    }
}

/// First guesses of 2^62 / m for m from 2^31 to 2^32, and 2^26 / n. The core has no division.
static GUESS: [u32; 512] = {
    let mut t = [0; 512];
    let mut i = 0;
    while i < 512 {
        t[i] = ((1u64 << 62) / ((1u64 << 31) + ((i as u64 * 2 + 1) << 21))) as u32;
        i += 1;
    }
    t
};
static PART: [i32; 1024] = {
    let mut t = [0; 1024];
    let mut i = 1;
    while i < 1024 {
        t[i] = (1 << 26) / i as i32;
        i += 1;
    }
    t
};
/// 2^31 / `d`, right to a millionth. `d` > 0.
#[inline(always)]
fn inverse(d: u32) -> u32 {
    let s = d.leading_zeros();
    let m = d << s;
    let g = GUESS[(m >> 22 & 511) as usize];
    let e = ((m as u64 * g as u64) >> 32) as u32; // 2^30 if it were right
    let g = ((g as u64 * ((1u32 << 31) - e) as u64) >> 30) as u32;
    g >> (31 - s)
}

struct Go {
    d: i32,
    u: i32,
    v: i32,
    l: i32,
    dx: i32,
    ux: i32,
    vx: i32,
    lx: i32,
}

#[inline(always)]
fn pack(low: i32, high: i32) -> i32 {
    (low & 0xffff) | (high << 16)
}
#[inline(always)]
fn area(p: &[Spot; 3]) -> i32 {
    (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y)
}
/// Corner of a solid (4096 = 1) through a matrix, to Q16.
#[inline(always)]
fn turned(m: &Mat, p: [i16; 3]) -> [i32; 3] {
    let p = p.map(|c| c as i32);
    let row = |i: usize| ((m.r[i][0] * p[0] + m.r[i][1] * p[1] + m.r[i][2] * p[2]) >> 10) + m.t[i];
    [row(0), row(1), row(2)]
}
/// Length 16384.
pub fn unit(v: [i32; 3]) -> [i32; 3] {
    let s = v.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    if s == 0 {
        return [0; 3];
    }
    // to about 14 bits first: then the root of 32 bits is enough
    let down = 18u32.saturating_sub(s.leading_zeros());
    let v = v.map(|c| c >> down);
    let len = isqrt(v.iter().map(|c| (*c as i64 * *c as i64) as u64).sum()) as i32;
    let k = (1 << 28) / len.max(1);
    v.map(|c| ((c as i64 * k as i64) >> 14) as i32)
}

/// Colour of a relief texel in the light: `l` in 1/16 `LEVEL`.
#[inline(always)]
unsafe fn relief_pixel(t: i32, l: i32, along: i32, tones: *const u16) -> u16 {
    let bump = (t << 21 >> 27) * (along as i16 as i32) + (t >> 11) * (along >> 16);
    let at = (((l >> 4) + bump) >> 5) & (0x7f << 5) | (t >> 1) & 31;
    // SAFETY (caller): `tones` has 128 x 32 entries and the index is masked to that.
    *tones.add(at as usize)
}

/// # Safety
/// `fb` is good for `n` pixels.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn span(fb: *mut u16, n: usize, tex: &[u16; 128], tones: &Tones, mut u: u32, du: u32, mut l: i32, dl: i32, mut along: i32, turn: i32) {
    let tones = tones.0.as_ptr();
    let end = fb.add(n);
    let mut p = fb;
    while p < end {
        // the index has 7 bits, the row 128 texels
        let t = *tex.as_ptr().add((u >> 25) as usize) as i16 as i32;
        *p = relief_pixel(t, l, along, tones);
        p = p.add(1);
        u = u.wrapping_add(du);
        l = l.wrapping_add(dl);
        along = along.wrapping_add(turn);
    }
}

/// # Safety
/// `fb` and `z` are good for `n` pixels.
#[inline(always)]
unsafe fn relief_span(fb: *mut u16, z: *mut u16, n: usize, go: Go, ink: &Ink) {
    let Go { mut d, mut u, mut v, mut l, .. } = go;
    let (wide, high) = ((1i32 << ink.relief.wide) - 1, (1i32 << ink.relief.high) - 1);
    for i in 0..n {
        let at = (((v >> 8) & high) << ink.relief.wide) | ((u >> 8) & wide);
        let t = ink.relief.px[at as usize] as i16 as i32;
        *fb.add(i) = relief_pixel(t, l << 6, ink.along, ink.ramp.as_ptr());
        *z.add(i) = (d >> 12) as u16;
        d = d.wrapping_add(go.dx);
        u = u.wrapping_add(go.ux);
        v = v.wrapping_add(go.vx);
        l = l.wrapping_add(go.lx);
    }
}

/// # Safety
/// `fb` and `z` are good for `n` pixels; `ink` has a detail of 4096 and a ramp of 256.
#[inline(always)]
unsafe fn solid_span<const GHOST: u8, const MODE: u8>(fb: *mut u16, z: *mut u16, n: usize, go: Go, ink: &Ink) {
    let Go { mut d, mut u, mut v, mut l, .. } = go;
    let (detail, ramp) = (ink.detail.as_ptr(), ink.ramp.as_ptr());
    for i in 0..n {
        let depth = d >> 12;
        if depth > *z.add(i) as i32 {
            *z.add(i) = depth as u16;
            let t = *detail.add((((v >> 2) & 0xfc0) | ((u >> 8) & 63)) as usize) as i32;
            let c = *ramp.add((((l >> 8) + t) & 255) as usize);
            *fb.add(i) = if MODE == GHOST { between(*fb.add(i), c) } else { c };
        }
        d = d.wrapping_add(go.dx);
        u = u.wrapping_add(go.ux);
        v = v.wrapping_add(go.vx);
        l = l.wrapping_add(go.lx);
    }
}

/// # Safety
/// `fb` and `z` are good for `n` pixels.
#[inline(always)]
unsafe fn shadow_span(fb: *mut u16, z: *mut u16, n: usize) {
    for i in 0..n {
        if *z.add(i) == 0 {
            *z.add(i) = 1;
            let c = *fb.add(i);
            // three eighths are left
            *fb.add(i) = ((c >> 2) & 0x39e7) + ((c >> 3) & 0x18e3);
        }
    }
}

/// # Safety
/// `fb` and `z` are good for `n` pixels; `ink` has a detail of 4096 and a ramp of 256.
#[inline(always)]
unsafe fn glow_span(fb: *mut u16, z: *mut u16, n: usize, go: Go, ink: &Ink) {
    let Go { mut d, mut u, mut v, l, .. } = go;
    let (detail, ramp) = (ink.detail.as_ptr(), ink.ramp.as_ptr());
    let dim = l >> 8;
    for i in 0..n {
        let t = *detail.add((((v >> 2) & 0xfc0) | ((u >> 8) & 63)) as usize) as i32 + dim;
        if t > 0 && d >> 12 >= *z.add(i) as i32 {
            *fb.add(i) = add(*fb.add(i) as u32, *ramp.add((t & 127) as usize) as u32) as u16;
        }
        d = d.wrapping_add(go.dx);
        u = u.wrapping_add(go.ux);
        v = v.wrapping_add(go.vx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::engine;
    use crate::Camera;

    fn round() -> Detail {
        core::array::from_fn(|i| {
            let (x, y) = ((i % 64) as i32 - 32, (i / 64) as i32 - 32);
            (120 - (x * x + y * y) / 8).max(0) as i8
        })
    }

    #[test]
    fn the_inverse_is_right() {
        for d in (1..70_000u32).chain((70_000..u32::MAX / 2).step_by(999_983)) {
            let (a, b) = (inverse(d) as i64, (1i64 << 31) / d as i64);
            assert!((a - b).abs() <= 1 + b / 500_000, "{d}: {a} {b}");
        }
    }

    #[test]
    fn a_round_light_on_the_ground_is_round() {
        let mut e = engine();
        (e.sky_top, e.sky_horizon) = ([0; 3], [0; 3]);
        e.begin_frame(&Camera { pos: [0, 3 << 16, -(2 << 16)], yaw: 0, pitch: -600 });
        let mut ramp = Ramp::ZERO;
        ramp.shine([80, 80, 80], [160, 160, 160], [250, 250, 250]);
        let r = 1 << 16;
        e.glow([[-r, 0, -r], [r, 0, -r], [r, 0, r], [-r, 0, r]], &round(), [[0, 0], [63, 0], [63, 63], [0, 63]], &ramp, 0, true);
        let lit = |x: usize, y: usize| e.fb[y * e.w + x] != 0;
        let all: Vec<(usize, usize)> = (0..e.h).flat_map(|y| (0..e.w).map(move |x| (x, y))).filter(|p| lit(p.0, p.1)).collect();
        let left = all.iter().filter(|p| p.0 < 120).count() as i32;
        let right = all.len() as i32 - left;
        assert!(all.len() > 1500 && (left - right).abs() < all.len() as i32 / 10, "{left} {right}");
        let (top, bottom) = (all.iter().map(|p| p.1).min().unwrap(), all.iter().map(|p| p.1).max().unwrap());
        for y in [top, bottom] {
            assert!(all.iter().filter(|p| p.1 == y).count() < 40, "it ends in a point, not in a line");
        }
    }
}
