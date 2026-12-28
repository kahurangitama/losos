//! Seven scenes. Each shows a part of the engine and takes a `load`: how much of that part is in the picture. The app raises the load until a
//! picture takes 1/30 of a second.
use crate::art::{self, BONE, CIRCLE, CLOTH, DETAIL, GLOWING, METAL, ROUND, SKINS, STONY, WOOD};
use sc_3d::lit::{Corner, Detail, Edge, Lamp, Lum, Mood, Paint, Ramp, Solid, Tones, LEVEL};
use sc_3d::mesh::mulq;
use sc_3d::{Axis, Camera, Engine, Mat, Mesh, Palette};

/// Thousandths of a unit.
pub const fn q(thousandth: i32) -> i32 {
    (thousandth as i64 * 65536 / 1000) as i32
}
const ONE: i32 = 1 << 16;
type Rgb = [u8; 3];

const FIRE: usize = 0;
pub const BLUE: usize = 1;
const GOLD: usize = 2;
const VIOLET: usize = 3;
const SHINES: usize = 4;
const RAMPS: usize = 48;

/// The parts that the time of a picture is split into.
pub const CLEAR: usize = 0;
pub const GROUND: usize = 1;
pub const MODELS: usize = 2;
pub const LIGHTS: usize = 3;
pub const SCREEN: usize = 4;
pub const PARTS: usize = 5;

/// Adds up where the time goes. One picture says little, for the clock has whole milliseconds; the sum over many is right.
pub struct Meter<'a> {
    pub now: &'a dyn Fn() -> u32,
    pub last: u32,
    pub sum: [u32; PARTS],
}
impl<'a> Meter<'a> {
    pub fn new(now: &'a dyn Fn() -> u32) -> Self {
        Meter { now, last: now(), sum: [0; PARTS] }
    }
    /// The time since the last mark belongs to `part`.
    pub fn mark(&mut self, part: usize) {
        let t = (self.now)();
        self.sum[part] += t.wrapping_sub(self.last);
        self.last = t;
    }
}

pub struct About {
    pub name: &'static str,
    /// What of the engine it shows.
    pub what: [&'static str; 2],
    /// What the load counts.
    pub load: &'static str,
    pub least: i32,
    pub most: i32,
}
pub const SCENES: usize = 7;
pub const ABOUT: [About; SCENES] = [
    About { name: "LOW-POLY WORLD", what: ["FLAT POLYGONS - FREE CAMERA", "SUN - FOG - DEPTH BUFFER - DECALS"], load: "TREES", least: 1, most: 400 },
    About { name: "STONE HALL", what: ["TEXTURES WITH RELIEF", "MOVING LAMPS LIGHT EACH PIXEL"], load: "LAMPS", least: 1, most: 64 },
    About { name: "COURTYARD", what: ["TEXTURES UNDER A FREE CAMERA", "TRUE PERSPECTIVE - DEPTH BUFFER"], load: "BLOCKS", least: 1, most: 60 },
    About { name: "ARMY", what: ["ROUND MODELS - FREE CAMERA", "TWO LAMPS - HIGHLIGHT - RIM LIGHT"], load: "KNIGHTS", least: 1, most: 60 },
    About { name: "SHADOWS", what: ["TRUE SHADOWS OF ALL MODELS", "FROM A LAMP THAT FLIES AROUND"], load: "THINGS", least: 1, most: 90 },
    About { name: "FIRE AND GLASS", what: ["COMPUTED FLAME - ADDED LIGHT", "HALF TRANSPARENT MODELS"], load: "LIGHTS", least: 4, most: 800 },
    About { name: "ALL AT ONCE", what: ["RELIEF - LAMPS - KNIGHTS - SHADOWS", "FIRE - GHOSTS - CRYSTALS - SPARKS"], load: "LEVEL", least: 1, most: 60 },
];

const COLS: usize = 13;
const ROWS: usize = 25;
const TEXELS: i32 = 32;
const LAMPS: usize = 64;

/// All that the scenes need besides the engine. All-zero until `build`.
pub struct Stage {
    pub tones: [Tones; 2],
    place: usize,
    pub ramps: [Ramp; RAMPS],
    keys: [u32; RAMPS],
    next: usize,
    pub shines: [Ramp; SHINES],
    flame: Detail,
    burnt: i32,
    noise: u32,
    floor: [[Lum; COLS]; ROWS],
    sides: [[[Lum; 4]; 2]; ROWS],
    fires: [Fire; LAMPS],
    /// Length for the square of a length, both in 1/256 units; index in steps of 2048.
    len: [u16; 2048],
    /// For `speed`: a flat square, and a ball of small triangles.
    pub board: Mesh,
    pub ball: Mesh,
    ground: Mesh,
    path: Mesh,
    trunk: Mesh,
    crown: Mesh,
    top: Mesh,
    house: Mesh,
    roof: Mesh,
    ring: Mesh,
}

const MOOD: Mood = Mood { cold: [120, 150, 240], warm: [292, 262, 214] };
const HOT: Mood = Mood { cold: [190, 90, 130], warm: [300, 252, 206] };

/// Something that shines: place, reach, strength (256 = full).
#[derive(Clone, Copy, Default)]
struct Fire {
    p: [i32; 3],
    reach: i32,
    power: i32,
}
/// A side of the stones: outwards, and along u and v of its texture.
struct Side([[i32; 3]; 3]);
const FLOOR: Side = Side([[0, 1, 0], [1, 0, 0], [0, 0, -1]]);
const LEFT: Side = Side([[1, 0, 0], [0, 0, 1], [0, -1, 0]]);
const RIGHT: Side = Side([[-1, 0, 0], [0, 0, -1], [0, -1, 0]]);

const FRONT: Side = Side([[0, 0, -1], [1, 0, 0], [0, -1, 0]]);
const BACK: Side = Side([[0, 0, 1], [-1, 0, 0], [0, -1, 0]]);

/// Light of the fires at `p` on a side.
fn light(fires: &[Fire], len: &[u16; 2048], p: [i32; 3], side: &Side, ambient: i32) -> Lum {
    let mut o = Lum { l: ambient * LEVEL, u: 0, v: 0 };
    for f in fires {
        let d = [0, 1, 2].map(|i| (f.p[i] - p[i]) >> 8);
        let (far, r) = (d[0] * d[0] + d[2] * d[2], f.reach >> 8);
        if far >= r * r {
            continue;
        }
        let t = 256 - (far >> 4) * 256 / (r * r >> 4).max(1);
        let a = (((t * t >> 8) * 200 + t * 56) >> 8) * f.power >> 8;
        let n = len[((far + d[1] * d[1]) >> 11).clamp(0, 2047) as usize] as i32;
        let to = |n1: &[i32; 3]| (d[0] * n1[0] + d[1] * n1[1] + d[2] * n1[2]) * 256 / n.max(1);
        let straight = to(&side.0[0]);
        if straight <= 0 {
            continue;
        }
        o.l += a * (70 + (186 * straight >> 8)) * 220 >> 8;
        o.u += a * to(&side.0[1]) >> 6;
        o.v += a * to(&side.0[2]) >> 6;
    }
    o
}

/// The hall of the scenes 1 and 6.
struct Hall {
    /// Half of its width, in half units.
    half: i32,
    high: i32,
    ambient: i32,
    /// Corners of light into the depth, two a unit.
    rows: usize,
}

impl Stage {
    pub fn build(&mut self, e: &mut Engine) {
        for (i, l) in self.len.iter_mut().enumerate() {
            *l = sc_3d::isqrt((i as u64) * 2048 + 1024) as u16;
        }
        for (r, [a, b, c]) in self.shines.iter_mut().zip([
            [[120, 22, 0], [250, 110, 14], [255, 226, 130]],
            [[0, 30, 90], [40, 130, 240], [220, 246, 255]],
            [[70, 44, 0], [220, 160, 40], [255, 246, 190]],
            [[50, 0, 80], [160, 50, 220], [244, 210, 255]],
        ]) {
            r.shine(a, b, c);
        }
        self.noise = 0x1357_9bdf;
        (0..60).for_each(|_| self.burn());
        self.place = usize::MAX;
        self.enter(0);
        let (p, tr) = (&mut e.pool, &e.trig);
        self.board = p.boxm(q(3000), q(3000), q(1), [0; 6]);
        self.ball = p.sphere(tr, 20, 14, q(500));
        self.ground = p.floor(20, q(1600));
        self.path = p.grid(1, 14, q(1600), q(-800), q(-11200), 0, [2, 3], 0);
        self.trunk = p.cylinder(tr, Axis::Y, q(130), q(600), 5, [0, 0]);
        self.crown = p.cone(tr, q(700), q(1100), 7, [1, 2]);
        self.top = p.cone(tr, q(520), q(900), 7, [3, 2]);
        self.house = p.boxm(q(700), q(500), q(600), [0, 0, 0, 0, 1, 1]);
        self.roof = p.cone(tr, q(1150), q(800), 4, [2, 2]);
        self.ring = p.torus(tr, 18, 9, q(1000), q(330));
    }

