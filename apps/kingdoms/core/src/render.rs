//! RGB666 packed as 0xRR GG BB with six bits per channel. Row output uses caller storage.
use crate::*;
#[path = "render_scene.rs"]
mod scene;
#[path = "render_waterways.rs"]
mod waterways;
pub use scene::{pack, Scene, MAP_H, MAP_W};
pub const PALETTE: [u32; 4] = [
    rgb(245, 168, 64),
    rgb(84, 212, 145),
    rgb(76, 184, 250),
    rgb(245, 87, 97),
];
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32 >> 2) << 16) | ((g as u32 >> 2) << 8) | (b as u32 >> 2)
}
pub fn expand(c: u32) -> [u8; 3] {
    let f = |v: u32| ((v & 63) * 255 / 63) as u8;
    [f(c >> 16), f(c >> 8), f(c)]
}
#[derive(Clone, Copy)]
pub struct View {
    pub x: u16,
    pub y: u16,
    pub tile: u8,
    pub cursor: u16,
    pub selected: Option<u16>,
    pub faction: u8,
    pub observer: bool,
}
impl View {
    pub fn centered(cursor: u16, tile: u8, width: usize, height: usize, observer: bool) -> Self {
        let tile = tile.clamp(8, 32);
        let (x, y) = xy(cursor);
        let w = (width + tile as usize - 1) / tile as usize;
        let h = (height + tile as usize - 1) / tile as usize;
        Self {
            x: (x - w as i32 / 2).clamp(0, (SIDE.saturating_sub(w)) as i32) as u16,
            y: (y - h as i32 / 2).clamp(0, (SIDE.saturating_sub(h)) as i32) as u16,
            tile,
            cursor,
            selected: None,
            faction: 0,
            observer,
        }
    }
}
// Scene renderer. World coordinates use 256 subunits per logical cell. Geometry
// and lighting are continuous; cells only provide gameplay / biome control points.
const ATLAS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/atlas.bin"));
pub const ART_BYTES: usize = (25 * 24 * 24 + 32 * 48 * 48) * 3;
const _: () = assert!(ATLAS.len() == ART_BYTES);
const CAP: usize = 512;
const STEP: i32 = 88;
#[inline]
pub(crate) fn blend(a: u32, b: u32, t: i32) -> u32 {
    // Red and blue share one word: 63 * 64 + 32 never reaches the next channel.
    let t = t.clamp(0, 64) as u32;
    let u = 64 - t;
    let rb = ((a & 0x3f003f) * u + (b & 0x3f003f) * t + 0x200020) >> 6 & 0x3f003f;
    let g = ((a & 0x3f00) * u + (b & 0x3f00) * t + 0x2000) >> 6 & 0x3f00;
    rb | g
}
#[inline]
fn shade(a: u32, d: i32, threshold: i32) -> u32 {
    let f =
        |s: u32| ((((a >> s) & 63u32) as i32 * 16 + d + threshold).clamp(0, 1008) as u32 >> 4) << s;
    f(16) | f(8) | f(0)
}
#[inline]
fn lerp(a: i32, b: i32, t: i32) -> i32 {
    a + ((b - a) * t >> 8)
}
#[inline]
fn smooth(t: i32) -> i32 {
    let t = t.clamp(0, 256);
    (t * t * (768 - 2 * t)) >> 16
}
#[inline]
fn h32(seed: u32, x: i32, y: i32) -> u32 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x9e3779b1) ^ (y as u32).wrapping_mul(0x85ebca77);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^ (h >> 16)
}
#[derive(Clone, Copy, Default)]
struct F {
    v: i32,
    dx: i32,
    dy: i32,
}
#[inline(always)]
fn interp(q: [i32; 4], fx: i32, fy: i32, period: i32) -> F {
    let sx = smooth(fx);
    let sy = smooth(fy);
    let ddx = (6 * fx * (256 - fx)) >> 8;
    let ddy = (6 * fy * (256 - fy)) >> 8;
    F {
        v: lerp(lerp(q[0], q[1], sx), lerp(q[2], q[3], sx), sy),
        dx: lerp(q[1] - q[0], q[3] - q[2], sy) * ddx / period,
        dy: lerp(q[2] - q[0], q[3] - q[1], sx) * ddy / period,
    }
}
/// The lattice square a noise layer was last sampled in: neighbours mostly share it.
#[derive(Clone, Copy)]
struct Square {
    at: Option<(i32, i32)>,
    q: [i32; 4],
}
impl Square {
    const NONE: Self = Self {
        at: None,
        q: [0; 4],
    };
}
/// Sampling caches of `ground`. Valid for one seed and one set of flags.
#[derive(Clone, Copy)]
struct Layers {
    broad: Square,
    folds: Square,
    detail: Square,
    ripple: Square,
    fog: Square,
    cell: Option<(i32, i32)>,
    terrain: Terrain,
}
impl Layers {
    const NONE: Self = Self {
        broad: Square::NONE,
        folds: Square::NONE,
        detail: Square::NONE,
        ripple: Square::NONE,
        fog: Square::NONE,
        cell: None,
        terrain: Terrain {
            h: [0; 4],
            land: [0; 4],
            forest: [0; 4],
            fx: 0,
            fy: 0,
        },
    };
}
/// The period is a constant so that no division is left at run time.
#[inline(always)]
fn noise<const PERIOD: i32>(square: &mut Square, seed: u32, x: i32, y: i32) -> F {
    let u = x.div_euclid(PERIOD);
    let v = y.div_euclid(PERIOD);
    if square.at != Some((u, v)) {
        let q = |a, b| ((h32(seed, a, b) >> 24) as i32) - 128;
        square.q = [q(u, v), q(u + 1, v), q(u, v + 1), q(u + 1, v + 1)];
        square.at = Some((u, v));
    }
    interp(
        square.q,
        (x - u * PERIOD) * 256 / PERIOD,
        (y - v * PERIOD) * 256 / PERIOD,
        PERIOD,
    )
}
#[derive(Clone, Copy)]
struct Terrain {
    h: [i32; 4],
    land: [i32; 4],
    forest: [i32; 4],
    fx: i32,
    fy: i32,
}
fn sample(flags: &[u8; CELLS], x: i32, y: i32) -> Terrain {
    let tx = (x - 128).div_euclid(256);
    let ty = (y - 128).div_euclid(256);
    let t = |x, y| match pos(x, y) {
        Some(p) if flags[p as usize] & 8 != 0 => flags[p as usize] & 7,
        Some(_) => 1,
        None => 0,
    };
    let q = [t(tx, ty), t(tx + 1, ty), t(tx, ty + 1), t(tx + 1, ty + 1)];
    Terrain {
        h: q.map(|t| match t {
            0 => -95,
            1 => 34,
            2 => 62,
            3 => 132,
            _ => 242,
        }),
        land: q.map(|t| if t == 0 { -220 } else { 220 }),
        forest: q.map(|t| if t == 2 { 256 } else { 0 }),
        fx: (x - 128).rem_euclid(256),
        fy: (y - 128).rem_euclid(256),
    }
}
const AROUND: [(i32, i32); 8] = [
    (0, -1),
    (1, 0),
    (0, 1),
    (-1, 0),
    (1, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
];
/// One bit per unexplored neighbour, in the order of `AROUND`.
fn unknown_around(flags: &[u8; CELLS], tx: i32, ty: i32) -> u8 {
    let mut mask = 0;
    for (i, (dx, dy)) in AROUND.into_iter().enumerate() {
        if pos(tx + dx, ty + dy).map_or(false, |p| flags[p as usize] & 8 == 0) {
            mask |= 1 << i;
        }
    }
    mask
}
/// `u`, `v`: position inside an explored cell.
fn fog_at(mask: u8, u: i32, v: i32) -> i32 {
    let mut d = 256;
    for (i, dist) in [v, 256 - u, 256 - v, u].into_iter().enumerate() {
        if mask & (1 << i) != 0 {
            d = d.min(dist);
        }
    }
    if mask >> 4 != 0 {
        for (i, (a, b)) in [(256 - u, v), (256 - u, 256 - v), (u, 256 - v), (u, v)]
            .into_iter()
            .enumerate()
        {
            if mask & (16 << i) != 0 {
                d = d.min(a.max(b) + a.min(b) / 2);
            }
        }
    }
    smooth(d * 256 / 54) / 4
}
fn fog_weight(flags: &[u8; CELLS], x: i32, y: i32) -> i32 {
    let tx = x.div_euclid(256);
    let ty = y.div_euclid(256);
    if pos(tx, ty).map_or(false, |p| flags[p as usize] & 8 == 0) {
        return 0;
    }
    fog_at(
        unknown_around(flags, tx, ty),
        x.rem_euclid(256),
        y.rem_euclid(256),
    )
}
fn ground(
    layers: &mut Layers,
    flags: &[u8; CELLS],
    seed: u32,
    x: i32,
    y: i32,
    dither: i32,
    phase: u32,
) -> u32 {
    let Some(p) = pos(x.div_euclid(256), y.div_euclid(256)) else {
        return rgb(18, 55, 76);
    };
    let state = flags[p as usize];
    if state & 8 == 0 {
        return shade(
            rgb(20, 39, 51),
            noise::<512>(&mut layers.fog, seed, x, y).v / 8,
            dither,
        );
    }
    let cell = ((x - 128).div_euclid(256), (y - 128).div_euclid(256));
    if layers.cell != Some(cell) {
        layers.terrain = sample(flags, x, y);
        layers.cell = Some(cell);
    }
    let s = Terrain {
        fx: (x - 128).rem_euclid(256),
        fy: (y - 128).rem_euclid(256),
        ..layers.terrain
    };
    let shore = interp(s.land, s.fx, s.fy, 256).v;
    let broad = noise::<721>(&mut layers.broad, seed ^ 0x3aa2, x, y);
    let folds = noise::<263>(&mut layers.folds, seed ^ 0x19ac, x, y);
    let coast = shore + broad.v / 2 + folds.v / 4;
    let ripple = noise::<143>(
        &mut layers.ripple,
        seed ^ 0x93ad,
        x / 2 + (phase % 8192) as i32 * 2,
        y * 3 - (phase % 8192) as i32,
    )
    .v;
    let ocean = blend(rgb(39, 144, 153), rgb(16, 78, 112), (-coast - 12) / 3);
    let mut water = shade(ocean, broad.v / 9 + ripple / 8, dither);
    if coast < -16 && ripple > 91 {
        water = blend(water, rgb(164, 225, 216), (ripple - 91) / 2);
    }
    if coast < -9 {
        return if state & 16 == 0 {
            blend(water, rgb(18, 41, 52), 31)
        } else {
            water
        };
    }
    let detail = noise::<63>(&mut layers.detail, seed ^ 0x7719, x, y);
    let elev = interp(s.h, s.fx, s.fy, 256);
    let forest = interp(s.forest, s.fx, s.fy, 256).v;
    // Height driven by biome, multi-scale relief and asymmetric ridged noise.
    let mountain = (elev.v - 88).clamp(0, 152);
    let ridges = 128 - folds.v.abs();
    let relief = broad.v / 6
        + folds.v * (24 + mountain) / 250
        + detail.v * (12 + mountain) / 570
        + (ridges - 64) * mountain / 260;
    let height = elev.v + relief;
    let moisture = (forest / 4 + broad.v / 6).clamp(0, 64);
    let mut col = blend(rgb(133, 173, 91), rgb(52, 116, 76), moisture);
    col = blend(col, rgb(159, 166, 102), (height - 50) / 2);
    let stone = blend(rgb(121, 133, 113), rgb(137, 151, 159), (height - 145) / 2);
    col = blend(col, stone, (height - 108) * 2 / 3);
    // Snow accumulates at high summits with fragmented exposed rock.
    col = blend(col, rgb(229, 239, 231), (height - 228 + detail.v / 13) * 2);
    let sign = if folds.v >= 0 { -1 } else { 1 };
    let slope_x = elev.dx
        + broad.dx / 6
        + folds.dx * (24 + mountain) / 250
        + detail.dx * (12 + mountain) / 570
        + folds.dx * mountain * sign / 260;
    let slope_y = elev.dy
        + broad.dy / 6
        + folds.dy * (24 + mountain) / 250
        + detail.dy * (12 + mountain) / 570
        + folds.dy * mountain * sign / 260;
    // Directional sunlight from upper-left with warm lit slopes / cool shade.
    let light = (slope_x * 3 + slope_y * 2) / 5;
    let tone = (-light * 2 + detail.v / 12).clamp(-210, 180);
    col = shade(col, tone, dither);
    if light > 14 {
        col = blend(col, rgb(52, 88, 108), (light - 14).min(20) / 3)
    } else if light < -15 {
        col = blend(col, rgb(232, 218, 155), (-light - 15).min(24) / 4)
    }
    // Multi-scale grass texture / scattered rocks follows continuous coordinates.
    if height < 115 && detail.v > 106 {
        col = blend(col, rgb(206, 200, 132), (detail.v - 106) / 2);
    }
    if coast < 42 {
        let sand = shade(rgb(218, 199, 145), tone / 2, dither);
        col = blend(sand, col, (coast + 2) * 64 / 44);
        if coast < 5 {
            col = blend(
                blend(water, rgb(186, 222, 199), 22),
                col,
                (coast + 9) * 64 / 14,
            );
        }
    }
    if state & 16 == 0 {
        col = blend(col, rgb(22, 45, 54), 34)
    }
    col
}
// Sprites are z-buffered 3D models baked on the host with directional light and
// contact shadows. Runtime sampler works in RGB666A6.
/// One row of a sprite, three bytes per pixel.
fn art_row(id: u8, y: usize) -> &'static [u8] {
    let (size, offset) = if id < 6 {
        (24, id as usize * 24 * 24 * 3)
    } else if id < 38 {
        (48, 6 * 24 * 24 * 3 + (id as usize - 6) * 48 * 48 * 3)
    } else {
        (
            24,
            (6 * 24 * 24 + 32 * 48 * 48) * 3 + (id as usize - 38) * 24 * 24 * 3,
        )
    };
    &ATLAS[offset + y.min(size - 1) * size * 3..][..size * 3]
}
/// Screen pixel to world subunits, `(k * 256 + 128) / n`, by an exact reciprocal.
#[derive(Clone, Copy)]
struct Scale(u32);
impl Scale {
    fn new(n: i32) -> Self {
        Self(((1u32 << 24) + n as u32 - 1) / n as u32)
    }
    /// `k` is a pixel on the screen, 0..512.
    #[inline(always)]
    fn at(self, k: i32) -> i32 {
        ((k * 256 + 128) as u32 as u64 * self.0 as u64 >> 24) as i32
    }
}
fn sprite(
    row: &mut [u32],
    o: Obj,
    v: &View,
    y: i32,
    (n, scale): (i32, Scale),
    flags: &[u8; CELLS],
    phase: u32,
) {
    let size = (o.size as i32 * n + 128) / 256;
    let size = size.max(4);
    let anchor_y = ((o.y as i32 - v.y as i32 * 256) * n).div_euclid(256);
    let ly = y - (anchor_y - size * 77 / 100);
    if ly < 0 || ly >= size {
        return;
    }
    let anchor_x = ((o.x as i32 - v.x as i32 * 256) * n).div_euclid(256);
    // Idle motion: upper body gently sways, feet stay planted. The deformation
    // is scanline-local, so it adds no atlas frames or per-unit buffers.
    let sway = if o.hp > 0 {
        let t = ((phase.wrapping_add(o.x as u32 / 32 + o.y as u32 / 64)) % 24) as i32;
        (12 - (t - 12).abs() - 6) * (anchor_y - y).clamp(0, size) / 65
    } else {
        0
    };
    let left = anchor_x - size / 2 + sway;
    let res = if (6..38).contains(&o.id) { 48 } else { 24 };
    let sy = ((ly * 2 + 1) * res / (size * 2)).min(res - 1) as usize;
    let wy = (v.y as i32 * 256) + scale.at(y);
    let ty = wy.div_euclid(256);
    if !(0..SIDE as i32).contains(&ty) {
        return;
    }
    let cells = &flags[ty as usize * SIDE..][..SIDE];
    let needed = if o.id >= 6 { 24 } else { 8 };
    let art = art_row(o.id, sy);
    // The atlas column is stepped, not divided for: the CPU has no divider.
    let (step, whole) = (res * 2, size * 2);
    let first = left.max(0);
    let last = (left + size).min(row.len() as i32);
    if first >= last {
        return;
    }
    let mut rest = ((first - left) * 2 + 1) * res;
    let mut x = 0;
    if first > left {
        x = rest / whole;
        rest -= x * whole;
    }
    for (sx, out) in (first..last).zip(&mut row[first as usize..last as usize]) {
        while rest >= whole {
            rest -= whole;
            x += 1;
        }
        let column = x.min(res - 1) as usize;
        rest += step;
        let Some(&[r, g, b]) = art.get(column * 3..column * 3 + 3).and_then(|p| p.first_chunk())
        else {
            break;
        };
        // Six bits of red, green, blue and alpha.
        let alpha = (b >> 2) as i32;
        if alpha == 0 {
            continue;
        }
        let tx = (v.x as i32 * 256 + scale.at(sx)).div_euclid(256);
        if cells.get(tx as usize).map_or(true, |f| f & needed != needed) {
            continue;
        }
        let p = r as u32 | (g as u32) << 8 | (b as u32) << 16;
        let c = ((p & 63) << 16) | ((p >> 6 & 63) << 8) | (p >> 12 & 63);
        let c = if o.dim {
            blend(c, rgb(22, 45, 54), 34)
        } else {
            c
        };
        *out = blend(*out, c, alpha + i32::from(alpha >= 32));
    }
    // Unit health bar remains visual and unobtrusive beneath the 3D figure.
    if o.hp > 0 && ly == size - 1 {
        let w = (size / 3).max(3);
        let x0 = anchor_x - w / 2;
        for x in x0.max(0)..(x0 + w).min(row.len() as i32) {
            let wx = v.x as i32 * 256 + scale.at(x);
            if pos(wx.div_euclid(256), wy.div_euclid(256))
                .map_or(false, |p| flags[p as usize] & 16 != 0)
            {
                row[x as usize] = if (x - x0) * 100 < w * o.hp as i32 {
                    rgb(175, 241, 147)
                } else {
                    rgb(91, 49, 48)
                }
            }
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Obj {
    x: u16,
    y: u16,
    size: u16,
    id: u8,
    hp: u8,
    dim: bool,
}
impl Obj {
    fn key(self) -> (u16, u8, u16) {
        (self.y, self.id, self.x)
    }
}
fn mark(flags: &mut [u8; CELLS], p: u16, r: i32) {
    let (x, y) = xy(p);
    for dy in -r..=r {
        for dx in -r..=r {
            if dx.abs() + dy.abs() <= r {
                if let Some(p) = pos(x + dx, y + dy) {
                    flags[p as usize] |= 16;
                }
            }
        }
    }
}
/// Terrain code in bits 0..2, explored in bit 3, in sight now in bit 4.
fn visibility(game: &Game, view: &View) -> [u8; CELLS] {
    let mut flags = [0u8; CELLS];
    for (i, t) in game.map.iter().enumerate() {
        flags[i] = t.terrain;
        if view.observer {
            flags[i] |= 24;
        } else if view.faction < 4 && t.seen & (1 << view.faction) != 0 {
            flags[i] |= 8;
        }
    }
    if !view.observer && view.faction < 4 {
        for u in &game.units {
            if u.owner == view.faction {
                mark(&mut flags, u.pos, if u.kind == 0 { 4 } else { 2 })
            }
        }
        for c in &game.cities {
            if c.owner == view.faction {
                mark(&mut flags, c.pos, 3)
            }
        }
    }
    flags
}
/// Caller-owned snapshot, used only for visual interpolation after an action.
#[derive(Clone, Copy)]
pub struct Motion {
    units: [Unit; UNITS],
}
impl Motion {
    pub fn capture(game: &Game) -> Self {
        Self { units: game.units }
    }
    /// Whether a unit stands elsewhere now.
    pub fn differs(&self, game: &Game) -> bool {
        self.units
            .iter()
            .zip(&game.units)
            .any(|(a, b)| a.owner == b.owner && a.pos != b.pos)
    }
}
/// A rectangle of the world in subunits.
#[derive(Clone, Copy)]
struct Area {
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
}
impl Area {
    fn touches(&self, o: Obj) -> bool {
        o.y as i32 + (o.size as i32 / 3) >= self.y0
            && o.y as i32 - (o.size as i32) <= self.y1
            && o.x as i32 + (o.size as i32 / 2) >= self.x0
            && o.x as i32 - (o.size as i32 / 2) <= self.x1
    }
}
/// What the painted objects are derived from.
struct World<'a> {
    game: &'a Game,
    flags: &'a [u8; CELLS],
    paths: &'a [u8; CELLS],
    seed: u32,
}
impl World<'_> {
    fn cities(&self, add: &mut impl FnMut(Obj)) {
        for c in &self.game.cities {
            if c.owner == NONE || self.flags[c.pos as usize] & 24 != 24 {
                continue;
            }
            let (x, y) = xy(c.pos);
            add(Obj {
                x: (x * 256 + 128) as u16,
                y: (y * 256 + 145) as u16,
                size: if c.pop >= 5 || c.buildings.count_ones() >= 3 {
                    435
                } else {
                    396
                },
                id: 6
                    + self.game.kingdoms[c.owner as usize].house
                    + if c.pop >= 5 { 4 } else { 0 }
                    + (h32(self.seed, x, y) as u8 & 1) * 8,
                hp: 0,
                dim: false,
            });
        }
    }
    fn units(&self, motion: Option<(&Motion, u16)>, add: &mut impl FnMut(Obj)) {
        for (ui, u) in self.game.units.iter().enumerate() {
            if u.owner == NONE || self.flags[u.pos as usize] & 24 != 24 {
                continue;
            }
            let (x, y) = xy(u.pos);
            let shared = self.game.city_at(u.pos).is_some();
            let (mut ux, mut uy) = (
                x * 256 + if shared { 207 } else { 128 },
                y * 256 + if shared { 213 } else { 161 },
            );
            if let Some((m, t)) = motion {
                let prev = m.units[ui];
                if prev.owner == u.owner
                    && prev.kind == u.kind
                    && prev.pos != u.pos
                    && (prev.pos as usize) < CELLS
                    && dist(prev.pos, u.pos) == 1
                    && self.flags[prev.pos as usize] & 24 == 24
                {
                    let (px, py) = xy(prev.pos);
                    let t = smooth(t as i32);
                    ux = lerp(px * 256 + 128, ux, t);
                    uy = lerp(py * 256 + 161, uy, t);
                }
            }
            add(Obj {
                x: ux as u16,
                y: uy as u16,
                size: if shared { 215 } else { 280 },
                id: if u.kind < 4 {
                    22 + self.game.kingdoms[u.owner as usize].house * 4 + u.kind
                } else {
                    41 + self.game.kingdoms[u.owner as usize].house * 4 + u.kind - 4
                },
                hp: ((u.hp as u16 * 100) / HP[u.kind as usize] as u16) as u8,
                dim: false,
            });
        }
    }
    fn deposits(&self, area: Area, add: &mut impl FnMut(Obj)) {
        let Area {
            x0,
            x1,
            y0: b0,
            y1: b1,
        } = area;
        // Deposit props are physically rendered bundles, logs or mineral boulders.
        for ty in
            ((b0 - 200).div_euclid(256)).max(0)..=((b1 + 230).div_euclid(256)).min(SIDE as i32 - 1)
        {
            for tx in ((x0 - 150).div_euclid(256)).max(0)
                ..=((x1 + 150).div_euclid(256)).min(SIDE as i32 - 1)
            {
                let p = pos(tx, ty).unwrap();
                let t = self.game.map[p as usize];
                if self.flags[p as usize] & 24 != 24
                    || t.resource == 0
                    || self.game.city_at(p).is_some()
                    || self.game.unit_at(p).is_some()
                {
                    continue;
                }
                add(Obj {
                    x: (tx * 256 + 185) as u16,
                    y: (ty * 256 + 200) as u16,
                    size: 142,
                    id: 37 + t.resource,
                    hp: 0,
                    dim: false,
                });
            }
        }
    }
    fn trees(&self, area: Area, add: &mut impl FnMut(Obj)) {
        let Area {
            x0,
            x1,
            y0: b0,
            y1: b1,
        } = area;
        // Independent jittered world lattice: no tile-sized vegetation sprites, no clipping.
        // Forest density comes from a smooth biome field, then seed-dependent thinning.
        let miny = (b0 - 180).div_euclid(STEP);
        let maxy = (b1 + 270).div_euclid(STEP);
        let minx = (x0 - 200).div_euclid(STEP);
        let maxx = (x1 + 200).div_euclid(STEP);
        for j in miny..=maxy {
            for i in minx..=maxx {
                let r = h32(self.seed ^ 0x139abd, i, j);
                // No forest is denser than this: skip the costly tests below.
                if (r >> 16) & 63 >= 38 {
                    continue;
                }
                let x = i * STEP + ((r & 127) as i32 - 20);
                let y = j * STEP + (((r >> 7) & 127) as i32 - 20);
                let Some(p) = pos(x.div_euclid(256), y.div_euclid(256)) else {
                    continue;
                };
                let state = self.flags[p as usize];
                if state & 8 == 0 || state & 7 == 0 || state & 7 == 4 {
                    continue;
                }
                let paths = self.paths[p as usize];
                if waterways::distance(paths & 15, self.seed ^ 0x66a, x, y, true) < 43 * 43
                    || waterways::distance(paths >> 4, self.seed ^ 0x883, x, y, false) < 33 * 33
                {
                    continue;
                }
                let t = sample(self.flags, x, y);
                let f = interp(t.forest, t.fx, t.fy, 256).v;
                let land = interp(t.land, t.fx, t.fy, 256).v;
                if land < 75 {
                    continue;
                }
                let density = (3 + f * 35 / 256).clamp(0, 38);
                if ((r >> 16) & 63u32) as i32 >= density {
                    continue;
                }
                if self.flags[p as usize] & 16 != 0 {
                    // Clearing around visible settlements and units. Never inspect hidden entities.
                    let near = |p: u16| {
                        let (a, b) = xy(p);
                        let dx = x - a * 256 - 128;
                        let dy = y - b * 256 - 145;
                        dx * dx + dy * dy
                    };
                    if self.game.cities.iter().any(|c| {
                        c.owner != NONE
                            && self.flags[c.pos as usize] & 24 == 24
                            && near(c.pos) < 180 * 180
                    }) || self.game.units.iter().any(|u| {
                        u.owner != NONE
                            && self.flags[u.pos as usize] & 24 == 24
                            && near(u.pos) < 85 * 85
                    }) {
                        continue;
                    }
                }
                let size = 118 + ((r >> 24) & 63u32) as u16;
                let id = ((r >> 21) % 6) as u8;
                add(Obj {
                    x: x as u16,
                    y: y as u16,
                    size,
                    id,
                    hp: 0,
                    dim: state & 16 == 0,
                });
            }
        }
    }
}
pub struct Frame<'a> {
    game: &'a Game,
    view: View,
    flags: [u8; CELLS],
    objects: [Obj; CAP],
    count: usize,
    layers: Layers,
    cached_band: i32,
    cached_width: usize,
    seed: u32,
    paths: [u8; CELLS],
    phase: u32,
    motion: Option<(&'a Motion, u16)>,
}
impl<'a> Frame<'a> {
    pub fn new(game: &'a Game, view: View) -> Self {
        Self::animated(game, view, 0)
    }
    /// Tick is an external 10 Hz visual clock. Never changes simulation or saves.
    pub fn animated(game: &'a Game, view: View, phase: u32) -> Self {
        let flags = visibility(game, &view);
        let seed = (game.seed ^ (game.seed >> 32)) as u32;
        let paths = waterways::networks(game, &flags, seed);
        Self {
            game,
            view,
            flags,
            objects: [Obj::default(); CAP],
            count: 0,
            layers: Layers::NONE,
            cached_band: i32::MIN,
            cached_width: 0,
            seed,
            paths,
            phase,
            motion: None,
        }
    }
    /// Reuse the same frame scratch and path/visibility data for animation-only
    /// refreshes. Reconstruct after any game or camera change.
    pub fn set_phase(&mut self, phase: u32) {
        self.phase = phase;
    }
    /// Update interpolation without reconstructing terrain/networks.
    pub fn set_motion_progress(&mut self, progress: u16) {
        if let Some((m, _)) = self.motion {
            self.motion = Some((m, progress.min(256)));
            self.cached_band = i32::MIN;
        }
    }
    /// Progress 0..=256. Only still-identifiable, adjacent, visible units tween.
    pub fn with_motion(mut self, motion: &'a Motion, progress: u16) -> Self {
        self.motion = Some((motion, progress.min(256)));
        self
    }
    /// Four river bits and four road bits per cell; unknown cells are masked.
    pub fn path_mask(&self, p: u16) -> u8 {
        self.flags
            .get(p as usize)
            .filter(|f| **f & 8 != 0)
            .map_or(0, |_| self.paths[p as usize])
    }
    fn prepare(&mut self, band: i32, width: usize, n: i32) {
        self.count = 0;
        self.cached_band = band;
        self.cached_width = width;
        let b0 = band * 128;
        let b1 = b0 + 127;
        let x0 = self.view.x as i32 * 256;
        let x1 = x0 + (width as i32 * 256 + n - 1) / n;
        let area = Area {
            x0,
            x1,
            y0: b0,
            y1: b1,
        };
        let world = World {
            game: self.game,
            flags: &self.flags,
            paths: &self.paths,
            seed: self.seed,
        };
        let (objects, count) = (&mut self.objects, &mut self.count);
        let mut add = |o: Obj| {
            if *count < CAP && area.touches(o) {
                objects[*count] = o;
                *count += 1;
            }
        };
        // Reserve space for gameplay entities before scenery, regardless of density.
        world.cities(&mut add);
        world.units(self.motion, &mut add);
        world.deposits(area, &mut add);
        world.trees(area, &mut add);
        // Stable painter order by actual world anchor; bounded insertion sort.
        for i in 1..self.count {
            let a = self.objects[i];
            let mut j = i;
            while j > 0 && self.objects[j - 1].key() > a.key() {
                self.objects[j] = self.objects[j - 1];
                j -= 1
            }
            self.objects[j] = a;
        }
    }
    pub fn scanline(&mut self, y: usize, row: &mut [u32]) {
        let n = self.view.tile.clamp(8, 32) as i32;
        let wy = self.view.y as i32 * 256 + (y as i32 * 256 + 128) / n;
        let band = wy.div_euclid(128);
        if self.cached_band != band || self.cached_width != row.len() {
            self.prepare(band, row.len(), n)
        }
        for (i, c) in row.iter_mut().enumerate() {
            let wx = self.view.x as i32 * 256 + (i as i32 * 256 + 128) / n;
            let d = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5][(y & 3) * 4 + (i & 3)];
            *c = ground(
                &mut self.layers,
                &self.flags,
                self.seed,
                wx,
                wy,
                d,
                self.phase,
            );
            if let Some(p) = pos(wx.div_euclid(256), wy.div_euclid(256)) {
                let mask = self.paths[p as usize];
                if mask != 0 && self.flags[p as usize] & 8 != 0 {
                    *c = waterways::paint(
                        *c,
                        mask,
                        self.flags[p as usize],
                        self.seed,
                        wx,
                        wy,
                        self.phase,
                        d,
                    );
                }
            }
        }
        cloud_layer(row, self.view, wy, n, self.seed, self.phase, true);
        for o in self.objects[..self.count].iter().copied() {
            sprite(
                row,
                o,
                &self.view,
                y as i32,
                (n, Scale::new(n)),
                &self.flags,
                self.phase,
            );
        }
        cloud_layer(row, self.view, wy, n, self.seed, self.phase, false);
        if !self.view.observer {
            for (i, c) in row.iter_mut().enumerate() {
                let wx = self.view.x as i32 * 256 + (i as i32 * 256 + 128) / n;
                let f = fog_weight(&self.flags, wx, wy);
                if f < 64 {
                    *c = blend(rgb(20, 39, 51), *c, f);
                }
            }
        }
        ring(row, &self.view, y as i32, n);
    }
}
fn ring(row: &mut [u32], view: &View, y: i32, n: i32) {
    // Selection is a ground ring, not a tile border. Faction colors remain on models.
    for p in [Some(view.cursor), view.selected].into_iter().flatten() {
        if p as usize >= CELLS {
            continue;
        }
        let (x, yy) = xy(p);
        let cx = (x - view.x as i32) * n + n / 2;
        let cy = (yy - view.y as i32) * n + n * 3 / 5;
        let a = (n * 40 / 100).max(3);
        let b = (n * 24 / 100).max(2);
        let dy = y - cy;
        if dy.abs() <= b + 1 {
            for ix in (cx - a - 1).max(0)..(cx + a + 2).min(row.len() as i32) {
                let dx = ix - cx;
                let q = dx * dx * b * b + dy * dy * a * a;
                let rr = a * a * b * b;
                if (q - rr).abs() < rr / 4 {
                    row[ix as usize] = blend(row[ix as usize], rgb(255, 229, 155), 45)
                }
            }
        }
    }
}
/// Sparse drifting cumulus groups, composited as soft ellipses on the scanline.
/// Moving in world coordinates; no cloud texture, framebuffer or transient heap.
fn cloud_layer(row: &mut [u32], view: View, wy: i32, n: i32, seed: u32, phase: u32, shadow: bool) {
    const CELL: i32 = 1536;
    let drift = ((phase as u64 * 7) % (CELL as u64 * 64)) as i32;
    let scale = Scale::new(n);
    let x0 = view.x as i32 * 256;
    let x1 = x0 + (row.len() as i32 * 256 + 255) / n;
    let sy = if shadow { 170 } else { 0 };
    let sx = if shadow { 220 } else { 0 };
    for j in (wy - sy - 500).div_euclid(CELL)..=(wy - sy + 500).div_euclid(CELL) {
        for i in (x0 - drift - sx - 650).div_euclid(CELL)..=(x1 - drift - sx + 650).div_euclid(CELL)
        {
            let r = h32(seed ^ 0xc10d, i.rem_euclid(64), j);
            if r & 3 != 0 {
                continue;
            }
            let cx = i * CELL + drift + sx + ((r >> 4) & 511) as i32;
            let cy = j * CELL + sy + ((r >> 13) & 511) as i32;
            for (dx, dy, rx, ry) in [(-150, 35, 210, 95), (0, -25, 250, 139), (178, 20, 200, 89)] {
                let dy = wy - cy - dy;
                if dy.abs() >= ry {
                    continue;
                }
                let a = cx + dx;
                let lo = ((a - rx - x0) * n / 256).max(0);
                let hi = ((a + rx - x0) * n / 256 + 1).min(row.len() as i32);
                let qy = dy * dy * 256 / (ry * ry);
                // Exact for the squares met here, below 2^24 over at most 2^16.
                let inverse = ((1u64 << 40) / (rx * rx) as u64 + 1) as u64;
                for k in lo..hi {
                    let dx = x0 + scale.at(k) - a;
                    let q = ((dx * dx * 256) as u64 * inverse >> 40) as i32 + qy;
                    if q >= 256 {
                        continue;
                    }
                    let opacity = smooth(256 - q) * (if shadow { 12 } else { 30 }) / 256;
                    let tint = if shadow {
                        rgb(43, 76, 91)
                    } else if dy < 0 {
                        rgb(241, 251, 247)
                    } else {
                        rgb(182, 207, 213)
                    };
                    row[k as usize] = blend(row[k as usize], tint, opacity);
                }
            }
        }
    }
}

pub fn scanline(g: &Game, v: View, y: usize, row: &mut [u32]) {
    Frame::new(g, v).scanline(y, row)
}
