//! The place around the road: land with hills and canyon walls, the road itself, scenery, the start gantry, the sky,
//! the light of the time of day and the weather. Built once per race into the engine's pool, then drawn each frame.
use crate::car::{self, CarMeshes};
use crate::lights::{self, Lights};
use crate::shapes::*;
use crate::skin::{self, Land, Skin, CLASSES};
use sc_3d::lit::{Corner, Lum};
use crate::track::{heading_of, Track, HALF_W, KERB, MAX_N};
use crate::tracks::{Prop, Theme, TRACKS};
use sc_3d::mesh::mulq;
use sc_3d::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Time {
    #[default]
    Day,
    Sunset,
    Night,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Weather {
    #[default]
    Clear,
    Rain,
    Fog,
    Snow,
}

const CH: usize = 4; // samples per road chunk
const MAX_CH: usize = MAX_N / CH;
const TILE: i32 = 8 << 16;
const CT: usize = 6; // tiles per ground chunk side
const MAX_GC: usize = 9; // ground chunks per side
const MAX_GV: usize = MAX_GC * CT + 1;
const MARGIN: i32 = 36 << 16;
pub const MAX_PROPS: usize = 300;
/// Road surface above the flattened ground.
const LIFT: i32 = 5000;

#[derive(Clone, Copy, Default)]
struct Inst {
    mesh: u8,
    pal: u8,
    /// Model matrix (rotation about y, then the place).
    m: [i32; 12],
}

impl Inst {
    fn mat(&self) -> Mat {
        let r = &self.m;
        Mat { r: [[r[0], r[1], r[2]], [r[3], r[4], r[5]], [r[6], r[7], r[8]]], t: [r[9], r[10], r[11]] }
    }
}

// meshes of the scenery
const M_PINE: u8 = 0;
const M_TREE: u8 = 1;
const M_BUSH: u8 = 2;
const M_ROCK: u8 = 3; // 3 variants
const M_CACTUS: u8 = 6;
const M_TOWER: u8 = 7; // 4 variants
const M_LAMP: u8 = 11;
const M_TYRES: u8 = 12;
const M_BOARD: u8 = 13;
const M_STAND: u8 = 14;
const M_SNOWMAN: u8 = 15;
const NMESH: usize = 16;

// palettes of the scenery
const P_FOLIAGE: u8 = 0;
const P_ROCK: u8 = 1;
const P_CACTUS: u8 = 2;
const P_TOWER: u8 = 3; // 4 colours
const P_LAMP: u8 = 7;
const P_TYRES: u8 = 8;
const P_BOARD: u8 = 9; // 3 sponsors
const P_STAND: u8 = 12;
const P_SNOWMAN: u8 = 13;
const P_BUSH: u8 = 14;
const NPAL: usize = 15;

pub struct World {
    pub track: Track,
    /// Sine table of its own, for the game rules (the engine's is borrowed while drawing).
    pub trig: Trig,
    pub lights: Lights,
    pub kind: usize,
    pub reverse: bool,
    pub time: Time,
    pub weather: Weather,
    pub cars: CarMeshes,
    road: [Mesh; MAX_CH],
    nch: usize,
    ground: [Mesh; MAX_GC * MAX_GC],
    ng: usize,
    hgrid: [i32; MAX_GV * MAX_GV],
    start: Mesh,
    gantry: Mesh,
    start_lights: Mesh,
    meshes: [Mesh; NMESH],
    pals: [Palette; NPAL],
    ground_pal: Palette,
    road_pal: Palette,
    pub shadow_pal: Palette,
    props: [Inst; MAX_PROPS],
    pub np: usize,
    /// Track outline for the minimap, in 0..255 of a square around the track.
    pub mini: [[u8; 2]; MAX_N],
    mini_box: [i32; 3],
    /// Draw the road and the land with textures (slower), or with flat colours.
    pub textured: bool,
    pub skin: Skin,
    /// Corner 0 of the land and how many corners it has across and down.
    g0: [i32; 2],
    gn: [usize; 2],
    /// Each square of the land: light class (bits 0..2, `CLASSES`), rock (bit 2), split along the other diagonal (bit 3), rock texture
    /// runs along z (bit 4).
    tiles: [u8; MAX_GV * MAX_GV],
}

const ROCK: u8 = 4;
const OTHER: u8 = 8;
const ALONG_Z: u8 = 16;
/// Texels of the land for one unit.
const TEXELS: i32 = 16;

fn theme(k: usize) -> &'static Theme {
    &TRACKS[k].theme
}

fn pack(m: &Mat) -> [i32; 12] {
    [m.r[0][0], m.r[0][1], m.r[0][2], m.r[1][0], m.r[1][1], m.r[1][2], m.r[2][0], m.r[2][1], m.r[2][2], m.t[0], m.t[1], m.t[2]]
}

fn dim(c: [u8; 3], f: i32) -> [u8; 3] {
    c.map(|v| (v as i32 * f / 256).clamp(0, 255) as u8)
}

fn mix(a: [u8; 3], b: [u8; 3], f: i32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as i32 + (b[i] as i32 - a[i] as i32) * f / 256) as u8)
}

impl World {
    /// Build everything for track `kind` (driven the other way if `reverse`) into the engine's pool, which is emptied
    /// first. Takes a moment on the phone (the land is measured against the whole road).
    pub fn build(&mut self, e: &mut Engine, kind: usize, reverse: bool, time: Time, weather: Weather) {
        self.kind = kind;
        self.reverse = reverse;
        self.time = time;
        self.weather = weather;
        self.trig.init();
        self.lights.build();
        e.pool.nv = 0;
        e.pool.nt = 0;
        self.track.build(&TRACKS[kind].def, reverse, &e.trig);
        self.cars = car::build(&mut e.pool, &e.trig);
        self.build_ground(e);
        self.build_road(e);
        self.build_start(e);
        self.build_meshes(e);
        self.place_props(e);
        self.set_palettes();
        self.make_skin();
        self.apply_light(e);
        // minimap
        let t = &self.track;
        let span = (t.bbox[2] - t.bbox[0]).max(t.bbox[3] - t.bbox[1]).max(1 << 16) + (12 << 16);
        let (cx, cz) = ((t.bbox[0] + t.bbox[2]) / 2, (t.bbox[1] + t.bbox[3]) / 2);
        self.mini_box = [cx, cz, span];
        for i in 0..t.n {
            self.mini[i] = self.mini_xy([t.p[i][0], t.p[i][1]]);
        }
    }