    fn enter(&mut self, place: usize) {
        if self.place != place {
            self.place = place;
            for (t, s) in self.tones.iter_mut().zip(&SKINS[place]) {
                t.fill(&s.colours, GLOWING, [&MOOD, &HOT][place]);
            }
        }
    }

    /// Ramps of four colours. A colour is mixed once and kept.
    pub fn mix(&mut self, c: [Rgb; 4]) -> [usize; 4] {
        c.map(|c| {
            let key = 1 << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
            self.keys.iter().position(|&k| k == key).unwrap_or_else(|| {
                let n = self.next;
                self.next = (n + 1) % RAMPS;
                self.keys[n] = key;
                self.ramps[n].fill(c, &MOOD);
                n
            })
        })
    }

    /// One step of the flame: heat rises, spreads and dies away.
    fn burn(&mut self) {
        let mut r = self.noise;
        let mut next = || {
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            r
        };
        for x in 0..64usize {
            let side = (x as i32 - 32).abs();
            self.flame[63 * 64 + x] = (136 - side * side / 6 - (next() & 31) as i32).clamp(0, 127) as i8;
        }
        for y in 0..63usize {
            let mut k = 0;
            for x in 1..63usize {
                k = if x & 7 == 1 { next() } else { k >> 3 };
                let from = (y + 1) * 64 + x + (k & 1) as usize - (k >> 1 & 1) as usize;
                let below = self.flame[from] as i32 * 2 + self.flame[(y + 1) * 64 + x] as i32 + self.flame[((y + 2).min(63)) * 64 + x] as i32;
                self.flame[y * 64 + x] = ((below >> 2) - (k >> 2 & 3) as i32 - (y & 1) as i32).max(0) as i8;
            }
        }
        self.noise = r;
    }
    fn burn_until(&mut self, time: i32) {
        if (time - self.burnt).abs() > 30 {
            self.burnt = time;
            self.burn();
        }
    }

    /// Draw the scene `n` at `time` ms.
    pub fn draw(&mut self, n: usize, e: &mut Engine, time: i32, load: i32, m: &mut Meter) {
        self.burn_until(time);
        (e.fog_near, e.fog_far, e.ambient, e.horizon) = (6 * ONE, 22 * ONE, 72, 140);
        match n {
            0 => self.world(e, time, load, m),
            1 => self.stones(e, time, load, m),
            2 => self.yard(e, time, load, m),
            3 => self.army(e, time, load, m),
            4 => self.shadows(e, time, load, m),
            5 => self.fire(e, time, load, m),
            _ => self.all(e, time, load, m),
        }
    }

