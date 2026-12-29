//! Textures of the road, the land and the rock, made when a race is built, and their colours under the light of the race.
//!
//! The engine's `surface` gives each texel a row of a `Tones` table by the light at the corners. Here the rows say how far
//! away a pixel is: row 63 is the colour itself, row 0 is the colour of the fog. The light of the sun is put into the colours
//! instead, in three tables for land that faces the sun more or less.
use sc_3d::lit::{Relief, Tones, COLOURS, LEVEL};
use sc_3d::Palette;

/// Texels across a texture (all are 128 wide).
pub const WIDE: usize = 128;
/// Light classes of the land.
pub const CLASSES: usize = 3;
/// The fog row of a texel nearest the camera.
const CLEAR: i32 = 63;

pub type Colours = [[u8; 3]; COLOURS];

pub struct Skin {
    /// Half the road: u 0 is the outer edge of the kerb, 128 the middle of the road; v 0..64 one sample, 64..128 the next.
    pub road: [u16; WIDE * 128],
    pub ground: [u16; WIDE * 128],
    /// 128 x 32, its rows go up the rock.
    pub rock: [u16; WIDE * 32],
    pub road_cols: Colours,
    pub ground_cols: Colours,
    pub rock_cols: Colours,
    pub road_t: Tones,
    pub ground_t: [Tones; CLASSES],
    pub rock_t: [Tones; CLASSES],
}

/// What the land of a place looks like.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Land {
    Grass,
    Sand,
    Slabs,
    Snow,
}

fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d) ^ (y as u32).wrapping_mul(0x1656_67b1) ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

/// Smooth noise 0..255 that repeats every `wide` x `high` texels; `cell` divides both.
fn noise(x: i32, y: i32, cell: i32, wide: i32, high: i32, seed: u32) -> i32 {
    let (cx, cy) = (wide / cell, high / cell);
    let (ix, iy) = (x.div_euclid(cell), y.div_euclid(cell));
    let (fx, fy) = (x.rem_euclid(cell) * 256 / cell, y.rem_euclid(cell) * 256 / cell);
    let ease = |t: i32| t * t * (768 - 2 * t) / 65536;
    let (sx, sy) = (ease(fx), ease(fy));
    let at = |i: i32, j: i32| (hash(i.rem_euclid(cx), j.rem_euclid(cy), seed) & 255) as i32;
    let top = at(ix, iy) * (256 - sx) + at(ix + 1, iy) * sx;
    let bottom = at(ix, iy + 1) * (256 - sx) + at(ix + 1, iy + 1) * sx;
    (top * (256 - sy) + bottom * sy) >> 16
}

/// Three octaves of `noise`, 0..255.
fn fbm(x: i32, y: i32, wide: i32, high: i32, seed: u32) -> i32 {
    (noise(x, y, 32, wide, high, seed) * 4 + noise(x, y, 16, wide, high, seed + 1) * 2 + noise(x, y, 8, wide, high, seed + 2)) / 7
}

fn grain(x: i32, y: i32, seed: u32) -> i32 {
    (hash(x, y, seed ^ 0xa5a5) & 255) as i32
}

/// A texel of colour `c` (0..31), flat.
fn texel(c: i32) -> u16 {
    (c.clamp(0, COLOURS as i32 - 1) as u16) << 1
}

fn scale(c: [u8; 3], f: i32) -> [u8; 3] {
    c.map(|v| (v as i32 * f / 256).clamp(0, 255) as u8)
}

fn blend(a: [u8; 3], b: [u8; 3], f: i32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as i32 + (b[i] as i32 - a[i] as i32) * f / 256).clamp(0, 255) as u8)
}

/// `n` colours from `a` to `b` into `out`.
fn ramp(out: &mut [[u8; 3]], a: [u8; 3], b: [u8; 3]) {
    let n = out.len().max(2) as i32;
    for (k, o) in out.iter_mut().enumerate() {
        *o = blend(a, b, k as i32 * 256 / (n - 1));
    }
}

/// The light row of a corner `depth` (Q16) in front of the camera.
pub fn fog_light(depth: i32, near: i32, far: i32) -> i32 {
    let f = ((depth - near) as i64 * CLEAR as i64 / (far - near).max(1) as i64).clamp(0, CLEAR as i64) as i32;
    (CLEAR - f) * LEVEL
}

/// One table: the colours lit by `f` (0..256 of the full light) and `tint`, then fogged towards `fog` row by row.
fn fill(t: &mut Tones, cols: &Colours, f: i32, tint: [i32; 3], fog: [u8; 3]) {
    let lit: [[i32; 3]; COLOURS] = core::array::from_fn(|i| [0, 1, 2].map(|k| ((((cols[i][k] as i32 * f) >> 8) * tint[k]) >> 8).min(255)));
    for (row, out) in t.0.chunks_exact_mut(COLOURS).enumerate() {
        let away = if (row as i32) < CLEAR { (CLEAR - row as i32) * 256 / CLEAR } else { 0 };
        for (o, c) in out.iter_mut().zip(&lit) {
            let ch = |k: usize| (c[k] + ((fog[k] as i32 - c[k]) * away >> 8)) as u8;
            *o = sc_sdk::rgb(ch(0), ch(1), ch(2));
        }
    }
}