    /// Minimap coordinates (0..255) of a world position.
    pub fn mini_xy(&self, p: [i32; 2]) -> [u8; 2] {
        let [cx, cz, span] = self.mini_box;
        let f = |v: i32, c: i32| (((v - c) as i64 * 255 / span as i64) + 128).clamp(0, 255) as u8;
        [f(p[0], cx), f(p[1], cz)]
    }

    /// Height of the land under `pos` read from the ground grid (for scenery; the road has its own heights).
    fn land(&self, pos: [i32; 2]) -> i32 {
        let t = &self.track;
        let x0 = t.bbox[0] - MARGIN;
        let z0 = t.bbox[1] - MARGIN;
        let gx = ((pos[0] - x0) as i64 * 65536 / TILE as i64) as i32;
        let gz = ((pos[1] - z0) as i64 * 65536 / TILE as i64) as i32;
        let (ix, iz) = ((gx >> 16).clamp(0, MAX_GV as i32 - 2) as usize, (gz >> 16).clamp(0, MAX_GV as i32 - 2) as usize);
        let (fx, fz) = ((gx & 0xffff) as i64, (gz & 0xffff) as i64);
        let h = |x: usize, z: usize| self.hgrid[z * MAX_GV + x] as i64;
        let a = h(ix, iz) + ((h(ix + 1, iz) - h(ix, iz)) * fx >> 16);
        let b = h(ix, iz + 1) + ((h(ix + 1, iz + 1) - h(ix, iz + 1)) * fx >> 16);
        (a + ((b - a) * fz >> 16)) as i32
    }