    // ---- flat polygons

    fn world(&mut self, e: &mut Engine, time: i32, load: i32, m: &mut Meter) {
        (e.sky_top, e.sky_horizon) = ([58, 96, 190], [246, 196, 160]);
        (e.fog_near, e.fog_far) = (9 * ONE, 24 * ONE);
        e.light = [9300, 9300, -9700];
        e.begin_frame(&orbit(e, time / 7, q(10500), q(3600), -190));
        m.mark(CLEAR);
        e.draw(&self.ground, &Mat::IDENT, &[[112, 158, 74], [100, 146, 68], [0; 3], [0; 3]]);
        e.draw_decal(&self.path, &Mat::IDENT, &[[0; 3], [0; 3], [196, 170, 120], [182, 156, 110]]);
        m.mark(GROUND);
        const LEAVES: [Palette; 4] = [
            [[110, 74, 48], [60, 132, 62], [40, 90, 46], [84, 160, 70]],
            [[110, 74, 48], [214, 120, 44], [150, 80, 36], [238, 158, 60]],
            [[96, 70, 52], [38, 110, 84], [26, 76, 60], [56, 140, 100]],
            [[120, 84, 56], [196, 70, 58], [130, 48, 44], [226, 104, 72]],
        ];
        for i in 0..load {
            let (x, z) = sunflower(e, i, q(780), q(2300));
            // the path is free
            let x = if x.abs() < q(1300) { x + if x < 0 { -q(1300) } else { q(1300) } } else { x };
            let turn = Mat::rot_y(&e.trig, i * 700);
            if i % 9 == 4 {
                e.draw(&self.house, &turn.at([x, q(500), z]), &[[236, 222, 196], [210, 190, 160], [0; 3], [0; 3]]);
                e.draw(&self.roof, &turn.mul(&Mat::rot_y(&e.trig, 512)).at([x, q(1000), z]), &[[176, 64, 52]; 4]);
                continue;
            }
            let c = &LEAVES[i as usize * 5 % 4];
            e.draw(&self.trunk, &turn.at([x, 0, z]), c);
            e.draw(&self.crown, &turn.at([x, q(500), z]), c);
            e.draw(&self.top, &turn.at([x, q(1150), z]), c);
        }
        let turn = Mat::rot_y(&e.trig, time / 3).mul(&Mat::rot_x(&e.trig, time / 2));
        e.draw(&self.ring, &turn.at([0, q(1900), 0]), &[[250, 200, 70], [230, 90, 60], [0; 3], [0; 3]]);
        e.draw(&self.ball, &turn.at([0, q(1900), 0]), &[[80, 170, 240], [240, 240, 250], [0; 3], [0; 3]]);
        m.mark(MODELS);
    }

    // ---- stones

    /// Floor and walls from the camera on. `under` is drawn on the floor, before the walls.
    fn hall(&mut self, e: &mut Engine, cam: &Camera, h: &Hall, fires: usize, mut under: impl FnMut(&mut Self, &mut Engine), m: &mut Meter) {
        let step = ONE / 2;
        let first = (cam.pos[2] + q(100)).div_euclid(step);
        let z = |j: usize| (first + j as i32) * step;
        let cols = (2 * h.half + 1) as usize;
        let x0 = -h.half * step;
        let fires = &self.fires[..fires];
        let rows = h.rows.min(ROWS);
        for j in 0..rows {
            // it gets lost in the dark
            let k = (rows - 1 - j).min(6) as i32 * 42;
            let dim = |l: Lum, k: i32| Lum { l: (l.l >> 4) * k >> 4, u: l.u * k >> 8, v: l.v * k >> 8 };
            for i in 0..cols {
                let corner = if i == 0 || i == cols - 1 { 190 } else { 256 };
                self.floor[j][i] = dim(light(fires, &self.len, [x0 + i as i32 * step, 0, z(j)], &FLOOR, h.ambient), k * corner >> 8);
            }
            for (s, side) in [&LEFT, &RIGHT].into_iter().enumerate() {
                let x = if s == 0 { x0 } else { -x0 };
                for b in 0..4 {
                    self.sides[j][s][b] = dim(light(fires, &self.len, [x, h.high * b as i32 / 3, z(j)], side, h.ambient), if b == 0 { k * 170 >> 8 } else { k });
                }
            }
        }
        let skins = &SKINS[self.place];
        for j in (0..rows - 1).rev() {
            let edge = |j: usize| (z(j), -((first + j as i32) * TEXELS / 2) << 16);
            let ((za, va), (zb, vb)) = (edge(j + 1), edge(j));
            let (far, near) = (Edge { y: 0, z: za, v: va, light: &self.floor[j + 1][..cols] }, Edge { y: 0, z: zb, v: vb, light: &self.floor[j][..cols] });
            e.strip(x0, step, TEXELS / 2, 0, &far, &near, u64::MAX, &skins[0].relief(), &self.tones[0], false);
        }
        m.mark(GROUND);
        under(self, e);
        m.mark(LIGHTS);
        for j in (0..rows - 1).rev() {
            for s in 0..2 {
                let x = if s == 0 { x0 } else { -x0 };
                // not on the screen yet
                if (z(j + 1) - cam.pos[2]) as i64 * 3 < x.abs() as i64 * 2 {
                    continue;
                }
                for b in 0..3 {
                    let c = |a: usize, b: usize| {
                        let along = (first + (j + a) as i32) * TEXELS / 2;
                        Corner { p: [x, h.high * b as i32 / 3, z(j + a)], u: if s == 0 { along } else { -along } << 16, v: (h.high >> 8) * (3 - b as i32) / 3 * TEXELS << 8, light: self.sides[j + a][s][b] }
                    };
                    e.relief(&[c(0, b + 1), c(1, b + 1), c(1, b), c(0, b)], &skins[1].relief(), &self.tones[1]);
                }
            }
        }
        m.mark(GROUND);
    }

