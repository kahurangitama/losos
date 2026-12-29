//! Textures and light for each pixel, made for a core without FPU and with 8 KiB of data cache.
//!
//! Two kinds of surface:
//! - **relief** (`strip`, `relief`, `surface`): floors and walls. A texel holds a colour and the slope of the stone there; the light of the corners is
//!   bent by that slope at every pixel, so the relief turns with a lamp that moves. Colours go through a `Tones` table, one row a level of light.
//! - **solid** (`solid`, `cast`): rounded models with a normal at each corner, a detail texture and a `Ramp` for each of their four colours.
//!
//! `strip` and `relief` are the fast ones: the caller draws from far to near, and `strip` wants a camera that is not turned. `surface` is for any
//! camera and any order: right in perspective, cut at the edges of the view, with the depth buffer. Solids use the depth buffer too.
//! `glow` and `flare` add light to the picture.
use crate::math::{isqrt, Mat};
use crate::raster::Divisor;
use crate::span::{self, Run};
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
/// A closed model. Corners of a triangle go so that `(b - a) x (c - a)` points outwards. Corners at the same place are best one after the
/// other: the place is worked out only for the first of them.
pub struct Solid {
    pub verts: &'static [Vert],
    pub tris: &'static [[u16; 3]],
    /// Where the triangles of the colours 1, 2 and 3 begin.
    pub slots: [u16; 3],
    /// Around the origin, Q16.
    pub rad: i32,
    /// The same with fewer triangles, taken as soon as its `off` is hardly seen (`SEEN`). It may have a simpler one in turn.
    pub less: Option<&'static Solid>,
    /// How far the surface of this one is from that of the full model, Q16. 0 for the full model.
    pub off: i32,
}
/// So many pixels of the picture a simpler solid may be off, in 1/256.
const SEEN: i64 = 300;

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

/// A corner before the eye, for the cutting. `w` is the v of the texture.
#[derive(Clone, Copy, Default)]
struct Point {
    v: [i32; 3],
    u: i32,
    w: i32,
    l: i32,
}
/// How far from the edge a corner may be on the screen, 1/16 pixel.
const LIMIT: i32 = 900 << 4;