impl Skin {
    pub fn road_relief(&self) -> Relief<'_> {
        Relief { px: &self.road, wide: 7, high: 7 }
    }
    pub fn ground_relief(&self) -> Relief<'_> {
        Relief { px: &self.ground, wide: 7, high: 7 }
    }
    pub fn rock_relief(&self) -> Relief<'_> {
        Relief { px: &self.rock, wide: 7, high: 5 }
    }

    /// Textures and colours for a place. `kerb` is how far across half the road the kerb ends and `line` the edge line, in texels.
    pub fn make(&mut self, land: Land, ground: Palette, road: Palette, wet: bool, kerb: i32, line: i32, seed: u32) {
        self.make_road(road, wet, kerb, line, seed);
        self.make_ground(land, ground, seed);
        self.make_rock(land, ground[2], seed);
    }

    /// Asphalt 0..20, worn and dark 20..24, paint 24..28, kerb 28..30 and 30..32.
    fn make_road(&mut self, road: Palette, wet: bool, kerb: i32, line: i32, seed: u32) {
        let cols = &mut self.road_cols;
        ramp(&mut cols[0..20], scale(road[0], 200), blend(road[1], [255; 3], 40));
        ramp(&mut cols[20..24], scale(road[0], 120), scale(road[0], 170));
        ramp(&mut cols[24..28], scale(road[3], 200), road[3]);
        cols[28] = scale(road[2], 215);
        cols[29] = road[2];
        cols[30] = scale(road[3], 215);
        cols[31] = road[3];
        if wet {
            // puddles shine with the sky
            cols[19] = blend(road[1], [200, 210, 225], 150);
            cols[18] = blend(road[1], [170, 180, 196], 110);
        }
        let w = WIDE as i32;
        for v in 0..128 {
            for u in 0..w {
                let n = fbm(u, v, w, 128, seed);
                let g = grain(u, v, seed);
                let first = v < 64;
                let c = if u < kerb {
                    // a dark gap between the blocks of the kerb, and the stripe itself
                    if v % 64 < 2 || u >= kerb - 1 { 20 } else { (if first { 29 } else { 31 }) - (g < 24) as i32 }
                } else if u < line {
                    if g < 10 { 15 } else { 26 + (n * 2 / 256) }
                } else if u >= w - 3 && first && (2..62).contains(&v) {
                    if g < 10 { 14 } else { 26 + (n * 2 / 256) }
                } else {
                    // two worn lanes where the wheels run, cracks here and there
                    let lane = { let d = (u - 52).abs().min((u - 98).abs()); if d < 9 { 3 - d / 3 } else { 0 } };
                    let mut c = n * 14 / 256 + (g & 7) - 3 - lane;
                    if wet && n > 186 { c = 18 + (g & 1) as i32; }
                    if g > 252 { 20 + (g & 3) as i32 } else if c < 0 { 20 + (g & 1) as i32 } else { c.min(17) }
                };
                self.road[v as usize * WIDE + u as usize] = texel(c);
            }
        }
    }

    fn make_ground(&mut self, land: Land, g: Palette, seed: u32) {
        let cols = &mut self.ground_cols;
        match land {
            Land::Grass => {
                ramp(&mut cols[0..24], scale(g[1], 150), blend(g[0], [230, 230, 120], 60));
                ramp(&mut cols[24..29], scale(g[3], 170), g[3]);
                cols[29] = [236, 230, 120];
                cols[30] = [240, 240, 236];
                cols[31] = [200, 120, 180];
            }
            Land::Sand => {
                ramp(&mut cols[0..24], scale(g[1], 170), blend(g[3], [255, 230, 190], 60));
                ramp(&mut cols[24..32], scale(g[2], 140), scale(g[2], 220));
            }
            Land::Slabs => {
                ramp(&mut cols[0..24], scale(g[1], 180), blend(g[0], [255; 3], 30));
                ramp(&mut cols[24..28], scale(g[1], 110), scale(g[1], 150));
                ramp(&mut cols[28..32], scale(g[2], 160), g[2]);
            }
            Land::Snow => {
                ramp(&mut cols[0..28], blend(g[1], [120, 140, 190], 70), g[0]);
                ramp(&mut cols[28..31], g[0], [255; 3]);
                cols[31] = [255; 3];
            }
        }
        let w = WIDE as i32;
        for v in 0..128 {
            for u in 0..w {
                let n = fbm(u, v, w, 128, seed + 7);
                let big = noise(u, v, 64, w, 128, seed + 11);
                let g = grain(u, v, seed + 3);
                let c = match land {
                    Land::Grass => {
                        // tufts: noise along the rows makes blades
                        let blade = grain(u, v / 3, seed + 5) & 7;
                        if big > 190 && n > 150 { 24 + ((g >> 2) & 3) as i32 } else if g > 252 { 29 + (g & 1) as i32 * 2 } else if g == 251 { 30 } else { (n * 16 / 256 + blade as i32 * 2 - 3 + (big - 128) / 32).clamp(0, 23) }
                    }
                    Land::Sand => {
                        // ripples across, a few stones
                        let wave = noise(u + v / 2, v * 4, 16, w, 512, seed + 9);
                        if g > 248 { 24 + (g & 7) as i32 } else { (n * 14 / 256 + wave * 8 / 256 + (g & 3) as i32 - 2).clamp(0, 23) }
                    }
                    Land::Slabs => {
                        let (su, sv) = (u % 32, (v + (u / 32 % 2) * 16) % 32);
                        if su == 0 || sv == 0 { 24 + (g & 3) as i32 } else if n > 200 && big > 170 { 28 + (g & 3) as i32 } else { (n * 12 / 256 + (g & 7) as i32 - 2 + (hash(u / 32, (v + (u / 32 % 2) * 16) / 32, seed) & 7) as i32).clamp(0, 23) }
                    }
                    Land::Snow => {
                        if g > 252 { 31 } else if g > 248 { 28 + (g & 3) as i32 % 3 } else { (n * 22 / 256 + (big - 128) / 24 + (g & 3) as i32).clamp(0, 27) }
                    }
                };
                self.ground[v as usize * WIDE + u as usize] = texel(c);
            }
        }
    }

    /// Bands of stone, rows go up.
    fn make_rock(&mut self, land: Land, stone: [u8; 3], seed: u32) {
        let base = if land == Land::Snow { [130, 132, 142] } else { stone };
        ramp(&mut self.rock_cols[0..28], scale(base, 120), blend(base, [255; 3], 50));
        ramp(&mut self.rock_cols[28..32], scale(base, 80), scale(base, 100));
        if land == Land::Snow {
            ramp(&mut self.rock_cols[24..28], [220, 226, 236], [248, 250, 255]);
        }
        let w = WIDE as i32;
        for v in 0..32 {
            for u in 0..w {
                let n = fbm(u, v * 4, w, 128, seed + 21);
                let bend = noise(u, 0, 32, w, 32, seed + 23) / 24;
                let band = (hash((v + bend).rem_euclid(32) / 4, 0, seed + 25) & 7) as i32;
                let g = grain(u, v, seed + 27);
                let c = if (v + bend).rem_euclid(32) % 4 == 0 && g < 160 { 28 + (g & 3) as i32 } else { (band * 2 + n * 12 / 256 + (g & 3) as i32).clamp(0, 23) };
                let c = if land == Land::Snow && n > 170 { 24 + (g & 3) as i32 } else { c };
                self.rock[v as usize * WIDE + u as usize] = texel(c);
            }
        }
    }

    /// Tables for the light of the race: `road` and `levels` as 0..256 of the full light, with `tint` and the fog colour.
    pub fn light(&mut self, road: i32, levels: [i32; CLASSES], tint: [i32; 3], fog: [u8; 3]) {
        fill(&mut self.road_t, &self.road_cols, road, tint, fog);
        for k in 0..CLASSES {
            fill(&mut self.ground_t[k], &self.ground_cols, levels[k], tint, fog);
            fill(&mut self.rock_t[k], &self.rock_cols, levels[k], tint, fog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_repeats_at_its_period() {
        for (x, y) in [(0, 0), (5, 77), (100, 3)] {
            assert_eq!(fbm(x, y, 128, 128, 9), fbm(x + 128, y - 128, 128, 128, 9));
            assert_eq!(noise(x, y, 16, 128, 512, 4), noise(x + 128, y + 512, 16, 128, 512, 4));
        }
    }

    #[test]
    fn rows_go_from_the_fog_to_the_colour() {
        let mut t = Tones([0; 128 * COLOURS]);
        let cols = [[200, 100, 50]; COLOURS];
        fill(&mut t, &cols, 256, [256; 3], [10, 20, 30]);
        assert_eq!(t.0[0], sc_sdk::rgb(10, 20, 30));
        assert_eq!(t.0[CLEAR as usize * COLOURS], sc_sdk::rgb(200, 100, 50));
        assert_eq!(fog_light(0, 1 << 16, 9 << 16), CLEAR * LEVEL);
        assert_eq!(fog_light(20 << 16, 1 << 16, 9 << 16), 0);
    }
}