    fn build_ground(&mut self, e: &mut Engine) {
        let t = &self.track;
        let x0 = t.bbox[0] - MARGIN;
        let z0 = t.bbox[1] - MARGIN;
        let ncx = (((t.bbox[2] + MARGIN - x0) / TILE) as usize).div_ceil(CT).min(MAX_GC);
        let ncz = (((t.bbox[3] + MARGIN - z0) / TILE) as usize).div_ceil(CT).min(MAX_GC);
        let (nvx, nvz) = (ncx * CT + 1, ncz * CT + 1);
        self.g0 = [x0, z0];
        self.gn = [nvx, nvz];
        for gz in 0..MAX_GV {
            for gx in 0..MAX_GV {
                let h = if gx < nvx && gz < nvz {
                    let pos = [x0 + gx as i32 * TILE, z0 + gz as i32 * TILE];
                    let (d, yr) = t.distance(pos);
                    t.ground(&e.trig, pos, d, yr)
                } else {
                    0
                };
                self.hgrid[gz * MAX_GV + gx] = h;
            }
        }
        let p = &mut e.pool;
        let mut seed = 0x5eed_0000 + self.kind as u32;
        self.ng = 0;
        for cz in 0..ncz {
            for cx in 0..ncx {
                let m = p.begin();
                let base = p.nv;
                for j in 0..=CT {
                    for i in 0..=CT {
                        let (gx, gz) = (cx * CT + i, cz * CT + j);
                        p.vert(x0 + gx as i32 * TILE, self.hgrid[gz * MAX_GV + gx], z0 + gz as i32 * TILE);
                    }
                }
                let at = |i: usize, j: usize| base + j * (CT + 1) + i;
                for j in 0..CT {
                    for i in 0..CT {
                        let hs = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)].map(|k| p.v[k][1]);
                        let rise = hs.iter().max().unwrap() - hs.iter().min().unwrap();
                        let r = rnd(&mut seed) % 10;
                        let slot = if rise > 3 << 16 { 2 } else if r < 6 { 0 } else if r < 9 { 1 } else { 3 };
                        let mid = p.v[at(i, j)];
                        let below = [mid[0] + TILE / 2, mid[1] - (40 << 16), mid[2] + TILE / 2];
                        // split along the diagonal that follows the land better
                        if (hs[0] - hs[2]).abs() <= (hs[1] - hs[3]).abs() {
                            p.tri(at(i, j), at(i + 1, j), at(i + 1, j + 1), slot, below);
                            p.tri(at(i, j), at(i + 1, j + 1), at(i, j + 1), slot, below);
                        } else {
                            p.tri(at(i, j), at(i + 1, j), at(i, j + 1), slot, below);
                            p.tri(at(i + 1, j), at(i + 1, j + 1), at(i, j + 1), slot, below);
                        }
                    }
                }
                self.ground[self.ng] = p.end(m);
                self.ng += 1;
            }
        }
    }

    fn build_road(&mut self, e: &mut Engine) {
        let t = &self.track;
        let p = &mut e.pool;
        let n = t.n;
        // kerb | edge line | road | centre line | road | edge line | kerb
        let (edge, mid) = (q(0.22), q(0.12));
        let offs = [-(HALF_W + KERB), -HALF_W, -HALF_W + edge, -mid, mid, HALF_W - edge, HALF_W, HALF_W + KERB];
        self.nch = n.div_ceil(CH);
        for c in 0..self.nch {
            let m = p.begin();
            let mut ids = [[0usize; 8]; CH + 1];
            let last = (CH).min(n - c * CH);
            for (k, row) in ids.iter_mut().enumerate().take(last + 1) {
                let i = (c * CH + k) % n;
                let y = t.y[i] + LIFT;
                for (j, &o) in offs.iter().enumerate() {
                    let pp = t.beside(i, o);
                    row[j] = p.vert(pp[0], y, pp[1]);
                }
            }
            for k in 0..last {
                let i = c * CH + k;
                let below = [t.p[i % n][0], t.y[i % n] - (1 << 20), t.p[i % n][1]];
                let road = ((i / 2) & 1) as u8;
                let kerb = 2 + (i & 1) as u8;
                for j in 0..7 {
                    let slot = match j {
                        0 | 6 => kerb,
                        1 | 5 => 3,
                        3 => if i & 1 == 0 { 3 } else { road },
                        _ => road,
                    };
                    p.quad(ids[k][j], ids[k + 1][j], ids[k + 1][j + 1], ids[k][j + 1], slot, below);
                }
            }
            self.road[c] = p.end(m);
        }
    }

    fn build_start(&mut self, e: &mut Engine) {
        let t = &self.track;
        let p = &mut e.pool;
        // chequered line and the grid boxes, flat on the road at sample 0
        let m = p.begin();
        let (r, tg, c0, y) = (t.right(0), t.t[0], t.p[0], t.y[0] + LIFT + 900);
        let cell = 2 * HALF_W / 10;
        let depth = q(0.5);
        let at = |across: i32, along: i32| (c0[0] + mulq(across, r[0]) + mulq(along, tg[0]), c0[1] + mulq(across, r[1]) + mulq(along, tg[1]));
        let below = [c0[0], y - (1 << 20), c0[1]];
        for j in 0..2i32 {
            for i in 0..10i32 {
                let (x0, x1) = (-HALF_W + i * cell, -HALF_W + (i + 1) * cell);
                let (z0, z1) = ((j - 1) * depth, j * depth);
                let v: [usize; 4] = [at(x0, z0), at(x1, z0), at(x1, z1), at(x0, z1)].map(|(x, z)| p.vert(x, y, z));
                p.quad(v[0], v[1], v[2], v[3], ((i + j) & 1) as u8, below);
            }
        }
        self.start = p.end(m);
        // gantry in its own space (x across, z along the road), lights apart so that their colours can change
        let g = p.begin();
        let span = HALF_W + q(1.9);
        for x in [-span, span] {
            add_box(p, [x, q(2.9), 0], [q(0.22), q(2.9), q(0.22)], [0; 6]);
        }
        add_box(p, [0, q(5.8), 0], [span + q(0.2), q(0.45), q(0.3)], [1, 1, 0, 0, 0, 0]);
        add_panel(p, [0, q(5.8), q(-0.31)], q(2.6), q(0.3), 2, -1);
        add_panel(p, [0, q(5.8), q(0.31)], q(2.6), q(0.3), 2, 1);
        self.gantry = p.end(g);
        let l = p.begin();
        for k in 0..3 {
            add_box(p, [q(-1.2 + 1.2 * k as f32), q(5.15), q(-0.32)], [q(0.36), q(0.2), q(0.06)], [k as u8, k as u8, 3, 3, 3, 3]);
        }
        self.start_lights = p.end(l);
    }

    fn build_meshes(&mut self, e: &mut Engine) {
        let tr = &e.trig;
        let p = &mut e.pool;
        let mut seed = 99u32;
        let mk = |p: &mut Pool, f: &mut dyn FnMut(&mut Pool)| {
            let m = p.begin();
            f(p);
            p.end(m)
        };
        let mm = &mut self.meshes;
        mm[M_PINE as usize] = mk(p, &mut |p| {
            add_box(p, [0, q(0.6), 0], [q(0.2), q(0.6), q(0.2)], [2; 6]);
            add_cone(p, tr, [0, q(1.0), 0], q(1.8), q(2.6), 7, [0, 0]);
            add_cone(p, tr, [0, q(2.5), 0], q(1.25), q(2.3), 6, [1, 1]);
            add_cone(p, tr, [0, q(3.9), 0], q(0.7), q(1.5), 5, [3, 3]);
        });
        mm[M_TREE as usize] = mk(p, &mut |p| {
            add_box(p, [0, q(1.0), 0], [q(0.22), q(1.0), q(0.22)], [2; 6]);
            add_blob(p, tr, [0, q(3.0), 0], q(2.0), q(1.6), 7, 4, 18, &mut seed, [0, 1]);
        });
        mm[M_BUSH as usize] = mk(p, &mut |p| add_blob(p, tr, [0, q(0.5), 0], q(1.0), q(0.75), 6, 3, 20, &mut seed, [0, 1]));
        for k in 0..3 {
            let (r, ry) = [(1.4, 1.0), (2.2, 1.6), (1.1, 2.4)][k];
            mm[M_ROCK as usize + k] = mk(p, &mut |p| add_blob(p, tr, [0, q(ry * 0.55), 0], q(r), q(ry), 6, 3, 30, &mut seed, [0, 1]));
        }
        mm[M_CACTUS as usize] = mk(p, &mut |p| {
            add_cyl(p, tr, [0; 3], q(0.36), q(3.4), 6, [0, 1]);
            add_cyl(p, tr, [q(0.75), q(1.2), 0], q(0.24), q(1.5), 5, [0, 1]);
            add_box(p, [q(0.42), q(1.25), 0], [q(0.36), q(0.18), q(0.18)], [0; 6]);
            add_cyl(p, tr, [q(-0.7), q(1.7), 0], q(0.22), q(1.1), 5, [0, 1]);
            add_box(p, [q(-0.4), q(1.75), 0], [q(0.32), q(0.16), q(0.16)], [0; 6]);
        });
        for k in 0..4 {
            let (hx, hy, hz) = [(4.0, 9.0, 4.0), (5.0, 14.0, 4.5), (3.5, 6.0, 6.0), (4.5, 19.0, 4.5)][k];
            mm[M_TOWER as usize + k] = mk(p, &mut |p| {
                add_box(p, [0, q(hy), 0], [q(hx), q(hy), q(hz)], [0, 0, 1, 1, 0, 0]);
                let floors = ((hy * 2.0 / 2.6) as i32).clamp(2, 12);
                for f in 0..floors {
                    let y = q(1.4 + 2.6 * f as f32);
                    if y > q(hy * 2.0 - 1.0) {
                        break;
                    }
                    add_panel(p, [0, y, q(hz + 0.05)], q(hx * 0.8), q(0.55), 3, 1);
                    add_panel(p, [0, y, q(-hz - 0.05)], q(hx * 0.8), q(0.55), 3, -1);
                    add_panel_x(p, [q(hx + 0.05), y, 0], q(hz * 0.8), q(0.55), 3, 1);
                    add_panel_x(p, [q(-hx - 0.05), y, 0], q(hz * 0.8), q(0.55), 3, -1);
                }
                add_box(p, [q(hx * 0.4), q(hy * 2.0 + 0.6), q(hz * 0.3)], [q(0.8), q(0.6), q(0.8)], [2; 6]);
            });
        }
        mm[M_LAMP as usize] = mk(p, &mut |p| {
            add_box(p, [0, q(0.15), 0], [q(0.25), q(0.15), q(0.25)], [1; 6]);
            add_box(p, [0, q(2.5), 0], [q(0.08), q(2.5), q(0.08)], [0; 6]);
            add_box(p, [q(0.9), q(5.0), 0], [q(0.95), q(0.07), q(0.1)], [0; 6]);
            add_box(p, [q(1.75), q(4.86), 0], [q(0.3), q(0.08), q(0.2)], [0, 0, 3, 0, 0, 0]);
        });
        mm[M_TYRES as usize] = mk(p, &mut |p| {
            for k in 0..3 {
                let z = q(-1.0 + 1.0 * k as f32);
                add_cyl(p, tr, [0, 0, z], q(0.48), q(0.32), 7, [0, 1]);
                add_cyl(p, tr, [0, q(0.32), z], q(0.48), q(0.32), 7, [2, 1]);
            }
        });
        mm[M_BOARD as usize] = mk(p, &mut |p| {
            for x in [-2.6, 2.6] {
                add_box(p, [q(x), q(1.3), 0], [q(0.1), q(1.3), q(0.1)], [0; 6]);
            }
            add_box(p, [0, q(2.5), 0], [q(3.0), q(0.9), q(0.12)], [1, 1, 1, 1, 1, 1]);
            add_panel(p, [q(-1.2), q(2.5), q(0.13)], q(1.4), q(0.55), 2, 1);
            add_panel(p, [q(1.5), q(2.6), q(0.13)], q(1.1), q(0.35), 3, 1);
        });
        mm[M_STAND as usize] = mk(p, &mut |p| {
            for k in 0..4 {
                let (y, z) = (0.6 + 1.1 * k as f32, -1.6 * k as f32);
                add_box(p, [0, q(y), q(z)], [q(9.0), q(0.6 + 0.55 * k as f32), q(0.8)], [0; 6]);
                add_panel(p, [0, q(y * 2.0 - 0.2 - 0.55 * k as f32 + 0.85), q(z + 0.81)], q(8.6), q(0.28), 1 + (k % 3) as u8, 1);
            }
            for x in [-9.0, 9.0] {
                add_box(p, [q(x), q(3.4), q(-2.4)], [q(0.2), q(3.4), q(0.2)], [0; 6]);
            }
            add_box(p, [0, q(6.9), q(-2.2)], [q(9.4), q(0.15), q(3.6)], [3, 3, 3, 3, 3, 3]);
        });
        mm[M_SNOWMAN as usize] = mk(p, &mut |p| {
            add_blob(p, tr, [0, q(0.75), 0], q(0.8), q(0.75), 7, 4, 0, &mut seed, [0, 0]);
            add_blob(p, tr, [0, q(1.85), 0], q(0.58), q(0.55), 7, 4, 0, &mut seed, [0, 0]);
            add_blob(p, tr, [0, q(2.7), 0], q(0.4), q(0.4), 6, 3, 0, &mut seed, [0, 0]);
            add_cyl(p, tr, [0, q(3.0), 0], q(0.3), q(0.45), 6, [1, 1]);
            add_box(p, [0, q(2.7), q(0.5)], [q(0.07), q(0.07), q(0.2)], [2; 6]);
        });
    }

    fn add(&mut self, mesh: u8, pal: u8, pos: [i32; 2], y: i32, rot: i32, tr: &Trig) -> bool {
        if self.np >= MAX_PROPS {
            return false;
        }
        let m = Mat::rot_y(tr, rot).at([pos[0], y, pos[1]]);
        self.props[self.np] = Inst { mesh, pal, m: pack(&m) };
        self.np += 1;
        true
    }

    fn clear_of_road(&self, pos: [i32; 2], min: i32) -> bool {
        self.track.distance(pos).0 >= min
    }

    fn clear_of_props(&self, pos: [i32; 2], min: i32) -> bool {
        let m2 = (min as i64 >> 8).pow(2);
        self.props[..self.np].iter().all(|o| {
            let (dx, dz) = ((o.m[9] - pos[0]) as i64 >> 8, (o.m[11] - pos[1]) as i64 >> 8);
            dx * dx + dz * dz >= m2
        })
    }

    fn place_props(&mut self, e: &mut Engine) {
        self.np = 0;
        let tr = &e.trig;
        let th = theme(self.kind);
        let n = self.track.n;
        let mut seed = 0xc0ffee + self.kind as u32 * 77 + self.reverse as u32;
        let edge = HALF_W + KERB;
        // grandstands opposite each other near the line, boards around the lap
        for (i, side) in [(n - 4, -1), (3, 1)] {
            let pos = self.track.beside(i, side * (edge + q(7.0)));
            if self.clear_of_road(pos, edge + q(5.0)) {
                let to_road = self.track.beside(i, 0);
                let rot = heading_of((to_road[0] - pos[0]) as f32, (to_road[1] - pos[1]) as f32);
                let y = self.land(pos);
                self.add(M_STAND, P_STAND, pos, y, rot, tr);
            }
        }
        for k in 0..7 {
            let i = (k * n / 7 + n / 14) % n;
            let side = if k & 1 == 0 { 1 } else { -1 };
            let pos = self.track.beside(i, side * (edge + q(4.5)));
            if self.clear_of_road(pos, edge + q(3.0)) && self.clear_of_props(pos, q(7.0)) {
                let c = self.track.beside(i, 0);
                let rot = heading_of((c[0] - pos[0]) as f32, (c[1] - pos[1]) as f32);
                let y = self.land(pos);
                self.add(M_BOARD, P_BOARD + (k % 3) as u8, pos, y, rot, tr);
            }
        }
        // tyre walls on the outside of the sharp bends
        for i in (0..n).step_by(2) {
            let b = self.track.bend[i];
            if b.abs() > 520 {
                let side = -b.signum();
                let pos = self.track.beside(i, side * (edge + q(2.4)));
                if self.clear_of_road(pos, edge + q(1.5)) && self.clear_of_props(pos, q(2.5)) {
                    let rot = self.track.heading[i];
                    let y = self.land(pos);
                    self.add(M_TYRES, P_TYRES, pos, y, rot, tr);
                }
            }
        }
        if th.lamps > 0 {
            for i in (0..n).step_by(th.lamps) {
                let side = if (i / th.lamps) & 1 == 0 { 1 } else { -1 };
                let pos = self.track.beside(i, side * (edge + q(1.7)));
                if self.clear_of_road(pos, edge + q(1.0)) && self.clear_of_props(pos, q(3.0)) {
                    let c = self.track.beside(i, 0);
                    let rot = heading_of((c[0] - pos[0]) as f32, (c[1] - pos[1]) as f32) - 1024;
                    let y = self.land(pos);
                    self.add(M_LAMP, P_LAMP, pos, y, rot, tr);
                }
            }
        }
        if th.towers {
            let mut tries = 0;
            while tries < 600 && self.np < MAX_PROPS - 40 {
                tries += 1;
                let i = rnd(&mut seed) as usize % n;
                let side = if rnd(&mut seed) & 1 == 0 { 1 } else { -1 };
                let v = (rnd(&mut seed) % 4) as u8;
                let off = edge + q(14.0) + (rnd(&mut seed) % (16 << 8)) as i32 * 256;
                let pos = self.track.beside(i, side * off);
                if self.clear_of_road(pos, q(15.0)) && self.clear_of_props(pos, q(13.0)) {
                    let rot = self.track.heading[i];
                    let y = self.land(pos) - q(0.3);
                    self.add(M_TOWER + v, P_TOWER + (rnd(&mut seed) % 4) as u8, pos, y, rot, tr);
                }
            }
        }
        // scattered scenery, picked by the theme's shares
        let total: u32 = th.scatter.iter().map(|s| s.1 as u32).sum::<u32>().max(1);
        let mut placed = 0;
        let mut tries = 0;
        while placed < th.scatter_n && tries < 3000 && self.np < MAX_PROPS {
            tries += 1;
            let i = rnd(&mut seed) as usize % n;
            let side = if rnd(&mut seed) & 1 == 0 { 1 } else { -1 };
            let off = edge + q(3.0) + (rnd(&mut seed) % (30 << 8)) as i32 * 256;
            let pos = self.track.beside(i, side * off);
            let mut pick = rnd(&mut seed) % total;
            let mut kind = th.scatter[0].0;
            for s in th.scatter {
                if pick < s.1 as u32 {
                    kind = s.0;
                    break;
                }
                pick -= s.1 as u32;
            }
            let (mesh, pal, gap) = match kind {
                Prop::Pine => (M_PINE, P_FOLIAGE, 3.0),
                Prop::Tree => (M_TREE, P_FOLIAGE, 4.0),
                Prop::Bush => (M_BUSH, P_BUSH, 2.0),
                Prop::Rock => (M_ROCK + (rnd(&mut seed) % 3) as u8, P_ROCK, 4.0),
                Prop::Cactus => (M_CACTUS, P_CACTUS, 3.0),
                Prop::Snowman => (M_SNOWMAN, P_SNOWMAN, 3.0),
            };
            if self.clear_of_road(pos, edge + q(2.6)) && self.clear_of_props(pos, q(gap)) {
                let rot = (rnd(&mut seed) & 4095) as i32;
                let y = self.land(pos);
                if self.add(mesh, pal, pos, y, rot, tr) {
                    placed += 1;
                }
            }
        }
    }

    fn set_palettes(&mut self) {
        let th = theme(self.kind);
        let snow = self.kind == 3 || self.weather == Weather::Snow;
        let mut g = th.ground;
        let mut road = th.road;
        if self.weather == Weather::Snow && self.kind != 3 {
            g = [[230, 234, 242], [214, 220, 232], g[2], [240, 242, 248]];
        }
        if self.weather == Weather::Rain {
            g = g.map(|c| dim(c, 200));
            road = [dim(road[0], 190), dim(road[1], 190), road[2], road[3]];
        }
        self.ground_pal = g;
        self.road_pal = road;
        self.shadow_pal = [dim(g[0], 100); 4];
        let pals = &mut self.pals;
        let (dark, light) = if snow { ([30, 82, 54], [38, 96, 62]) } else if self.kind == 1 { ([110, 130, 60], [130, 150, 70]) } else { ([36, 110, 50], [46, 130, 58]) };
        pals[P_FOLIAGE as usize] = [dark, light, [110, 76, 44], if snow { [240, 244, 250] } else { light }];
        pals[P_BUSH as usize] = if self.kind == 1 { [[150, 150, 70], [130, 136, 64], [0; 3], [0; 3]] } else { [dark, light, [0; 3], [0; 3]] };
        pals[P_ROCK as usize] = match self.kind {
            1 => [[176, 96, 62], [150, 80, 54], [0; 3], [0; 3]],
            3 => [[120, 122, 132], [146, 148, 158], [0; 3], [0; 3]],
            _ => [[130, 128, 120], [150, 146, 136], [0; 3], [0; 3]],
        };
        pals[P_CACTUS as usize] = [[70, 132, 64], [96, 156, 80], [0; 3], [0; 3]];
        let walls = [[150, 150, 160], [120, 110, 104], [176, 164, 140], [84, 96, 124]];
        let night = self.time == Time::Night;
        for k in 0..4 {
            let win = if night { [[255, 220, 130], [200, 230, 255], [255, 200, 150], [255, 240, 180]][k] } else { [120, 150, 190] };
            pals[P_TOWER as usize + k] = [walls[k], dim(walls[k], 180), [200, 40, 40], win];
        }
        pals[P_LAMP as usize] = [[90, 92, 100], [60, 60, 66], [0; 3], if night { [255, 236, 170] } else { [220, 220, 210] }];
        pals[P_TYRES as usize] = [[34, 34, 38], [60, 60, 64], [220, 220, 220], [0; 3]];
        let sponsor = [[[30, 60, 160], [230, 230, 236], [250, 200, 30], [220, 40, 40]], [[200, 30, 30], [250, 250, 250], [30, 30, 30], [250, 200, 30]], [[30, 140, 60], [240, 240, 240], [250, 120, 30], [30, 60, 160]]];
        for k in 0..3 {
            pals[P_BOARD as usize + k] = [[150, 150, 156], sponsor[k][0], sponsor[k][1], sponsor[k][2]];
        }
        pals[P_STAND as usize] = [[168, 168, 176], [210, 60, 60], [60, 100, 210], [236, 236, 240]];
        pals[P_SNOWMAN as usize] = [[244, 246, 250], [30, 30, 34], [250, 130, 30], [0; 3]];
    }

    /// Sky, light and fog for the place, the time of day and the weather.
    pub fn apply_light(&mut self, e: &mut Engine) {
        let th = theme(self.kind);
        let mut sky = Sky {
            ridges: [Ridge { h: [0; 32], col: [0; 3], cap: [0; 3], cap_at: 0 }; 2],
            sun_yaw: 700,
            sun_up: 120,
            sun_r: 9,
            sun_col: [255, 250, 226],
            glow_col: [250, 248, 230],
            stars: 0,
            clouds: th.clouds,
            cloud_col: [250, 250, 252],
            seed: 0x1234 + self.kind as u32 * 31,
        };
        let mut seed = 777 + self.kind as u32;
        for (k, rd) in sky.ridges.iter_mut().enumerate() {
            let top = th.ridge_h[k] as i32;
            if top == 0 {
                continue;
            }
            // a few sine harmonics around the turn, or blocks of buildings in the city
            let ph = [rnd(&mut seed) as i32 & 4095, rnd(&mut seed) as i32 & 4095, rnd(&mut seed) as i32 & 4095];
            for i in 0..32 {
                let a = i as i32 * 128;
                let v = if self.kind == 2 && k == 0 {
                    let r = rnd(&mut seed) % 100;
                    (top * (35 + r as i32 * 65 / 100)) / 100
                } else {
                    let s = e.trig.sin(a * 2 + ph[0]) * 5 + e.trig.sin(a * 3 + ph[1]) * 3 + e.trig.sin(a * 7 + ph[2]) * 2;
                    top / 2 + (s as i64 * top as i64 / (10 * 16384 * 2)) as i32 + top / 6
                };
                rd.h[i] = v.clamp(2, 250) as u8;
            }
            rd.col = th.ridge[k];
            rd.cap = th.cap;
            rd.cap_at = if self.kind == 3 || (k == 0 && self.kind == 0) { (top * 7 / 10) as u8 } else { 0 };
        }
        let mut top = th.sky_top;
        let mut hor = th.sky_horizon;
        let mut ambient = th.ambient;
        let mut tint = [256, 256, 256];
        let mut fog = th.fog;
        let mut sun_el = 900; // angle units above the horizon, for the light
        match self.time {
            Time::Day => {}
            Time::Sunset => {
                top = [62, 64, 140];
                hor = [250, 160, 96];
                tint = [300, 214, 170];
                ambient = ambient * 4 / 5;
                sky.sun_up = 16;
                sky.sun_r = 15;
                sky.sun_col = [255, 214, 120];
                sky.glow_col = [252, 150, 86];
                sky.cloud_col = [250, 170, 140];
                sun_el = 130;
                for rd in sky.ridges.iter_mut() {
                    rd.col = mix(dim(rd.col, 150), [120, 60, 90], 90);
                    rd.cap = mix(rd.cap, [255, 170, 110], 140);
                }
            }
            Time::Night => {
                top = [6, 8, 26];
                hor = if self.kind == 2 { [62, 44, 76] } else { [24, 30, 62] };
                tint = [150, 160, 220];
                ambient = 44;
                sky.sun_up = 90;
                sky.sun_r = 7;
                sky.sun_col = [236, 236, 244];
                sky.glow_col = [50, 54, 86];
                sky.stars = 120;
                sky.clouds = 0;
                sun_el = 700;
                for rd in sky.ridges.iter_mut() {
                    rd.col = mix(dim(rd.col, 60), hor, 60);
                    rd.cap = dim(rd.cap, 90);
                }
            }
        }
        match self.weather {
            Weather::Clear => {}
            Weather::Rain => {
                top = mix(top, [70, 74, 86], 200);
                hor = mix(hor, [130, 136, 148], 200);
                sky.sun_r = 0;
                sky.stars = 0;
                sky.clouds = 16;
                sky.cloud_col = mix(hor, [90, 94, 104], 160);
                ambient = ambient * 9 / 10;
                tint = tint.map(|v| v * 210 / 256);
                fog = [16, 66];
                for rd in sky.ridges.iter_mut() {
                    rd.col = mix(rd.col, hor, 150);
                    rd.cap = mix(rd.cap, hor, 150);
                }
            }
            Weather::Fog => {
                hor = mix(hor, [206, 210, 216], 220);
                top = mix(top, hor, 180);
                sky.sun_r = 0;
                sky.stars = 0;
                sky.clouds = 0;
                sky.ridges[0].h = [0; 32];
                sky.ridges[1].h = [0; 32];
                fog = [6, 40];
            }
            Weather::Snow => {
                top = mix(top, [150, 160, 180], 200);
                hor = mix(hor, [220, 226, 236], 200);
                sky.sun_r = 0;
                sky.clouds = 12;
                sky.cloud_col = mix(hor, [190, 196, 208], 128);
                fog = [14, 58];
                for rd in sky.ridges.iter_mut() {
                    rd.col = mix(rd.col, hor, 140);
                    rd.cap = mix(rd.cap, hor, 100);
                }
            }
        }
        if self.time == Time::Night {
            fog = [fog[0].min(24), fog[1].min(74)];
        }
        e.sky_top = top;
        e.sky_horizon = hor;
        e.ambient = ambient;
        e.tint = tint;
        e.fog_near = fog[0] << 16;
        e.fog_far = fog[1] << 16;
        e.horizon = 0;
        // light from the sun's direction
        let (cy, sy) = (e.trig.cos(sun_el), e.trig.sin(sun_el));
        let (sx, sz) = (e.trig.sin(sky.sun_yaw), e.trig.cos(sky.sun_yaw));
        e.light = [mulq(sx, cy), sy, mulq(sz, cy)];
        e.sky = sky;
        self.light_skin(e);
    }

    /// Textures for the place and the weather.
    fn make_skin(&mut self) {
        let land = if self.weather == Weather::Snow { Land::Snow } else { [Land::Grass, Land::Sand, Land::Slabs, Land::Snow][self.kind % 4] };
        let half = HALF_W + KERB;
        let texels = |w: i32| (w as i64 * skin::WIDE as i64 / half as i64) as i32;
        let (kerb, line) = (texels(KERB), texels(KERB + q(0.22)));
        self.skin.make(land, self.ground_pal, self.road_pal, self.weather == Weather::Rain, kerb, line, 0x51c0 + self.kind as u32 * 977);
    }

    /// How much light each square of the land gets, in `CLASSES` classes, and the colour tables for them.
    fn light_skin(&mut self, e: &Engine) {
        let [nx, nz] = self.gn;
        let shade = |lit: i32| e.ambient + ((lit.max(0) * (256 - e.ambient)) >> 14);
        let mut f = [0i32; MAX_GV * MAX_GV];
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for j in 0..nz.saturating_sub(1) {
            for i in 0..nx.saturating_sub(1) {
                let h = |a: usize, b: usize| self.hgrid[(j + b) * MAX_GV + i + a] as i64;
                // slope along x and z, Q16, and the light on the normal (-dx, 1, -dz)
                let dx = ((h(1, 0) - h(0, 0)) + (h(1, 1) - h(0, 1))) * 32768 / TILE as i64;
                let dz = ((h(0, 1) - h(0, 0)) + (h(1, 1) - h(1, 0))) * 32768 / TILE as i64;
                let len = sc_3d::isqrt((dx * dx + dz * dz + (1 << 32)) as u64).max(1) as i64;
                let l = e.light.map(|c| c as i64);
                let lit = ((-dx * l[0] + 65536 * l[1] - dz * l[2]) / len) as i32;
                let v = shade(lit);
                f[j * MAX_GV + i] = v;
                lo = lo.min(v);
                hi = hi.max(v);
                let rise = [h(0, 0), h(1, 0), h(0, 1), h(1, 1)];
                let rise = rise.iter().max().unwrap() - rise.iter().min().unwrap();
                let mut bits = if rise > 3 << 16 { ROCK } else { 0 };
                if (h(0, 0) - h(1, 1)).abs() > (h(1, 0) - h(0, 1)).abs() {
                    bits |= OTHER;
                }
                if dx.abs() > dz.abs() {
                    bits |= ALONG_Z;
                }
                self.tiles[j * MAX_GV + i] = bits;
            }
        }
        if lo > hi {
            (lo, hi) = (256, 256);
        }
        let levels: [i32; CLASSES] = core::array::from_fn(|k| lo + (hi - lo) * (2 * k as i32 + 1) / (2 * CLASSES as i32));
        for (t, &v) in self.tiles.iter_mut().zip(&f) {
            let k = if hi > lo { (((v - lo) as i64 * CLASSES as i64) / ((hi - lo) as i64 + 1)) as u8 } else { 0 };
            *t |= k.min(CLASSES as u8 - 1);
        }
        let road = shade(e.light[1]);
        self.skin.light(road, levels, e.tint, e.sky_horizon);
    }

    /// Draw the land, the road, the start and the scenery near `cam` (x, z). `lights`: how many start lights are
    /// red (1..3), 4 = green, 0 = off.
    pub fn draw(&self, e: &mut Engine, cam: [i32; 3], lights: u8) {
        if self.textured {
            self.draw_textured(e, cam);
        } else {
            for m in &self.ground[..self.ng] {
                e.draw(m, &Mat::IDENT, &self.ground_pal);
            }
            for m in &self.road[..self.nch] {
                e.draw_decal(m, &Mat::IDENT, &self.road_pal);
            }
        }
        e.draw_decal(&self.start, &Mat::IDENT, &[[240, 240, 240], [24, 24, 24], [240, 240, 240], [24, 24, 24]]);
        let t = &self.track;
        let base = Mat::rot_y(&e.trig, t.heading[0]).at([t.p[0][0], t.y[0], t.p[0][1]]);
        e.draw(&self.gantry, &base, &[[190, 190, 200], [40, 44, 56], [220, 46, 46], [0; 3]]);
        let off = [30, 30, 34];
        let red = [255, 40, 30];
        let green = [60, 255, 90];
        let lp: Palette = match lights {
            1..=3 => [if lights >= 1 { red } else { off }, if lights >= 2 { red } else { off }, if lights >= 3 { red } else { off }, [40, 44, 56]],
            4 => [green, green, green, [40, 44, 56]],
            _ => [off, off, off, [40, 44, 56]],
        };
        e.draw_with(&self.start_lights, &base, &lp, Opts { emit: if lights > 0 { 0b0111 } else { 0 }, ..Opts::default() });
        let night = self.time == Time::Night;
        let far = (e.fog_far as i64 >> 8) + (24 << 8);
        let far2 = far * far;
        let near = |o: &Inst| {
            let (dx, dz) = ((o.m[9] - cam[0]) as i64 >> 8, (o.m[11] - cam[2]) as i64 >> 8);
            dx * dx + dz * dz <= far2
        };
        if night {
            // pools of the street lamps first: they lie under everything that stands
            for o in self.props[..self.np].iter().filter(|o| o.mesh == M_LAMP && near(o)) {
                let m = o.mat();
                let c = [[-1.6, -1.6], [1.6, -1.6], [1.6, 1.6], [-1.6, 1.6]].map(|[x, z]| m.apply([q(1.9 + x * 1.6), q(0.1), q(z * 1.6)]));
                self.lights.pool(e, cam, c, false, lights::WARM, -20);
            }
        }
        for o in self.props[..self.np].iter().filter(|o| near(o)) {
            let m = o.mat();
            let mesh = &self.meshes[o.mesh as usize];
            let pal = &self.pals[o.pal as usize];
            let emit = if night && (o.mesh == M_LAMP || (M_TOWER..M_TOWER + 4).contains(&o.mesh)) { 0b1000 } else { 0 };
            e.draw_with(mesh, &m, pal, Opts { emit, ..Opts::default() });
        }
        if night {
            for o in self.props[..self.np].iter().filter(|o| o.mesh == M_LAMP && near(o)) {
                let head = o.mat().apply([q(1.75), q(4.7), 0]);
                self.lights.spot(e, cam, head, q(1.1), lights::WARM, 0);
            }
        }
    }

    /// The land and the road with textures: each square of the land and each piece of road on its own, near ones only.
    fn draw_textured(&self, e: &mut Engine, cam: [i32; 3]) {
        // the depth goes evenly over the world: from three points the depth of any
        let d0 = e.eye([0; 3])[2] as i64;
        let per = [[1 << 16, 0, 0], [0, 1 << 16, 0], [0, 0, 1 << 16]].map(|p| e.eye(p)[2] as i64 - d0);
        let depth = |p: [i32; 3]| (d0 + ((per[0] * p[0] as i64 + per[1] * p[1] as i64 + per[2] * p[2] as i64) >> 16)) as i32;
        let (near, far) = (e.fog_near, e.fog_far);
        let (w, focal) = (e.w as i64, e.focal().max(1) as i64);
        let seen = |e: &Engine, at: [i32; 3], r: i32| {
            let v = e.eye(at);
            v[2] + r > 0 && v[2] - r < far && (v[0].abs() as i64 - r as i64) * focal <= (v[2] as i64 + r as i64) * w / 2
        };
        let corner = |p: [i32; 3], u: i32, v: i32| Corner { p, u, v, light: Lum { l: skin::fog_light(depth(p), near, far), u: 0, v: 0 } };
        let up = |c: [Corner; 4]| {
            let (a, b, d) = (c[0].p, c[1].p, c[3].p);
            let (e0, e2, f0, f2) = ((b[0] - a[0]) as i64, (b[2] - a[2]) as i64, (d[0] - a[0]) as i64, (d[2] - a[2]) as i64);
            if e2 * f0 - e0 * f2 >= 0 { c } else { [c[0], c[3], c[2], c[1]] }
        };
        // the land
        let [x0, z0] = self.g0;
        let [nx, nz] = self.gn;
        let reach = far + TILE;
        let cell = |c: i32, o: i32, n: usize| (((c - o) / TILE).clamp(0, n as i32 - 1)) as usize;
        let (i0, i1) = (cell(cam[0] - reach, x0, nx), cell(cam[0] + reach, x0, nx));
        let (j0, j1) = (cell(cam[2] - reach, z0, nz), cell(cam[2] + reach, z0, nz));
        let (ground, rock) = (self.skin.ground_relief(), self.skin.rock_relief());
        for j in j0..j1.min(nz.saturating_sub(1)) {
            for i in i0..i1.min(nx.saturating_sub(1)) {
                let at = |a: usize, b: usize| [x0 + (i + a) as i32 * TILE, self.hgrid[(j + b) * MAX_GV + i + a], z0 + (j + b) as i32 * TILE];
                let p = [at(0, 0), at(0, 1), at(1, 1), at(1, 0)];
                let mid = [p[0][0] + TILE / 2, (p[0][1] + p[2][1]) / 2, p[0][2] + TILE / 2];
                if !seen(e, mid, TILE * 3 / 4 + (p[0][1] - p[2][1]).abs()) {
                    continue;
                }
                let bits = self.tiles[j * MAX_GV + i];
                let class = (bits & 3) as usize;
                let c = if bits & ROCK != 0 {
                    let along = if bits & ALONG_Z != 0 { 2 } else { 0 };
                    p.map(|q| corner(q, q[along] * TEXELS, q[1] * TEXELS))
                } else {
                    p.map(|q| corner(q, q[0] * TEXELS, q[2] * TEXELS))
                };
                // the same diagonal as the land the cars drive on
                let c = if bits & OTHER != 0 { [c[1], c[2], c[3], c[0]] } else { c };
                if bits & ROCK != 0 {
                    e.surface(&c, &rock, &self.skin.rock_t[class]);
                } else {
                    e.surface(&c, &ground, &self.skin.ground_t[class]);
                }
            }
        }
        // the road, in two halves: u runs from the outside of the kerb to the middle
        let t = &self.track;
        let road = self.skin.road_relief();
        let side = HALF_W + KERB;
        let full = (skin::WIDE as i32) << 16;
        for i in 0..t.n {
            let k = (i + 1) % t.n;
            let at = |s: usize, o: i32| {
                let b = t.beside(s, o);
                [b[0], t.y[s] + LIFT, b[1]]
            };
            let mid = [(t.p[i][0] + t.p[k][0]) / 2, (t.y[i] + t.y[k]) / 2 + LIFT, (t.p[i][1] + t.p[k][1]) / 2];
            let len = (t.p[k][0] - t.p[i][0]).abs().max((t.p[k][1] - t.p[i][1]).abs());
            if !seen(e, mid, side + len / 2 + (t.y[i] - t.y[k]).abs()) {
                continue;
            }
            let (v0, v1) = (((i & 1) as i32 * 64) << 16, ((i & 1) as i32 * 64 + 64) << 16);
            for o in [-side, side] {
                let c = [corner(at(i, o), 0, v0), corner(at(i, 0), full, v0), corner(at(k, 0), full, v1), corner(at(k, o), 0, v1)];
                e.surface_biased(&up(c), &road, &self.skin.road_t, 8);
            }
        }
    }

    /// Road height and slope under a car at `pos` near sample `idx`.
    pub fn height(&self, idx: usize, pos: [i32; 2]) -> (i32, i32) {
        let (y, s) = self.track.height_near(idx, pos);
        (y + LIFT, s)
    }

}