/// Up to this width and height a triangle of a model is a tiny one, 1/16 pixel. The sides of one must fit into 16 bits: 2 * TINY^2 < 32768.
const TINY: i32 = 6 << 4;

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
/// `Spot::l` of a corner that no light was worked out for.
const DARK: i32 = i32::MIN;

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
    /// Relief that tests depth, right in perspective.
    pub const FACE: u8 = 5;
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
            (((self.w as i64 / 2) << 16) + to(p[0]), to(step), ((self.h as i64 / 2) << 16) - (p[1] as i64 * inv >> 24) * self.tall as i64, inv << 2)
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
                    let to = fr.add(x0 as usize);
                    span::floor(&Run { at: to, end: to.add(n), d: 0, dd: 0, uv: u, duv: du as u32, l: at(0) << 4, dl: s[0], tex: texture.as_ptr().cast(), tones: tones.0.as_ptr(), along, turn });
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
    /// `tex` is 128 wide.
    pub fn relief(&mut self, c: &[Corner; 4], tex: &Relief, tones: &Tones) {
        if tex.wide != 7 || !(5..=7).contains(&tex.high) {
            return;
        }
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

    /// A flat square a-b-c-d with a relief texture for any camera, in any order, right in perspective; seen from the side where a-b-c-d turns with
    /// the clock. Costs more than `strip` and `relief`. `tex` is 128 wide. u and v of the corners at most 350 texels from each other.
    pub fn surface(&mut self, c: &[Corner; 4], tex: &Relief, tones: &Tones) {
        self.surface_biased(c, tex, tones, 0);
    }

    /// `surface` whose depth is drawn a little nearer, by 1/2^`bias` (0: not at all), so that it wins against a surface it lies on: a
    /// road on the land. The picture is the same.
    pub fn surface_biased(&mut self, c: &[Corner; 4], tex: &Relief, tones: &Tones, bias: u32) {
        if tex.wide != 7 || !(5..=7).contains(&tex.high) {
            return;
        }
        let v = c.map(|c| self.view.apply(c.p));
        // the sides of the view, and which way it looks
        let out = |f: &dyn Fn(&[i32; 3]) -> bool| v.iter().all(f);
        let beside = |i: usize, side: usize, focal: i32, sign: i64| out(&|p| sign * p[i] as i64 * focal as i64 > p[2].max(0) as i64 * (side as i64 / 2));
        if out(&|p| p[2] < NEAR) || [1, -1].iter().any(|&s| beside(0, self.w, self.focal, s) || beside(1, self.h, self.tall, s)) {
            return;
        }
        let [a, b, d] = [v[0], v[1], v[3]].map(|p| p.map(|c| c as i64 >> 4));
        let (e, f) = ([0, 1, 2].map(|i| b[i] - a[i]), [0, 1, 2].map(|i| d[i] - a[i]));
        let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]].map(|c| c >> 16);
        if n[0] * a[0] + n[1] * a[1] + n[2] * a[2] >= 0 {
            return;
        }
        // whole textures off, so that the numbers stay small
        let off = |t: i32| (t >> 23) << 23;
        let (u0, v0) = (off(c.iter().map(|c| c.u).min().unwrap()), off(c.iter().map(|c| c.v).min().unwrap()));
        let points: [Point; 4] = core::array::from_fn(|i| Point { v: v[i], u: (c[i].u - u0) >> 12, w: (c[i].v - v0) >> 12, l: c[i].light.l.clamp(0, 63 * LEVEL) >> 2 });
        let mean = |f: fn(&Lum) -> i32| (c.iter().map(|c| f(&c.light)).sum::<i32>() / 4).clamp(-1100, 1100);
        let ink = Ink { detail: &[], ramp: &tones.0, relief: *tex, along: pack(mean(|l| l.u), mean(|l| l.v)) };
        self.pieces(&points, |e, p| {
            // u/z and v/z go evenly over the screen; 1/16 texel
            let p = p.map(|s| {
                let d = if bias > 0 { s.d + (s.d >> bias) } else { s.d };
                Spot { u: s.u * (d >> 9), v: s.v * (d >> 9), d, ..s }
            });
            e.drawn += e.fill::<{ mode::FACE }>(&if area(&p) > 0 { p } else { [p[0], p[2], p[1]] }, &ink) as u32;
        });
    }

    /// Cut a flat piece at the near plane, and at the sides where it goes far beyond the screen; `f` gets the triangles of what is left.
    fn pieces(&mut self, c: &[Point], mut f: impl FnMut(&mut Self, &[Spot; 3])) {
        const MOST_CORNERS: usize = 9;
        let mut now = [Point::default(); MOST_CORNERS];
        let mut n = c.len();
        now[..n].copy_from_slice(c);
        for side in 0..5 {
            // how far inside, Q16 units
            let inside = |p: &Point| match side {
                0 => p.v[2] - NEAR,
                // four times as wide as far: on every size less than `LIMIT`
                1 => p.v[2] * 4 - p.v[0],
                2 => p.v[2] * 4 + p.v[0],
                3 => p.v[2] * 4 - p.v[1],
                _ => p.v[2] * 4 + p.v[1],
            };
            if now[..n].iter().all(|p| inside(p) >= 0) {
                continue;
            }
            let (from, k) = (now, n);
            n = 0;
            for i in 0..k {
                let (a, b) = (from[i], from[(i + 1) % k]);
                let (da, db) = (inside(&a), inside(&b));
                if da >= 0 && n < MOST_CORNERS {
                    now[n] = a;
                    n += 1;
                }
                if (da >= 0) != (db >= 0) && n < MOST_CORNERS {
                    let t = ((da as i64) << 16) / (da as i64 - db as i64);
                    let mid = |a: i32, b: i32| a + (((b as i64 - a as i64) * t) >> 16) as i32;
                    now[n] = Point { v: [0, 1, 2].map(|i| mid(a.v[i], b.v[i])), u: mid(a.u, b.u), w: mid(a.w, b.w), l: mid(a.l, b.l) };
                    if side == 0 {
                        now[n].v[2] = NEAR;
                    }
                    n += 1;
                }
            }
        }
        if n < 3 {
            return;
        }
        let mut s = [Spot::NONE; MOST_CORNERS];
        for (s, p) in s.iter_mut().zip(&now[..n]) {
            *s = Spot { u: p.u, v: p.w, l: p.l, ..self.spot(p.v) };
        }
        for i in 1..n - 1 {
            f(self, &[s[0], s[i], s[i + 1]]);
        }
    }

    /// Is a ball of the world behind what is drawn already? It asks every fourth pixel, so a thing seen only through a finer gap counts as
    /// hidden. For models of many corners, after the walls or the nearer models.
    pub fn hidden(&self, at: [i32; 3], rad: i32) -> bool {
        let c = self.view.apply(at);
        let z = c[2] - rad;
        if z < NEAR {
            return false;
        }
        let near = (inverse(z as u32 >> 3) >> 4) as u16; // as the depth buffer has it
        let k = inverse(z as u32 >> 3) as i64;
        let to = |v: i32, focal: i32| ((v as i64 * k * focal as i64) >> 34) as i32;
        let (x, y, rx, ry) = (self.w as i32 / 2 + to(c[0], self.focal), self.h as i32 / 2 - to(c[1], self.tall), to(rad, self.focal) + 1, to(rad, self.tall) + 1);
        let (x0, x1) = ((x - rx).max(0), (x + rx + 1).min(self.w as i32));
        let (y0, y1) = ((y - ry).max(0), (y + ry + 1).min(self.h as i32));
        x0 < x1 && (y0..y1).step_by(4).all(|y| (x0..x1).step_by(4).all(|x| self.z[y as usize * self.w + x as usize] > near))
    }

    #[inline(always)]
    fn spot(&self, v: [i32; 3]) -> Spot {
        let r = inverse(v[2] as u32 >> 3); // 2^34 / z, at most 2^19: times a focal length it fits
        let lim = LIMIT as i64; // so that an area fits into 32 bits
        Spot {
            x: ((self.w as i32) << 3) + ((v[0] as i64 * (r as i32 * self.focal) as i64) >> 30).clamp(-lim, lim) as i32,
            y: ((self.h as i32) << 3) - ((v[1] as i64 * (r as i32 * self.tall) as i64) >> 30).clamp(-lim, lim) as i32,
            d: (r << 8) as i32,
            ..Spot::NONE
        }
    }

    /// Is a ball of the world on the screen?
    fn sees(&self, c: [i32; 3], rad: i32) -> bool {
        // near the eye the depth of its nearer half counts too
        let half = |side: usize, focal: i32, at: i32| (at.abs() as i64 - rad as i64 * 5 / 4) * focal as i64 <= (c[2].max(0) + rad / 2) as i64 * (side as i64 / 2);
        c[2] + rad > NEAR && half(self.w, self.focal, c[0]) && half(self.h, self.tall, c[1])
    }

    /// Draw a solid. `m` may be stretched; its light is then only about right.
    pub fn solid(&mut self, s: &Solid, m: &Mat, p: &Paint) {
        let at = self.view.apply(m.t);
        if !self.sees(at, s.rad) {
            return;
        }
        let s = self.fitting(s, m, at);
        if s.verts.len() > MOST {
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
        let p_ghost = p.ghost;
        let eye = unit([0, 1, 2].map(|i| self.cam[i] - m.t[i]));
        let lamp = unit([0, 1, 2].map(|i| p.lamps[0].at[i] - m.t[i]));
        let half = unit(m.apply_t([0, 1, 2].map(|i| eye[i] + lamp[i]))).map(|c| c >> 7);
        let eye = unit(m.apply_t(eye)).map(|c| c >> 7);
        let gloss = if p.lamps[0].power > 0 { p.gloss } else { 0 };
        // may a corner be behind the near plane, or so far aside that its place is not right?
        let whole = at[2] - s.rad >= NEAR && (at[0].abs().max(at[1].abs()) + s.rad) / 4 < at[2] - s.rad;
        self.places(s, |_, p| turned(&vm, p));
        // the light of a corner is worked out when the first triangle that faces the eye asks for it
        let shade = |v: &Vert| -> i32 {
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
            l.min(112 << 8)
        };
        let mut from = 0;
        for slot in 0..4 {
            let to = if slot < 3 { s.slots[slot] as usize } else { s.tris.len() };
            let ink = Ink { detail: p.detail, ramp: &p.ramps[slot].0, relief: NO_RELIEF, along: 0 };
            for t in &s.tris[from..to] {
                let t = t.map(|i| i as usize);
                let [a, b, c] = t.map(|i| &self.desk.spots[i]);
                let cut = !whole && [a, b, c].iter().any(|p| p.d == 0 || p.x.abs() >= LIMIT || p.y.abs() >= LIMIT);
                if !cut && (b.x - a.x) * (c.y - a.y) <= (c.x - a.x) * (b.y - a.y) {
                    continue;
                }
                for i in t {
                    let (o, v) = (&mut self.desk.spots[i], &s.verts[i]);
                    if o.l == DARK {
                        (o.u, o.v, o.l) = ((v.uv[0] as i32) << 8, (v.uv[1] as i32) << 8, shade(v));
                    }
                }
                let p3 = t.map(|i| self.desk.spots[i]);
                if cut {
                    let c = [0, 1, 2].map(|i| Point { v: turned(&vm, s.verts[t[i]].p), u: p3[i].u, w: p3[i].v, l: p3[i].l });
                    self.pieces(&c, |e, p| if area(p) > 0 { e.drawn += if p_ghost { e.fill::<{ mode::GHOST }>(p, &ink) } else { e.fill::<{ mode::SOLID }>(p, &ink) } as u32 });
                } else {
                    self.drawn += if p_ghost { self.fill::<{ mode::GHOST }>(&p3, &ink) } else { self.solid_tri(&p3, &ink) } as u32;
                }
            }
            from = to;
        }
    }

    /// The simplest of a solid that is still good enough at `at` before the eye.
    fn fitting<'a>(&self, mut s: &'a Solid, m: &Mat, at: [i32; 3]) -> &'a Solid {
        if s.less.is_none() || at[2] < NEAR {
            return s;
        }
        let stretch = (0..3).map(|i| m.r[i][0] * m.r[i][0]).sum::<i32>() as i64 >> 14; // squared, Q14
        let unit = inverse(at[2] as u32 >> 3) as i64 * self.focal as i64; // pixels for 1/65536 of a unit, 34 bits behind the point
        while let Some(less) = s.less {
            let off = less.off as i64 * unit >> 26;
            if off * off * stretch > SEEN * SEEN << 14 {
                break;
            }
            s = less;
        }
        s
    }

    /// Where the corners of a solid are on the screen; `before` puts one before the eye. Not lit yet: `l` is `DARK`.
    #[inline(always)]
    fn places(&mut self, s: &Solid, before: impl Fn(&Self, [i16; 3]) -> [i32; 3]) {
        let mut last = [i16::MIN; 3];
        let mut o = Spot::NONE;
        for (v, i) in s.verts.iter().zip(0..MOST) {
            if v.p != last {
                last = v.p;
                let q = before(self, v.p);
                o = if q[2] >= NEAR { self.spot(q) } else { Spot::NONE };
                o.l = DARK;
            }
            self.desk.spots[i] = o;
        }
    }

    /// The shadow of a solid on the ground (y = 0), away from `lamp`. Between the ground and all that stands on it: a pixel is darkened only
    /// once, as long as nothing with a depth is drawn there.
    pub fn cast(&mut self, s: &Solid, m: &Mat, lamp: [i32; 3]) {
        let at = self.view.apply([m.t[0], 0, m.t[2]]);
        if !self.sees(at, s.rad * 3) {
            return;
        }
        let s = self.fitting(s, m, at);
        if s.verts.len() > MOST || lamp[1] < 4096 {
            return;
        }
        self.places(s, |e, p| {
            let q = turned(m, p);
            let y = q[1].clamp(0, lamp[1] / 4 * 3);
            let k = ((lamp[1] as u64 * far_inverse((lamp[1] - y) as u32) as u64) >> 28) as i32; // Q12
            let on = |i: usize| lamp[i] + (((q[i] - lamp[i]) as i64 * k as i64) >> 12) as i32;
            e.view.apply([on(0), 0, on(2)])
        });
        if self.desk.spots[..s.verts.len()].iter().any(|o| o.d == 0) {
            return;
        }
        let ink = Ink { detail: &[], ramp: &[], relief: NO_RELIEF, along: 0 };
        for t in s.tris {
            // the light comes from above, so its near sides are those that the eye above sees too
            let [a, b, c] = t.map(|i| &self.desk.spots[i as usize]);
            if (b.x - a.x) * (c.y - a.y) > (c.x - a.x) * (b.y - a.y) {
                let p3 = [*a, *b, *c];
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
        let px = |w: i32, focal: i32| ((w as i64 * k * focal as i64) >> 30) as i32;
        let (w, h, up) = (px(size[0], self.focal), px(size[1], self.tall), px(up, self.tall));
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

    /// A triangle of a model whose `area` is positive. Most of them are a few pixels large: those get one texel for all (at half its strength,
    /// as its neighbours would even it out), and instead of rows
    /// with a beginning and an end each pixel around them is asked whether it lies inside.
    #[inline(always)]
    fn solid_tri(&mut self, p: &[Spot; 3], ink: &Ink) -> bool {
        let [a, b, c] = p;
        let (x0, x1) = (a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x));
        let (y0, y1) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
        if x1 - x0 > TINY || y1 - y0 > TINY {
            return self.fill::<{ mode::SOLID }>(p, ink);
        }
        let mid = |v: i32| (v + 7) >> 4; // the first pixel whose middle is at or behind v
        let (l, r) = (mid(x0).max(0), mid(x1).min(self.w as i32));
        let (t, u) = (mid(y0).max(0), mid(y1).min(self.h as i32));
        if l >= r || t >= u {
            return false;
        }
        let (px, py) = ((l << 4) + 8, (t << 4) + 8);
        // how far inside of a side; one that goes down is a right one, and what lies exactly on it is outside, as on a lower one
        let side = |a: &Spot, b: &Spot| {
            let (x, y) = (b.x - a.x, b.y - a.y);
            let out = (y > 0 || y == 0 && x < 0) as i32;
            (x * (py - a.y) - y * (px - a.x) - out, -y << 4, x << 4)
        };
        let (ab, bc, ca) = (side(a, b), side(b, c), side(c, a));
        let (abx, aby, acx, acy) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
        let part = inverse((abx * acy - acx * aby) as u32) as i64; // 2^31 / area
        // a pixel to the right and one down, both 16 / area of these; `up` + 4 bits are lost before
        let slopes = |b: i32, c: i32, up: u32| ((((b * acy - c * aby) as i64 * part) >> (27 - up)) as i32, (((c * abx - b * acx) as i64 * part) >> (27 - up)) as i32);
        let (dx, dy) = slopes((b.d - a.d) >> 5, (c.d - a.d) >> 5, 5);
        let (lx, ly) = slopes(b.l - a.l, c.l - a.l, 0);
        let start = |v: i32, x: i32, y: i32| v.wrapping_add(((x as i64 * (px - a.x) as i64 + y as i64 * (py - a.y) as i64) >> 4) as i32);
        let third = |a: i32, b: i32, c: i32| ((a + b + c) * 85) as u32 >> 16; // to whole texels
        let texel = ink.detail[((third(a.v, b.v, c.v) & 63) << 6 | third(a.u, b.u, c.u) & 63) as usize] as i32;
        let wide = r - l;
        // two sides in one word: when the lower half is negative the upper one is off by one, but then the pixel is outside anyway
        let two = |a: i32, b: i32| a.wrapping_add(b << 16);
        let first = (t * self.w as i32 + l) as usize;
        // SAFETY: rows t..u and columns l..r lie on the screen; the depth lies behind the picture (`span::DEPTH`); a `Ramp` has 256 entries.
        unsafe {
            span::tiny(&span::Tiny {
                at: self.fb.as_mut_ptr().add(first),
                wide: wide * 2,
                d: start(a.d, dx, dy),
                dd: dx,
                ab: two(ab.0, bc.0),
                abx: two(ab.1, bc.1),
                c: ca.0,
                cx: ca.1,
                l: start(a.l, lx, ly) + (texel << 7),
                dl: lx,
                ramp: ink.ramp.as_ptr(),
                rows: u - t,
                down: (self.w as i32 - wide) * 2,
                d_down: dy.wrapping_sub(dx.wrapping_mul(wide)),
                ab_down: two(ab.2, bc.2).wrapping_sub(two(ab.1, bc.1).wrapping_mul(wide)),
                c_down: ca.2 - ca.1 * wide,
                l_down: ly.wrapping_sub(lx.wrapping_mul(wide)),
            })
        };
        true
    }

    /// Fill a triangle whose `area` is positive. All values go evenly over it: enough for triangles that are small or far.
    fn fill<const MODE: u8>(&mut self, p: &[Spot; 3], ink: &Ink) -> bool {
        const { assert!(MODE <= mode::FACE) };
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
        let face = MODE == mode::FACE;
        let (bx, by, cx, cy) = if flat || face { (0, 0, 0, 0) } else { (share(acy), share(-acx), share(-aby), share(abx)) };
        // u/z and 1/z are divided by each other later, so they have to be exact
        let by_area = if face { Some(Divisor::new(area as i64)) } else { None };
        let slopes = |a: i32, b: i32, c: i32| {
            let (b, c) = ((b - a) as i64, (c - a) as i64);
            if let Some(d) = &by_area {
                return (d.of((b * acy as i64 - c * aby as i64) << 4) as i32, d.of((c * abx as i64 - b * acx as i64) << 4) as i32);
            }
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
        // depth, u, v and light at the middle of the pixel 0 of a row; a pixel to the right; a row down
        let (way, down) = ([dx, ux, vx, lx], [dy, uy, vy, ly]);
        let (ox, oy) = (8 - a.x, (r0 << 4) + 8 - a.y);
        let first = [a.d, a.u, a.v, a.l];
        let mut row: [i32; 4] = core::array::from_fn(|i| if flat { 0 } else { first[i].wrapping_add(((way[i] as i64 * ox as i64 + down[i] as i64 * oy as i64) >> 4) as i32) });
        // what is the same in all rows
        let mut run = match MODE {
            mode::RELIEF | mode::FACE => Run { duv: span::wide_step(ux, vx), dl: lx << 6, tex: ink.relief.px.as_ptr().cast(), ..Run::NONE },
            mode::GLOW => Run { duv: span::small_step(ux, vx), l: a.l >> 8, tex: ink.detail.as_ptr().cast(), ..Run::NONE },
            _ => Run { duv: span::small_step(ux, vx), dl: lx, tex: ink.detail.as_ptr().cast(), ..Run::NONE },
        };
        (run.dd, run.tones, run.along) = (dx, ink.ramp.as_ptr(), ink.along);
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
                (0..4).for_each(|i| row[i] = row[i].wrapping_add(down[i]));
                continue;
            }
            let base = (r * w) as usize;
            // the numbers wrap around, but what comes out fits again
            let to = |i: usize| row[i].wrapping_add(way[i].wrapping_mul(x0));
            // SAFETY: `0 <= r < h` and `0 <= x0 < x1 <= w`: the row lies inside both buffers, which lie one behind the other (`span::DEPTH`).
            // `ink` has what `MODE` reads.
            unsafe {
                let fb = self.fb.as_mut_ptr().add(base + x0 as usize);
                let n = (x1 - x0) as usize;
                (run.at, run.end, run.d) = (fb, fb.add(n), to(0));
                match MODE {
                    mode::SOLID | mode::GHOST => {
                        (run.uv, run.l) = (span::small(to(1), to(2)), to(3));
                        solid_span::<MODE>(&run);
                    }
                    mode::SHADOW => shadow_span(fb, self.z.as_mut_ptr().add(base + x0 as usize), n),
                    mode::RELIEF => {
                        (run.uv, run.l) = (span::wide(to(1), to(2)), to(3) << 6);
                        span::wall(&run, ink.relief.high, false);
                    }
                    mode::FACE => {
                        run.l = to(3) << 6;
                        face_span(&mut run, n as i32, [to(1), ux, to(2), vx], ink.relief.high);
                    }
                    _ => {
                        run.uv = span::small(to(1), to(2));
                        span::glow(&run);
                    }
                }
            }
            (0..4).for_each(|i| row[i] = row[i].wrapping_add(down[i]));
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
/// 2^62 / `m`, right to a millionth, for `m` from 2^30 on.
#[inline(always)]
pub(crate) fn full_inverse(m: u32) -> u64 {
    let s = m.leading_zeros();
    let m = m << s;
    let g = GUESS[(m >> 22 & 511) as usize];
    let e = ((m as u64 * g as u64) >> 32) as u32;
    ((g as u64 * ((1u32 << 31) - e) as u64) >> 30) << s
}
/// 2^40 / `d` for `d` from 2^10 to 2^31.
#[inline(always)]
pub(crate) fn far_inverse(d: u32) -> u32 {
    let s = d.leading_zeros();
    (full_inverse(d << s) >> (22 - s)) as u32
}
/// 2^31 / `d`, right to a millionth. `d` > 0.
#[inline(always)]
pub(crate) fn inverse(d: u32) -> u32 {
    let s = d.leading_zeros();
    let m = d << s;
    let g = GUESS[(m >> 22 & 511) as usize];
    let e = ((m as u64 * g as u64) >> 32) as u32; // 2^30 if it were right
    let g = ((g as u64 * ((1u32 << 31) - e) as u64) >> 30) as u32;
    g >> (31 - s)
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

/// # Safety
/// As `span::solid`.
#[inline(always)]
unsafe fn solid_span<const MODE: u8>(r: &Run) {
    if MODE == mode::GHOST { span::solid::<true>(r) } else { span::solid::<false>(r) }
}

/// A row that is right in perspective: `q` is u/z and v/z with their steps (`face_spot`). Every 16 pixels the place on the texture is worked out,
/// between them it goes evenly.
///
/// # Safety
/// As `span::wall`; `r` is `n` pixels long.
#[inline(always)]
unsafe fn face_span(r: &mut Run, n: i32, [mut u, ux, mut v, vx]: [i32; 4], high: u32) {
    let place = |d: i32, u: i32, v: i32| {
        let part = inverse((d >> 9).max(1) as u32) as i64; // 2^31 / (d >> 9)
        (((u as i64 * part) >> 27) as i32, ((v as i64 * part) >> 27) as i32)
    };
    let mut left = n;
    let mut from = place(r.d, u, v);
    while left > 0 {
        let n = left.min(16);
        let go = |a: i32, step: i32| a.wrapping_add(step.wrapping_mul(n));
        let next = (go(r.d, r.dd), go(u, ux), go(v, vx));
        // behind the last pixel the surface may end: then the last pixel itself is the goal
        let (goal, steps) = if left > 16 { (place(next.0, next.1, next.2), 16) } else { (place(next.0 - r.dd, next.1 - ux, next.2 - vx), (n - 1).max(1)) };
        let step = |a: i32, b: i32| if steps == 16 { (b - a) >> 4 } else { ((b - a) as i64 * PART[steps as usize] as i64 >> 26) as i32 };
        r.end = r.at.add(n as usize);
        (r.uv, r.duv) = (span::wide(from.0, from.1), span::wide_step(step(from.0, goal.0), step(from.1, goal.1)));
        span::wall(r, high, true);
        (r.d, u, v, r.l, r.at, left, from) = (next.0, next.1, next.2, go(r.l, r.dl), r.end, left - n, goal);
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

    /// Texel (x, y) has the colour x / 8 + y / 8 * 4: so a pixel tells its place.
    fn board() -> (Vec<u16>, Box<Tones>) {
        let px = (0..128 * 32).map(|i| ((i % 128 / 8 % 8 + i / 128 / 8 * 8) << 1) as u16).collect();
        (px, Box::new(Tones(core::array::from_fn(|i| (i % COLOURS + 1) as u16))))
    }

    #[test]
    fn a_surface_is_right_in_perspective_from_everywhere() {
        let (px, tones) = board();
        let tex = Relief { px: &px, wide: 7, high: 5 };
        let light = Lum { l: 40 * LEVEL, u: 0, v: 0 };
        // a floor of 12 x 12 units, 16 texels a unit, partly behind the eye
        let c = |x: i32, z: i32| Corner { p: [x << 16, 0, z << 16], u: x * 16 << 16, v: z * 16 << 16, light };
        for size in [crate::Size::Full, crate::Size::Rows, crate::Size::Half] {
            let mut e = engine();
            e.set_scale(size);
            for (yaw, pitch) in [(0, -200), (300, -300), (1111, -500), (2700, -150), (3500, -900)] {
                let cam = Camera { pos: [70_000, 90_000, -50_000], yaw, pitch };
                e.begin_frame(&cam);
                e.surface(&[c(-6, 6), c(6, 6), c(6, -6), c(-6, -6)], &tex, &tones);
                assert!(e.drawn > 0);
                let view = e.view;
                let (mut all, mut wrong) = (0, 0);
                for y in 0..e.h {
                    for x in 0..e.w {
                        // the ray through the pixel, down to the floor
                        let ray = [((x as f64 + 0.5) - e.w as f64 / 2.0) / e.focal as f64, (e.h as f64 / 2.0 - (y as f64 + 0.5)) / e.tall as f64, 1.0];
                        let turn = |i: usize| (0..3).map(|k| view.r[k][i] as f64 / 16384.0 * ray[k]).sum::<f64>();
                        let t = cam.pos[1] as f64 / 65536.0 / -turn(1);
                        let (wx, wz) = (cam.pos[0] as f64 / 65536.0 + turn(0) * t, cam.pos[2] as f64 / 65536.0 + turn(2) * t);
                        let drawn = e.z[y * e.w + x] != 0;
                        let inside = t > 0.0 && t > 0.51 && wx.abs() < 5.95 && wz.abs() < 5.95;
                        if !inside {
                            assert!(!drawn || t > 0.0 && t > 0.49 && wx.abs() < 6.05 && wz.abs() < 6.05, "{size:?} {yaw} {x} {y}: {t} {wx} {wz}");
                            continue;
                        }
                        assert!(drawn, "{size:?} {yaw} {x} {y}: a hole");
                        all += 1;
                        // half a texel is forgiven
                        let near = [(0.0, 0.0), (0.5, 0.5), (-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5)].iter().any(|(a, b)| {
                            ((wx * 16.0 + a).floor() as i32 & 127) / 8 % 8 + ((wz * 16.0 + b).floor() as i32 & 31) / 8 * 8 + 1 == e.fb[y * e.w + x] as i32
                        });
                        wrong += !near as i32;
                    }
                }
                assert!(all > 1000 && wrong * 100 < all, "{size:?} {yaw}: {wrong} of {all}");
            }
        }
    }

    #[test]
    fn a_surface_has_one_side_and_minds_the_depth() {
        let (px, tones) = board();
        let tex = Relief { px: &px, wide: 7, high: 5 };
        let c = |x: i32, y: i32, z: i32| Corner { p: [x << 16, y << 16, z << 16], u: x << 20, v: y << 20, light: Lum { l: 40 * LEVEL, ..Lum::default() } };
        let square = |z: i32, w: i32| [c(-w, w, z), c(w, w, z), c(w, -w, z), c(-w, -w, z)];
        let mut e = engine();
        e.begin_frame(&Camera { pos: [0; 3], yaw: 0, pitch: 0 });
        let mut back = square(4, 1);
        back.reverse();
        e.surface(&back, &tex, &tones);
        assert_eq!(e.drawn, 0);
        e.surface(&square(3, 1), &tex, &tones);
        let (fb, z) = (e.fb, e.z);
        e.surface(&square(5, 1), &tex, &tones);
        assert!(fb == e.fb && z == e.z, "the farther one is hidden");
        assert!(e.hidden([0, 0, 6 << 16], 20_000) && !e.hidden([0, 0, 2 << 16], 20_000) && !e.hidden([2 << 16, 0, 6 << 16], 60_000));
    }

    static PLATE: Solid = {
        const fn v(x: i16, z: i16) -> Vert {
            Vert { p: [x, 0, z], n: [0, 127, 0], uv: [0, 0] }
        }
        Solid { verts: &[v(-8192, 8192), v(8192, 8192), v(8192, -8192), v(-8192, -8192)], tris: &[[0, 1, 2], [0, 2, 3]], slots: [2, 2, 2], rad: 190_000, less: None, off: 0 }
    };

    #[test]
    fn a_solid_goes_on_behind_the_eye() {
        let mut e = engine();
        let mut ramp = Ramp::ZERO;
        ramp.fill([200, 200, 200], &Mood { cold: [256; 3], warm: [256; 3] });
        let paint = Paint { ramps: [&ramp; 4], detail: &[0; 4096], ambient: 90, lamps: [Lamp::default(); 2], rim: 0, gloss: 0, ghost: false };
        for yaw in (0..4096).step_by(333) {
            // the eye stands on the plate
            e.begin_frame(&Camera { pos: [0, 70_000, 0], yaw, pitch: -400 });
            e.solid(&PLATE, &Mat::IDENT, &paint);
            let below = &e.z[240 * 260..240 * 320];
            assert!(below.iter().all(|z| *z != 0), "{yaw}: holes at the feet");
        }
    }

    fn plain() -> Box<Ramp> {
        let mut ramp = Box::new(Ramp::ZERO);
        ramp.fill([200, 200, 200], &Mood { cold: [256; 3], warm: [256; 3] });
        ramp
    }

    #[test]
    fn tiny_triangles_cover_what_large_ones_would() {
        // the same net of triangles once with the loop for tiny ones and once row by row: no holes, nothing twice
        let ramp = plain();
        let mut e = engine();
        let ink = Ink { detail: &[0; 4096], ramp: &ramp.0, relief: NO_RELIEF, along: 0 };
        let mut n = 7u32;
        let mut dice = |m: i32| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 16) as i32 % m
        };
        for _ in 0..3000 {
            let (x, y) = (dice(245 << 4) - 40, dice(325 << 4) - 40);
            let mut corner = || Spot { x: x + dice(TINY + 1), y: y + dice(TINY + 1), d: 40_000_000 + dice(4_000_000), u: 0, v: 0, l: 30 << 8 };
            let p = [corner(), corner(), corner()];
            let p = if area(&p) > 0 { p } else { [p[0], p[2], p[1]] };
            if area(&p) <= 0 {
                continue;
            }
            let mut sets = [vec![], vec![]];
            for (k, set) in sets.iter_mut().enumerate() {
                let z = &mut e.z;
                z.fill(0);
                if k == 0 { e.solid_tri(&p, &ink); } else { e.fill::<{ mode::SOLID }>(&p, &ink); }
                *set = (0..e.z.len()).filter(|i| e.z[*i] != 0).map(|i| (i, e.z[i] as i32)).collect::<Vec<_>>();
            }
            let places = |s: &Vec<(usize, i32)>| s.iter().map(|p| p.0).collect::<Vec<_>>();
            assert_eq!(places(&sets[0]), places(&sets[1]), "{:?}", p.map(|p| (p.x, p.y)));
            // slivers have no slope that could be told exactly
            if area(&p) > 400 {
                assert!(sets[0].iter().zip(&sets[1]).all(|(a, b)| (a.1 - b.1).abs() <= 16), "{sets:?}");
            }
        }
    }

    #[test]
    fn a_far_solid_is_a_simpler_one() {
        static POINT: Solid = Solid { verts: &[], tris: &[], slots: [0; 3], rad: 90_000, less: None, off: 4000 };
        static MANY: Solid = Solid { verts: &[], tris: &[[0; 3]; 200], slots: [0; 3], rad: 90_000, less: Some(&POINT), off: 0 };
        let mut e = engine();
        e.begin_frame(&Camera { pos: [0; 3], yaw: 0, pitch: 0 });
        let simple = |e: &Engine, m: &Mat, z: i32| core::ptr::eq(e.fitting(&MANY, m, [0, 0, z << 16]), &POINT);
        let first = |e: &Engine, m: &Mat| (1..200).find(|z| simple(e, m, *z)).unwrap();
        let far = first(&e, &Mat::IDENT);
        assert!(far > 4 && (far..200).all(|z| simple(&e, &Mat::IDENT, z)), "{far}");
        let large = Mat { r: Mat::IDENT.r.map(|r| r.map(|c| c * 2)), t: [0; 3] };
        assert!((first(&e, &large) - 2 * far).abs() <= 2, "twice as large, twice as far");
        e.set_scale(crate::Size::Half);
        assert!((first(&e, &Mat::IDENT) * 2 - far).abs() <= 2, "half as many pixels");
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