    fn stones(&mut self, e: &mut Engine, time: i32, load: i32, m: &mut Meter) {
        self.enter(1);
        (e.sky_top, e.sky_horizon) = ([0; 3], [0; 3]);
        let cam = Camera { pos: [e.trig.sin(time / 5) * 2, q(1500), mulq(time * 64, ONE / 4)], yaw: 0, pitch: -190 };
        e.begin_frame(&cam);
        m.mark(CLEAR);
        let n = load.min(LAMPS as i32);
        for i in 0..n {
            let a = time * (2 + i % 3) / 5 + i * 1500;
            let deep = q(2600) + i * q(7800) / n.max(3);
            self.fires[i as usize] = Fire { p: [e.trig.sin(a) * 7, q(850) + e.trig.sin(a * 2 + i * 400) * 2, cam.pos[2] + deep + e.trig.cos(a) * 3], reach: q(3300), power: if n > 6 { 256 * 6 / n + 60 } else { 256 } };
        }
        self.hall(e, &cam, &Hall { half: 4, high: q(2700), ambient: 4, rows: ROWS }, n as usize, |_, _| {}, m);
        for f in &self.fires[..n as usize] {
            e.flare(f.p, [q(420); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.shines[FIRE], -14);
        }
        m.mark(LIGHTS);
    }

    /// A piece of a wall: its middle on the ground, half of its width, its height. Seen from where `side` looks to.
    fn piece(&self, e: &mut Engine, side: &Side, at: [i32; 3], half: i32, high: i32, fires: usize) {
        let [_, along, _] = side.0;
        let c = |k: i32, y: i32| {
            let p = [at[0] + along[0] * half * k, y, at[2] + along[2] * half * k];
            let mut light = light(&self.fires[..fires], &self.len, p, side, 7);
            if y == 0 {
                light.l = light.l * 5 >> 3;
            }
            Corner { p, u: half * (k + 1) * TEXELS, v: (high - y) * TEXELS, light }
        };
        e.surface(&[c(-1, high), c(1, high), c(1, 0), c(-1, 0)], &SKINS[self.place][1].relief(), &self.tones[1]);
    }

    fn yard(&mut self, e: &mut Engine, time: i32, load: i32, m: &mut Meter) {
        self.enter(0);
        (e.sky_top, e.sky_horizon) = ([6, 8, 30], [40, 32, 66]);
        let cam = orbit(e, time / 9, q(6200), q(2300) + e.trig.sin(time / 7) * 3, -210);
        e.begin_frame(&cam);
        m.mark(CLEAR);
        for i in 0..2 {
            let a = time / 3 + i * 2048;
            self.fires[i as usize] = Fire { p: [e.trig.sin(a) * 15, q(2300), e.trig.cos(a) * 15], reach: q(8000), power: 230 };
        }
        // the nearest first: what is behind them is then only asked for its depth
        let mut all = [(0i32, 0i32, 0i32, 0i32); 60];
        let load = load.min(60) as usize;
        for (i, b) in all[..load].iter_mut().enumerate() {
            let (x, z) = sunflower(e, i as i32, q(560), q(300));
            let far = ((x - cam.pos[0]) >> 10).pow(2) + ((z - cam.pos[2]) >> 10).pow(2);
            *b = (far, x, z, q(700 + (i as i32 * 737) % 1500));
        }
        all[..load].sort_unstable();
        for &(_, x, z, high) in &all[..load] {
            let half = q(330);
            if e.hidden([x, high / 2, z], high / 2 + half) {
                continue;
            }
            for (side, d) in [(&LEFT, [1, 0]), (&RIGHT, [-1, 0]), (&FRONT, [0, -1]), (&BACK, [0, 1])] {
                self.piece(e, side, [x + d[0] * half, 0, z + d[1] * half], half, high, 2);
            }
            let c = |a: i32, b: i32| {
                let p = [x + a * half, high, z + b * half];
                Corner { p, u: (a + 1) * half * TEXELS, v: (1 - b) * half * TEXELS, light: light(&self.fires[..2], &self.len, p, &FLOOR, 7) }
            };
            e.surface(&[c(-1, 1), c(1, 1), c(1, -1), c(-1, -1)], &SKINS[0][0].relief(), &self.tones[0]);
        }
        m.mark(MODELS);
        // walls around, and the ground
        const WIDE: i32 = 7;
        for k in 0..WIDE {
            let along = (2 * k + 1 - WIDE) * ONE;
            for (side, x, z) in [(&LEFT, -WIDE * ONE, along), (&RIGHT, WIDE * ONE, along), (&FRONT, along, WIDE * ONE), (&BACK, along, -WIDE * ONE)] {
                self.piece(e, side, [x, 0, z], ONE, q(2000), 2);
            }
        }
        for j in 0..=WIDE as usize {
            for i in 0..=WIDE as usize {
                self.floor[j][i] = light(&self.fires[..2], &self.len, [(2 * i as i32 - WIDE) * ONE, 0, (2 * j as i32 - WIDE) * ONE], &FLOOR, 6);
            }
        }
        for j in 0..WIDE as usize {
            for i in 0..WIDE as usize {
                let c = |a: usize, b: usize| {
                    let p = [(2 * a as i32 - WIDE) * ONE, 0, (2 * b as i32 - WIDE) * ONE];
                    Corner { p, u: p[0] * TEXELS, v: -p[2] * TEXELS, light: self.floor[b][a] }
                };
                e.surface(&[c(i, j + 1), c(i + 1, j + 1), c(i + 1, j), c(i, j)], &SKINS[0][0].relief(), &self.tones[0]);
            }
        }
        m.mark(GROUND);
        for f in &self.fires[..2] {
            e.flare(f.p, [q(500); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.shines[FIRE], 0);
        }
        m.mark(LIGHTS);
    }

    // ---- models

    fn army(&mut self, e: &mut Engine, time: i32, load: i32, m: &mut Meter) {
        (e.sky_top, e.sky_horizon, e.fog_near, e.fog_far, e.ambient) = ([8, 10, 34], [70, 52, 84], 4 * ONE, 17 * ONE, 110);
        e.light = [6000, 14000, -6000];
        // a larger army is seen from farther away
        let wide = (sc_3d::isqrt(load as u64 * 2) as i32).max(1);
        e.begin_frame(&orbit(e, time / 8, q(2700 + wide * 300), q(1500 + wide * 110), -230));
        m.mark(CLEAR);
        e.draw(&self.ground, &Mat::IDENT, &[[70, 64, 84], [58, 54, 74], [0; 3], [0; 3]]);
        m.mark(GROUND);
        let a = time / 3;
        let lamps = [Lamp { at: [e.trig.sin(a) * 18, q(3000), e.trig.cos(a) * 18], power: 88 }, Lamp { at: [q(-6000), q(4000), q(3000)], power: 34 }];
        for i in 0..load {
            let (r, c) = (i / wide, i % wide);
            let rows = (load - 1) / wide;
            let at = [(2 * c - wide.min(load) + 1) * q(480), 0, (2 * r - rows) * q(520)];
            let base = Mat::rot_y(&e.trig, e.trig.sin(time / 6 + r * 300) / 40).at(at);
            let mut f = Figure { e, s: self, base, shadow: None, ambient: 22, lamps, rim: 30, gloss: 0, ghost: false, detail: CLOTH };
            knight(&mut f, i, time);
        }
        m.mark(MODELS);
    }

    // ---- shadows

    fn shadows(&mut self, e: &mut Engine, time: i32, load: i32, m: &mut Meter) {
        self.enter(0);
        (e.sky_top, e.sky_horizon) = ([0; 3], [0; 3]);
        e.begin_frame(&Camera { pos: [0, q(3900), q(-3100)], yaw: 0, pitch: -590 });
        m.mark(CLEAR);
        let a = time / 2;
        let lamp = [e.trig.sin(a) * 9, q(1900) + e.trig.sin(a / 2) * 2, e.trig.cos(a) * 8];
        self.fires[0] = Fire { p: lamp, reach: q(6500), power: 256 };
        let step = ONE / 2;
        for j in 0..ROWS - 4 {
            for i in 0..COLS {
                self.floor[j][i] = light(&self.fires[..1], &self.len, [(i as i32 - 6) * ONE, 0, (j as i32 - 6) * step], &FLOOR, 6);
            }
        }
        for j in (0..ROWS - 5).rev() {
            let edge = |j: usize| Edge { y: 0, z: (j as i32 - 6) * step, v: -(j as i32 * TEXELS / 2) << 16, light: &self.floor[j] };
            e.strip(-6 * ONE, ONE, TEXELS, 0, &edge(j + 1), &edge(j), u64::MAX, &SKINS[0][0].relief(), &self.tones[0], false);
        }
        m.mark(GROUND);
        let lamps = [Lamp { at: lamp, power: 96 }, Lamp { at: [q(1500), q(4000), q(-5000)], power: 24 }];
        for body in [false, true] {
            for i in 0..load {
                let (x, z) = sunflower(e, i, q(if load < 30 { 520 } else { 360 }), 0);
                let base = Mat::rot_y(&e.trig, i * 900 + time / 6).at([x, 0, z]);
                let mut f = Figure { e, s: self, base, shadow: (!body).then_some([lamp[0], lamp[1].max(q(1700)), lamp[2]]), ambient: 14, lamps, rim: 14, gloss: 0, ghost: false, detail: CLOTH };
                thing(&mut f, i);
            }
            m.mark(if body { MODELS } else { LIGHTS });
        }
        e.flare(lamp, [q(700); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.shines[FIRE], 0);
        m.mark(LIGHTS);
    }

    // ---- light and glass

    fn fire(&mut self, e: &mut Engine, time: i32, load: i32, m: &mut Meter) {
        (e.sky_top, e.sky_horizon, e.fog_near, e.fog_far, e.ambient) = ([4, 5, 18], [26, 18, 40], 3 * ONE, 13 * ONE, 90);
        e.light = [0, 16384, 0];
        e.begin_frame(&orbit(e, time / 9, q(3500), q(1700), -200));
        m.mark(CLEAR);
        e.draw(&self.ground, &Mat::IDENT, &[[46, 38, 52], [38, 32, 46], [0; 3], [0; 3]]);
        m.mark(GROUND);
        round(e, [0; 3], q(1800), 0, &DETAIL[ROUND], &self.shines[FIRE], -10);
        round(e, [0; 3], q(1300), time / 2, &DETAIL[CIRCLE], &self.shines[VIOLET], -50);
        m.mark(LIGHTS);
        let lamps = [Lamp { at: [0, q(700), 0], power: 90 }, Lamp { at: [q(-3000), q(4000), q(-3000)], power: 20 }];
        let mut f = Figure { e, s: self, base: Mat::IDENT, shadow: None, ambient: 20, lamps, rim: 8, gloss: 0, ghost: false, detail: STONY };
        for k in 0..7 {
            let a = k * 585;
            let turn = Mat::rot_y(&f.e.trig, a * 3).at([f.e.trig.sin(a) * 5 / 3, 0, f.e.trig.cos(a) * 5 / 3]);
            f.solid(&art::ROCK, &turn, [[134, 122, 116]; 4]);
        }
        for a in [300, 1700, 2900] {
            let turn = Mat::rot_y(&f.e.trig, a).mul(&Mat::rot_z(&f.e.trig, 160)).at([0, q(90), 0]);
            f.of(WOOD, 0).solid(&art::LOG, &turn, [[124, 78, 46]; 4]);
        }
        // glass: one for each 24 lights
        for k in 0..(load / 24).clamp(2, 16) {
            let a = k * 4096 / (load / 24).clamp(2, 16) + time / 6;
            let up = f.e.trig.sin(time / 2 + k * 900);
            let at = [f.e.trig.sin(a) * 7, 0, f.e.trig.cos(a) * 7];
            if k & 1 == 0 {
                (f.ghost, f.ambient, f.rim) = (true, 40, 80);
                let turn = Mat::rot_y(&f.e.trig, time / 4 + k * 500);
                f.of(BONE, 80).solid(&art::CRYSTALS, &Mat { r: turn.r.map(|r| r.map(|c| c * 9 / 5)), t: at }, [[[140, 214, 255], [220, 150, 255]][k as usize / 2 & 1]; 4]);
            } else {
                f.base = Mat::rot_y(&f.e.trig, a + 1024).at([at[0], q(620) + up * 2, at[2]]);
                ghost(&mut f, time + k * 300);
            }
        }
        m.mark(MODELS);
        for (x, z, w, h, mirror) in [(-70, 60, 330, 480, true), (60, 0, 380, 640, false), (0, -70, 240, 380, true)] {
            flame(self, e, [q(x), q(60), q(z)], w, h, mirror);
        }
        e.flare([0, q(500), 0], [q(1000); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.shines[FIRE], -56);
        for k in 0..load - 4 {
            // sparks, thrown up and falling back
            let t = (time + k * 7919 % 2400) % 2400;
            let a = k * 1433;
            let far = t * (300 + k * 37 % 500) / 1000;
            let up = 400 + t * (24 - t / 100) / 9 * (60 + k * 53 % 60) / 100;
            let at = [mulq(q(far), e.trig.sin(a)), q(up.max(20)), mulq(q(far), e.trig.cos(a))];
            e.flare(at, [q(60 + k * 31 % 80); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.shines[[FIRE, GOLD, FIRE, VIOLET, FIRE, BLUE][k as usize % 6]], 10 - t / 40);
        }
        m.mark(LIGHTS);
    }

    // ---- everything

    /// From an almost empty room at level 1. Each level: half a knight, a column (8 at most), a third of a ghost or crystals, a third of a
    /// burning brazier (6 at most), six sparks, and a unit of depth until the hall is 12 deep.
    fn all(&mut self, e: &mut Engine, time: i32, load: i32, m: &mut Meter) {
        self.enter(0);
        (e.sky_top, e.sky_horizon) = ([0; 3], [0; 3]);
        // to and fro in a hall of eight units
        let cam = Camera { pos: [e.trig.sin(time / 6) * 4, q(2100), e.trig.sin(time / 9) * 5], yaw: 0, pitch: -300 };
        e.begin_frame(&cam);
        m.mark(CLEAR);
        let bowls = (1 + load / 3).min(6);
        let bowl = |i: i32| [if i % 2 == 0 { q(-1750) } else { q(1750) }, 0, q(3500) + (i / 2) * q(2600) + (i % 2) * q(900)];
        let flicker = 236 + e.trig.sin(time * 2) / 900 + e.trig.sin(time * 5) / 2000;
        for i in 0..bowls {
            let p = bowl(i);
            self.fires[i as usize] = Fire { p: [p[0], q(1000), p[2]], reach: q(4200), power: flicker };
        }
        // and one that flies
        let a = time / 2;
        let orb = [e.trig.sin(a) * 5, q(1500), q(5000) + e.trig.cos(a) * 9];
        self.fires[bowls as usize] = Fire { p: orb, reach: q(4000), power: 220 };
        let knights = (load / 2).min(40);
        // what stands there: once for the shadows, once for itself
        let stand = |s: &mut Stage, e: &mut Engine, body: bool| {
            let best = |s: &Stage, x: i32, z: i32| -> Fire {
                let far = |f: &Fire| (((f.p[0] - x) >> 8) as i64).pow(2) + (((f.p[2] - z) >> 8) as i64).pow(2);
                *s.fires[..=bowls as usize].iter().min_by_key(|f| far(f)).unwrap()
            };
            let moon = Lamp { at: [cam.pos[0], q(4000), cam.pos[2] - q(2000)], power: 24 };
            fn at<'a>(s: &'a mut Stage, e: &'a mut Engine, base: Mat, f: Fire, moon: Lamp, body: bool) -> Figure<'a> {
                let sun = [f.p[0], q(2600), f.p[2]];
                let first = Lamp { at: [f.p[0], q(1500), f.p[2] - q(500)], power: 84 };
                Figure { e, s, base, shadow: (!body).then_some(sun), ambient: 16, lamps: [first, moon], rim: 24, gloss: 0, ghost: false, detail: CLOTH }
            }
            for i in 0..(load - 1).min(8) {
                let (x, z) = (if i % 2 == 0 { q(-2450) } else { q(2450) }, q(2700) + i / 2 * q(2600));
                let near = best(s, x, z);
                let base = Mat::rot_y(&e.trig, i * 1100).at([x, 0, z]);
                let mut f = at(s, e, base, near, moon, body);
                f.rim = 8;
                f.of(STONY, 0).solid(&art::COLUMN, &base, [[170, 148, 128]; 4]);
            }
            for i in 0..bowls {
                let base = Mat::IDENT.at(bowl(i));
                let f = Fire { p: orb, ..Fire::default() };
                at(s, e, base, f, moon, body).of(METAL, 20).solid(&art::BRAZIER, &base, [[112, 106, 116], [150, 120, 80], [255, 130, 40], [40, 30, 30]]);
            }
            for i in 0..knights {
                let (c, r) = (i % 4, i / 4);
                let (x, z) = ([-420, 420, -1260, 1260][c as usize], 4300 + r * 1050 + c / 2 * 250);
                let (x, z) = (q(x), q(z));
                let near = best(s, x, z);
                let base = Mat::rot_y(&e.trig, 2048 + e.trig.sin(time / 5 + i * 500) / 30).at([x, 0, z]);
                knight(&mut at(s, e, base, near, moon, body), i, time);
            }
        };
        self.hall(e, &cam, &Hall { half: 6, high: q(3000), ambient: 6, rows: 14 + load as usize * 2 }, bowls as usize + 1, |s, e| {
            for i in 0..bowls {
                round(e, bowl(i), q(800), 0, &DETAIL[ROUND], &s.shines[FIRE], -50);
            }
            round(e, [orb[0], 0, orb[2]], q(800), a, &DETAIL[CIRCLE], &s.shines[BLUE], -40);
            stand(s, e, false);
        }, m);
        stand(self, e, true);
        // the clear ones last
        for i in 0..load / 3 {
            let a = time / 5 + i * 1500;
            let mut f = Figure { e, s: self, base: Mat::IDENT, shadow: None, ambient: 44, lamps: [Lamp { at: orb, power: 60 }, Lamp::default()], rim: 80, gloss: 0, ghost: true, detail: BONE };
            if i % 2 == 0 {
                f.base = Mat::rot_y(&f.e.trig, a + 1024).at([f.e.trig.sin(a) * 7, q(1900) + f.e.trig.sin(a * 3), q(5600) + f.e.trig.cos(a) * 9]);
                ghost(&mut f, time + i * 700);
            } else {
                let base = Mat::rot_y(&f.e.trig, i * 700).at([if i % 4 == 1 { q(-2500) } else { q(2500) }, 0, q(4000) + i / 2 * q(1300)]);
                f.of(BONE, 80).solid(&art::CRYSTALS, &Mat { r: base.r.map(|r| r.map(|c| c * 3 / 2)), t: base.t }, [[140, 214, 255]; 4]);
            }
        }
        m.mark(MODELS);
        for i in 0..bowls {
            let p = bowl(i);
            flame(self, e, [p[0], q(440), p[2]], 220, 380, i & 1 != 0);
            e.flare([p[0], q(700), p[2]], [q(700); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.shines[FIRE], -66);
        }
        e.flare(orb, [q(360); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.shines[BLUE], 0);
        for k in 0..(load - 1) * 6 {
            let p = bowl(k % bowls);
            let t = (time + k * 347) % 2600;
            let x = e.trig.sin(time / 2 + k * 900) * 90 / 16384 + (k * 53 % 240) - 120;
            e.flare([p[0] + q(x), q(600 + t * 3 / 5), p[2]], [q(45); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.shines[if k % 3 == 0 { GOLD } else { FIRE }], 30 - t / 26);
        }
        m.mark(LIGHTS);
    }
}

/// Around the middle, looking at it.
fn orbit(e: &Engine, a: i32, far: i32, high: i32, pitch: i32) -> Camera {
    Camera { pos: [-mulq(far, e.trig.sin(a)), high, -mulq(far, e.trig.cos(a))], yaw: a, pitch }
}
/// The place of the seed `i` in a sunflower: even, from the middle outwards.
fn sunflower(e: &Engine, i: i32, wide: i32, hole: i32) -> (i32, i32) {
    let far = hole + ((wide as i64 * sc_3d::isqrt((i as u64 * 2 + 1) << 15) as i64) >> 8) as i32;
    let a = (i as i64 * 1_564_547 / 1000) as i32;
    (mulq(far, e.trig.sin(a)), mulq(far, e.trig.cos(a)))
}
/// Light on the ground around a point.
fn round(e: &mut Engine, p: [i32; 3], r: i32, turn: i32, detail: &Detail, ramp: &Ramp, dim: i32) {
    let (s, c) = (mulq(r, e.trig.sin(turn)), mulq(r, e.trig.cos(turn)));
    let one = |x: i32, z: i32| [p[0] + x, 0, p[2] + z];
    // on flat polygons, which have a depth, it lies a little above them
    e.glow([one(-c - s, s - c), one(c - s, -s - c), one(c + s, c - s), one(s - c, c + s)], detail, [[0, 0], [63, 0], [63, 63], [0, 63]], ramp, dim, true);
}
fn flame(s: &Stage, e: &mut Engine, p: [i32; 3], wide: i32, high: i32, mirror: bool) {
    e.flare(p, [q(wide), q(high)], q(high), &s.flame, if mirror { [62, 0, 1, 63] } else { [1, 0, 62, 63] }, &s.shines[FIRE], 0);
}

/// Something put together from solids: where it stands, and the light there.
struct Figure<'a> {
    e: &'a mut Engine,
    s: &'a mut Stage,
    base: Mat,
    /// Only its shadow, away from here.
    shadow: Option<[i32; 3]>,
    ambient: i32,
    lamps: [Lamp; 2],
    rim: i32,
    gloss: i32,
    ghost: bool,
    detail: usize,
}
/// Models of figures are a quarter larger than their measures.
const fn big(thousandth: i32) -> i32 {
    q(thousandth * 5 / 4)
}
impl Figure<'_> {
    fn solid(&mut self, s: &Solid, m: &Mat, c: [Rgb; 4]) {
        if let Some(sun) = self.shadow {
            return self.e.cast(s, m, sun);
        }
        let r = self.s.mix(c);
        let ramps = r.map(|i| &self.s.ramps[i]);
        self.e.solid(s, m, &Paint { ramps, detail: &DETAIL[self.detail], ambient: self.ambient, lamps: self.lamps, rim: self.rim, gloss: self.gloss, ghost: self.ghost });
    }
    fn of(&mut self, detail: usize, gloss: i32) -> &mut Self {
        (self.detail, self.gloss) = (detail, gloss);
        self
    }
    fn part(&mut self, s: &Solid, place: [i32; 3], c: [Rgb; 4]) {
        let m = self.base.mul(&Mat::IDENT.at(place.map(big)));
        self.solid(s, &m, c);
    }
    /// Hangs from `joint` and swings forward by `a`.
    fn limb(&mut self, s: &Solid, joint: [i32; 3], a: i32, c: [Rgb; 4]) {
        let m = self.base.mul(&Mat::rot_x(&self.e.trig, a).at(joint.map(big)));
        self.solid(s, &m, c);
    }
}

const DARK: Rgb = [26, 18, 20];
const BRASS: Rgb = [214, 164, 70];

/// Thirteen parts, about 600 triangles. They march, and now and then one strikes.
fn knight(f: &mut Figure, n: i32, time: i32) {
    const CLOAK: [Rgb; 4] = [[172, 40, 36], [40, 84, 170], [44, 130, 70], [150, 70, 160]];
    const STEEL: [Rgb; 3] = [[176, 180, 194], [214, 170, 84], [104, 108, 124]];
    let (red, steel) = (CLOAK[n as usize % 4], STEEL[n as usize / 4 % 3]);
    let leather = [96, 66, 44];
    let t = time + n * 137;
    let leg = f.e.trig.sin(t * 3) / 34;
    let bob = (f.e.trig.sin(t * 6) / 1000).abs();
    let beat = (t + n * 611) % 3600;
    let arm = if beat < 400 { -1500 + beat * 4 } else { -500 };
    let (right, left) = ([200, 570 + bob, 0], [-200, 570 + bob, 0]);
    let four = |c: Rgb| [c; 4];
    f.of(CLOTH, 0);
    f.limb(&art::LEG, [-80, 262, 0], leg, [[92, 74, 66], leather, leather, leather]);
    f.limb(&art::LEG, [80, 262, 0], -leg, [[92, 74, 66], leather, leather, leather]);
    f.limb(&art::CAPE, [0, 580 + bob, -70], 90 + leg.abs() / 2, four(red));
    f.of(METAL, 22).part(&art::PLATE, [0, 420 + bob, 0], [steel, leather, BRASS, leather]);
    f.of(CLOTH, 0).limb(&art::ARM, left, leg / 2 - 420, [red, BRASS, red, red]);
    f.limb(&art::ARM, right, arm, [red, BRASS, red, red]);
    f.of(METAL, 26).limb(&art::SHOULDER, left, leg / 4, four(steel));
    f.limb(&art::SHOULDER, right, arm / 5, four(steel));
    let tr = &f.e.trig;
    let shield = f.base.mul(&Mat::rot_x(tr, leg / 2 - 420).at(left.map(big))).mul(&Mat::rot_x(tr, 420 - leg / 2).mul(&Mat::rot_y(tr, -620)).at([big(-50), big(-190), big(40)]));
    f.of(WOOD, 14).solid(&art::SHIELD, &shield, [red, BRASS, red, red]);
    f.of(CLOTH, 6).part(&art::HEAD, [0, 690 + bob, 0], [[236, 186, 150], DARK, [104, 66, 38], [236, 186, 150]]);
    f.of(METAL, 34).part(&art::HELM, [0, 716 + bob, 0], [steel, BRASS, red, steel]);
    let sword = f.base.mul(&Mat::rot_x(&f.e.trig, arm).at(right.map(big))).mul(&Mat::rot_x(&f.e.trig, 1024).at([0, big(-250), 0]));
    f.of(METAL, 44).solid(&art::SWORD, &sword, [[206, 212, 226], BRASS, leather, steel]);
}

fn ghost(f: &mut Figure, time: i32) {
    let turn = Mat::rot_x(&f.e.trig, 60).mul(&Mat::rot_z(&f.e.trig, f.e.trig.sin(time * 2) / 200));
    let m = f.base.mul(&turn);
    (f.ghost, f.ambient, f.rim) = (true, 44, 90);
    f.of(CLOTH, 0).solid(&art::WRAITH, &m, [[176, 220, 244], [30, 50, 90], [176, 220, 244], [176, 220, 244]]);
    for x in [-40, 40] {
        let p = f.base.apply([x, 366, 140].map(big));
        f.e.flare(p, [big(80); 2], 0, &DETAIL[ROUND], [0, 0, 63, 63], &f.s.shines[BLUE], 0);
    }
}

/// The things of the scene with the shadows.
fn thing(f: &mut Figure, i: i32) {
    let base = f.base;
    match i % 7 {
        0 => f.of(STONY, 0).solid(&art::PILLAR, &Mat { r: base.r.map(|r| r.map(|c| c * 5 / 8)), t: base.t }, [[178, 154, 130], [150, 130, 114], [178, 154, 130], [178, 154, 130]]),
        1 | 5 => f.of(STONY, 26).solid(&art::URN, &base, [if i % 2 == 0 { [186, 112, 78] } else { [90, 130, 170] }, [60, 90, 120], DARK, DARK]),
        2 => {
            let c = [[168, 106, 50], [120, 100, 84], [240, 190, 76], [168, 106, 50]];
            f.of(WOOD, 8).solid(&art::CHEST, &base, c);
            f.limb(&art::LID, [0, 222, -152], -300, c);
        }
        3 => f.of(BONE, 90).solid(&art::CRYSTALS, &base, [[120, 200, 255]; 4]),
        4 => f.of(STONY, 0).solid(&art::ROCK, &Mat { r: base.r.map(|r| r.map(|c| c * 2)), t: base.t }, [[134, 122, 116]; 4]),
        _ => f.of(METAL, 20).solid(&art::BRAZIER, &base, [[112, 106, 116], [150, 120, 80], [90, 70, 60], DARK]),
    }
}
