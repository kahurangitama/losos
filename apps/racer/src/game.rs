//! World, cars, rules and heads-up display of the racer.
use crate::track::{Track, HALF_W, KERB, N};
use sc_3d::mesh::mulq;
use sc_3d::*;
use sc_sdk::{key, rgb};

pub const LAPS: i32 = 3;
const NCARS: usize = 4; // car 0 is the player
const CH: usize = 4; // samples per road chunk
const NCH: usize = N / CH;
const GROUND_CH: usize = 6; // ground chunks per side
const GROUND_TILE: i32 = 12 << 16;
const NTREES: usize = 56;
const WALL: i32 = 18 << 16; // invisible wall beside the road
const VMAX: i32 = 34 << 16;
const VMAX_OFF: i32 = 13 << 16;
const COUNTDOWN_MS: i32 = 3400;

const ROAD: Palette = [[88, 88, 94], [102, 102, 108], [212, 40, 40], [240, 240, 240]];
const GROUND: Palette = [[62, 142, 62], [52, 126, 56], [62, 142, 62], [52, 126, 56]];
const WHEEL: Palette = [[28, 28, 30], [160, 160, 165], [28, 28, 30], [28, 28, 30]];
const SHADOW: Palette = [[26, 58, 26]; 4];
const TRUNK: Palette = [[112, 76, 42]; 4];
const FOLIAGE: [Palette; 2] = [[[30, 110, 46], [38, 128, 54], [30, 110, 46], [38, 128, 54]], [[24, 96, 60], [30, 112, 70], [24, 96, 60], [30, 112, 70]]];
const FINISH: Palette = [[240, 240, 240], [24, 24, 24], [240, 240, 240], [24, 24, 24]];
const GANTRY: Palette = [[190, 190, 200], [215, 50, 50], [190, 190, 200], [215, 50, 50]];
const CAR_PAL: [[[u8; 3]; 3]; NCARS] = [
    [[230, 50, 50], [250, 120, 90], [60, 70, 90]],
    [[50, 110, 230], [120, 170, 250], [60, 70, 90]],
    [[250, 200, 40], [255, 230, 120], [60, 70, 90]],
    [[60, 190, 90], [130, 230, 150], [60, 70, 90]],
];

fn car_palette(i: usize) -> Palette {
    let c = CAR_PAL[i];
    [c[0], c[2], [190, 30, 30], [250, 240, 190]]
}

#[derive(Clone, Copy, Default)]
pub struct Input {
    pub gas: bool,
    pub brake: bool,
    pub left: bool,
    pub right: bool,
}

impl Input {
    pub fn from_keys(held: u32) -> Input {
        let k = |a: u16, b: u16| held & (1 << a) != 0 || held & (1 << b) != 0;
        Input { gas: k(key::UP, key::DIGIT0 + 2), brake: k(key::DOWN, key::DIGIT0 + 8), left: k(key::LEFT, key::DIGIT0 + 4), right: k(key::RIGHT, key::DIGIT0 + 6) }
    }
}

#[derive(Clone, Copy, Default)]
struct Car {
    pos: [i32; 2],
    /// Heading in 1/16 of an angle unit (65536 = one turn).
    hd: i32,
    /// Forward speed (Q16 units per second).
    speed: i32,
    /// Steering lock, -256..256.
    steer: i32,
    wheel: i32,
    /// AI: position along the track in samples (Q16), lane offset, skill (percent of the corner cap).
    s: i32,
    lane: i32,
    skill: i32,
    phase: i32,
    idx: usize,
    crossings: i32,
    finished_at: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Countdown,
    Racing,
    Over,
}

impl Default for Phase {
    fn default() -> Phase {
        Phase::Countdown
    }
}

#[derive(Clone, Copy)]
struct Assets {
    road: [Mesh; NCH],
    ground: [Mesh; GROUND_CH * GROUND_CH],
    body: Mesh,
    cabin: Mesh,
    wing: Mesh,
    wheel: Mesh,
    shadow: Mesh,
    trunk: Mesh,
    cone_big: Mesh,
    cone_small: Mesh,
    start: Mesh,
    pole: Mesh,
    beam: Mesh,
}

pub struct Game {
    track: Track,
    a: Assets,
    cars: [Car; NCARS],
    trees: [[i32; 3]; NTREES],
    mini: [[u8; 2]; N],
    phase: Phase,
    phase_ms: i32,
    race_ms: i32,
    lap_start_ms: i32,
    max_cross: i32,
    best_lap_ms: i32,
    last_lap_ms: i32,
    place: i32,
    cam_yaw: i32,
    cam_pos: [i32; 3],
}

fn flat_quad(p: &mut Pool, hx: i32, hz: i32, y: i32, slot: u8) -> Mesh {
    let m = p.begin();
    let a = p.vert(-hx, y, -hz);
    let b = p.vert(hx, y, -hz);
    let c = p.vert(hx, y, hz);
    let d = p.vert(-hx, y, hz);
    p.quad(a, b, c, d, slot, [0, y - (1 << 20), 0]);
    p.end(m)
}

fn q(x: f32) -> i32 {
    (x * 65536.0) as i32
}

impl Game {
    pub fn build(&mut self, e: &mut Engine) {
        self.track.build();
        e.fog_near = 28 << 16;
        e.fog_far = 85 << 16;
        e.horizon = 104;
        e.sky_top = [70, 120, 205];
        e.sky_horizon = [200, 222, 242];
        let tr = &e.trig;
        let p = &mut e.pool;
        let t = &self.track;
        let a = &mut self.a;

        // road in chunks of CH samples: kerb | road | centre line | road | kerb
        let lines = q(0.12);
        let offs = [-(HALF_W + KERB), -HALF_W, -lines, lines, HALF_W, HALF_W + KERB];
        for c in 0..NCH {
            let m = p.begin();
            let mut ids = [[0usize; 6]; CH + 1];
            for k in 0..=CH {
                let i = (c * CH + k) % N;
                let r = t.right(i);
                for (j, &o) in offs.iter().enumerate() {
                    ids[k][j] = p.vert(t.p[i][0] + mulq(o, r[0]), 0, t.p[i][1] + mulq(o, r[1]));
                }
            }
            for k in 0..CH {
                let i = c * CH + k;
                let below = [t.p[i % N][0], -(1 << 20), t.p[i % N][1]];
                let road = ((i / 2) & 1) as u8;
                let kerb = 2 + (i & 1) as u8;
                for j in 0..5 {
                    let slot = match j {
                        0 | 4 => kerb,
                        2 => if i & 1 == 0 { 3 } else { road },
                        _ => road,
                    };
                    p.quad(ids[k][j], ids[k + 1][j], ids[k + 1][j + 1], ids[k][j + 1], slot, below);
                }
            }
            a.road[c] = p.end(m);
        }

        // ground
        let span = GROUND_TILE * 4;
        let ox = -(span * GROUND_CH as i32) / 2;
        for cz in 0..GROUND_CH {
            for cx in 0..GROUND_CH {
                a.ground[cz * GROUND_CH + cx] = p.grid(4, 4, GROUND_TILE, ox + cx as i32 * span, ox + cz as i32 * span, 0, [0, 1], 0);
            }
        }

        // start line across the road at sample 0, two rows of ten
        {
            let m = p.begin();
            let (r, tg, c0) = (t.right(0), t.t[0], t.p[0]);
            let cell = 2 * HALF_W / 10;
            let depth = q(1.0);
            let at = |across: i32, along: i32| (c0[0] + mulq(across, r[0]) + mulq(along, tg[0]), c0[1] + mulq(across, r[1]) + mulq(along, tg[1]));
            let below = [c0[0], -(1 << 20), c0[1]];
            for j in 0..2i32 {
                for i in 0..10i32 {
                    let (x0, x1) = (-HALF_W + i * cell, -HALF_W + (i + 1) * cell);
                    let (z0, z1) = ((j - 1) * depth, j * depth);
                    let v: [usize; 4] = [at(x0, z0), at(x1, z0), at(x1, z1), at(x0, z1)].map(|(x, z)| p.vert(x, 0, z));
                    p.quad(v[0], v[1], v[2], v[3], ((i + j) & 1) as u8, below);
                }
            }
            a.start = p.end(m);
        }
        a.pole = p.boxm(q(0.2), q(2.6), q(0.2), [0; 6]);
        a.beam = p.boxm(HALF_W + q(1.7), q(0.4), q(0.25), [1, 1, 0, 1, 1, 1]);

        // car parts, trees
        a.body = p.boxm(q(0.85), q(0.3), q(1.75), [2, 3, 0, 0, 0, 0]);
        a.cabin = p.boxm(q(0.68), q(0.24), q(0.85), [1, 1, 0, 0, 1, 1]);
        a.wing = p.boxm(q(0.8), q(0.05), q(0.22), [0; 6]);
        a.wheel = p.cylinder(tr, Axis::X, q(0.38), q(0.32), 8, [0, 1]);
        a.shadow = flat_quad(p, q(1.15), q(2.05), 0, 0);
        a.trunk = p.boxm(q(0.22), q(0.7), q(0.22), [0; 6]);
        a.cone_big = p.cone(tr, q(1.7), q(4.2), 7, [0, 1]);
        a.cone_small = p.cone(tr, q(1.2), q(3.0), 6, [0, 1]);

        // trees scattered beside the road, never on it
        let mut rng = 12345u32;
        let mut next = move || {
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            rng >> 8
        };
        let clear2 = ((HALF_W + KERB) as i64 + q(3.0) as i64).pow(2);
        let mut n = 0;
        let mut tries = 0;
        while n < NTREES && tries < 4000 {
            tries += 1;
            let i = next() as usize % N;
            let side = if next() & 1 == 0 { 1 } else { -1 };
            let off = (HALF_W + KERB + q(3.0)) + (next() % (22 * 256)) as i32 * 256;
            let r = t.right(i);
            let pos = [t.p[i][0] + side * mulq(off, r[0]), t.p[i][1] + side * mulq(off, r[1])];
            let ok = (0..N).all(|j| {
                let (dx, dz) = ((pos[0] - t.p[j][0]) as i64, (pos[1] - t.p[j][1]) as i64);
                dx * dx + dz * dz >= clear2
            });
            if ok {
                self.trees[n] = [pos[0], pos[1], (next() & 1) as i32];
                n += 1;
            }
        }
        for i in n..NTREES {
            self.trees[i] = [1 << 30, 1 << 30, 0];
        }

        // minimap: track outline scaled into a 0..255 square
        for i in 0..N {
            let f = |v: i32| (((v >> 16) + 105) * 255 / 210).clamp(0, 255) as u8;
            self.mini[i] = [f(t.p[i][0]), f(t.p[i][1])];
        }
    }

    pub fn reset(&mut self) {
        let t = &self.track;
        // grid: two columns, two rows behind the line; the player starts in the last slot
        const SLOTS: [(i32, i32); NCARS] = [(-3, -3), (-3, 3), (-8, -3), (-8, 3)];
        const AI_FOR_SLOT: [usize; NCARS] = [1, 2, 3, 0];
        for (slot, &(back, lane)) in SLOTS.iter().enumerate() {
            let i = AI_FOR_SLOT[slot];
            let s = ((N as i32) << 16) + back * 65536 / 4;
            let (pos, tan, hd) = t.at(s);
            let r = [tan[1], -tan[0]];
            let off = lane << 16;
            let mut c = Car::default();
            c.pos = [pos[0] + mulq(off, r[0]), pos[1] + mulq(off, r[1])];
            c.hd = hd << 4;
            c.s = s;
            c.lane = off;
            c.skill = 88 + 5 * i as i32;
            c.phase = i as i32 * 900;
            c.idx = (s >> 16) as usize % N;
            self.cars[i] = c;
        }
        self.phase = Phase::Countdown;
        self.phase_ms = 0;
        self.race_ms = 0;
        self.lap_start_ms = 0;
        self.max_cross = 0;
        self.best_lap_ms = 0;
        self.last_lap_ms = 0;
        self.place = NCARS as i32;
        self.cam_yaw = self.cars[0].hd;
        self.cam_pos = [0; 3];
    }

    pub fn finished(&self) -> bool {
        self.phase == Phase::Over
    }

    /// Distance covered, in samples (negative before the line): for ranking.
    fn progress(&self, i: usize) -> i32 {
        let c = &self.cars[i];
        if i == 0 {
            (c.crossings - 1) * N as i32 * 16 + c.idx as i32 * 16
        } else {
            ((c.s >> 12) as i32) - N as i32 * 16
        }
    }

    pub fn update(&mut self, inp: Input, dt: i32, tr: &Trig) {
        self.phase_ms += dt;
        match self.phase {
            Phase::Countdown => {
                if self.phase_ms >= COUNTDOWN_MS {
                    self.phase = Phase::Racing;
                    self.phase_ms = 0;
                }
            }
            Phase::Racing => self.race_ms += dt,
            Phase::Over => {}
        }
        let go = self.phase != Phase::Countdown;
        let over = self.phase == Phase::Over;
        let mut input = if go && !over { inp } else { Input::default() };
        if over {
            input.brake = true;
        }
        self.step_player(input, dt, go, tr);
        if go {
            for i in 1..NCARS {
                self.step_ai(i, dt, tr);
            }
        }
        self.collide();
        self.update_rules();

        // chase camera: heading lags a little, which makes corners readable
        let c = self.cars[0];
        let d = ((c.hd - self.cam_yaw + 32768) & 65535) - 32768;
        self.cam_yaw += (d as i64 * (8 * dt as i64).min(1000) / 1000) as i32;
    }

    fn step_player(&mut self, inp: Input, dt: i32, go: bool, tr: &Trig) {
        let t = &self.track;
        let c = &mut self.cars[0];
        let (nearest, lat) = t.nearest(c.idx, c.pos);
        let off_road = lat.abs() > HALF_W + KERB + q(0.4);
        let vmax = if off_road { VMAX_OFF } else { VMAX } as i64;
        let v = c.speed as i64;
        let mut a: i64 = 0; // Q16 units/s²
        if inp.gas {
            a = (26i64 << 16) * (vmax - v).max(-vmax) / vmax;
        } else if !inp.brake {
            a = if v > 0 { -(5i64 << 16) } else { 5i64 << 16 };
            if off_road && v > vmax {
                a = -(30i64 << 16);
            }
        }
        if inp.brake {
            a = if v > 0 { -(42i64 << 16) } else { -(10i64 << 16) };
            if v <= -(10i64 << 16) {
                a = 0;
            }
        }
        let was = c.speed;
        c.speed = (c.speed + (a * dt as i64 / 1000) as i32).max(-(10 << 16));
        // coasting or braking never reverses by itself
        if !inp.gas && ((was > 0 && c.speed < 0 && !inp.brake) || (was < 0 && c.speed > 0) || (c.speed.abs() < 20000 && !inp.brake && !inp.gas)) {
            c.speed = 0;
        }
        if !go {
            c.speed = 0;
        }

        // steering: the lock follows the keys, turn rate falls with speed, reversing flips it
        let target = (inp.right as i32 - inp.left as i32) * 256;
        let rate = if target == 0 { 1400 } else { 900 } * dt / 1000;
        c.steer += (target - c.steer).clamp(-rate, rate);
        let sp = c.speed.abs() as i64;
        let grip = (sp * 100 / (7 << 16)).min(100);
        let slow = 100 - sp * 40 / VMAX as i64;
        let omega = c.steer as i64 * 1475 / 256 * grip / 100 * slow.max(40) / 100; // angle units/s
        let dir = if c.speed < 0 { -1 } else { 1 };
        c.hd = (c.hd + (dir * omega * 16 * dt as i64 / 1000) as i32) & 65535;

        let ang = c.hd >> 4;
        let (s, co) = (tr.sin(ang), tr.cos(ang));
        let step = c.speed as i64 * dt as i64 / 1000;
        c.pos[0] += ((s as i64 * step) >> 14) as i32;
        c.pos[1] += ((co as i64 * step) >> 14) as i32;
        c.wheel = (c.wheel + (c.speed as i64 * dt as i64 / 1000 * 1715 * 16 >> 16) as i32) & 65535;

        // invisible walls well outside the kerbs
        let (idx, lat) = t.nearest(nearest, c.pos);
        if lat.abs() > WALL {
            let r = t.right(idx);
            let over = lat - lat.signum() * WALL;
            c.pos[0] -= mulq(over, r[0]);
            c.pos[1] -= mulq(over, r[1]);
            c.speed = c.speed * 9 / 10;
        }
        let prev = c.idx;
        c.idx = idx;
        let n = N;
        if prev >= n * 3 / 4 && idx < n / 4 {
            c.crossings += 1;
        } else if prev < n / 4 && idx >= n * 3 / 4 {
            c.crossings -= 1;
        }
    }

    fn step_ai(&mut self, i: usize, dt: i32, tr: &Trig) {
        let t = &self.track;
        let gap = (self.progress(i) - self.progress(0)) / 16; // samples ahead of the player
        let c = &mut self.cars[i];
        let idx = (c.s >> 16) as usize % N;
        // rubber band: ease off when far ahead, push when far behind
        let band = 100 - (gap.clamp(-30, 30) * 3) / 2;
        let target = (t.corner_cap[idx] as i64 * c.skill as i64 / 100 * band as i64 / 100) as i32;
        let acc = if target > c.speed { 14 << 16 } else { -(25 << 16) };
        c.speed += ((acc as i64 * dt as i64 / 1000) as i32).clamp(-(target - c.speed).abs(), (target - c.speed).abs());
        let seg = t.seg[idx].max(1) as i64;
        c.s += (c.speed as i64 * dt as i64 / 1000 * 65536 / seg) as i32;
        c.wheel = (c.wheel + (c.speed as i64 * dt as i64 / 1000 * 1715 * 16 >> 16) as i32) & 65535;
        c.phase += dt;
        let (pos, tan, hd) = t.at(c.s);
        let r = [tan[1], -tan[0]];
        let lane = c.lane + mulq(q(1.4), tr.sin(c.phase * 4096 / 6000));
        c.pos = [pos[0] + mulq(lane, r[0]), pos[1] + mulq(lane, r[1])];
        c.hd = hd << 4;
        c.idx = (c.s >> 16) as usize % N;
        c.crossings = (c.s >> 16) / N as i32;
    }

    /// Keep the player out of the computer cars (they follow the line and do not budge).
    fn collide(&mut self) {
        for i in 1..NCARS {
            let (p, o) = (self.cars[0].pos, self.cars[i].pos);
            let (dx, dz) = ((p[0] - o[0]) as i64, (p[1] - o[1]) as i64);
            let d2 = dx * dx + dz * dz;
            let min = q(2.0) as i64;
            if d2 < min * min && d2 > 0 {
                let d = sc_3d::math::isqrt(d2 as u64) as i64;
                let push = min - d;
                let me = &mut self.cars[0];
                me.pos[0] += (dx * push / d) as i32;
                me.pos[1] += (dz * push / d) as i32;
                let ai_speed = self.cars[i].speed;
                let me = &mut self.cars[0];
                if me.speed > ai_speed {
                    me.speed = (ai_speed + me.speed) / 2 - (1 << 16);
                }
            }
        }
    }

    fn update_rules(&mut self) {
        let me = self.cars[0];
        let mut place = 1;
        for i in 1..NCARS {
            if self.progress(i) > self.progress(0) {
                place += 1;
            }
        }
        if self.phase == Phase::Racing {
            self.place = place;
            // crossing the line: the first time starts lap 1, each later one closes a lap (reversing does not count twice)
            if me.crossings > self.max_cross {
                self.max_cross = me.crossings;
                if me.crossings >= 2 {
                    let lap = self.race_ms - self.lap_start_ms;
                    self.last_lap_ms = lap;
                    if self.best_lap_ms == 0 || lap < self.best_lap_ms {
                        self.best_lap_ms = lap;
                    }
                }
                self.lap_start_ms = self.race_ms;
                if me.crossings > LAPS {
                    self.phase = Phase::Over;
                    self.phase_ms = 0;
                    self.cars[0].finished_at = self.race_ms;
                }
            }
        }
    }

    // ----- drawing -----

    pub fn render(&mut self, e: &mut Engine) {
        let c = self.cars[0];
        let ang = self.cam_yaw >> 4;
        let (s, co) = (e.trig.sin(ang) as i64, e.trig.cos(ang) as i64);
        let dist = (8.0 * 65536.0) as i64;
        let cam = Camera {
            pos: [c.pos[0] - ((s * dist) >> 14) as i32, q(3.3), c.pos[1] - ((co * dist) >> 14) as i32],
            yaw: ang,
            pitch: -160,
        };
        self.cam_pos = cam.pos;
        e.begin_frame(&cam);
        let a = &self.a;
        for m in &a.ground {
            e.draw(m, &Mat::IDENT, &GROUND);
        }
        for m in &a.road {
            e.draw_decal(m, &Mat::IDENT, &ROAD);
        }
        e.draw_decal(&a.start, &Mat::IDENT, &FINISH);
        self.draw_gantry(e);
        for t in &self.trees {
            if t[0] == 1 << 30 {
                continue;
            }
            let (dx, dz) = ((t[0] - cam.pos[0]) as i64 >> 8, (t[1] - cam.pos[2]) as i64 >> 8);
            if dx * dx + dz * dz > (86i64 << 8).pow(2) {
                continue;
            }
            e.draw(&a.trunk, &Mat::IDENT.at([t[0], q(0.7), t[1]]), &TRUNK);
            let (cone, pal) = if t[2] == 0 { (&a.cone_big, &FOLIAGE[0]) } else { (&a.cone_small, &FOLIAGE[1]) };
            e.draw(cone, &Mat::IDENT.at([t[0], q(1.2), t[1]]), pal);
        }
        for i in (0..NCARS).rev() {
            self.draw_car(e, i);
        }
        self.draw_hud(e);
    }

    fn draw_gantry(&self, e: &mut Engine) {
        let t = &self.track;
        let base = Mat::rot_y(&e.trig, t.heading[0]).at([t.p[0][0], 0, t.p[0][1]]);
        for side in [-1, 1] {
            let m = base.mul(&Mat::IDENT.at([side * (HALF_W + q(1.7)), q(2.6), 0]));
            e.draw(&self.a.pole, &m, &GANTRY);
        }
        let m = base.mul(&Mat::IDENT.at([0, q(5.2), 0]));
        e.draw(&self.a.beam, &m, &GANTRY);
    }

    fn draw_car(&self, e: &mut Engine, i: usize) {
        let c = &self.cars[i];
        let a = &self.a;
        let pal = car_palette(i);
        let ang = c.hd >> 4;
        let car = Mat::rot_y(&e.trig, ang).at([c.pos[0], 0, c.pos[1]]);
        let part = |off: [i32; 3]| car.mul(&Mat::IDENT.at(off));
        let spin = c.wheel >> 4;
        let steer = c.steer * 130 / 256; // about 11 degrees
        let wheel = |x: i32, z: i32, front: bool| {
            let rot = if front { Mat::rot_y(&e.trig, steer).mul(&Mat::rot_x(&e.trig, spin)) } else { Mat::rot_x(&e.trig, spin) };
            car.mul(&rot.at([x, q(0.38), z]))
        };
        let wheels = [wheel(q(-0.95), q(1.15), true), wheel(q(0.95), q(1.15), true), wheel(q(-0.95), q(-1.15), false), wheel(q(0.95), q(-1.15), false)];
        e.draw_decal(&a.shadow, &Mat::rot_y(&e.trig, ang).at([c.pos[0], 0, c.pos[1]]), &SHADOW);
        e.draw(&a.body, &part([0, q(0.62), 0]), &pal);
        e.draw(&a.cabin, &part([0, q(1.16), q(-0.2)]), &pal);
        e.draw(&a.wing, &part([0, q(1.12), q(-1.65)]), &pal);
        for w in &wheels {
            e.draw(&a.wheel, w, &WHEEL);
        }
    }

    fn draw_hud(&self, e: &mut Engine) {
        let u = e.unit();
        let (w, h) = (e.w as i32, e.h as i32);
        let white = rgb(255, 255, 255);
        let yellow = rgb(255, 220, 60);
        let c = &self.cars[0];

        let lap = c.crossings.clamp(1, LAPS);
        let l = Txt::new().s("LAP ").n(lap as u32).s("/").n(LAPS as u32);
        e.text(2 * u, 2 * u, l.as_str(), u, white);
        let t = Txt::new().time_ms(self.race_ms as u32);
        e.text(2 * u, 9 * u, t.as_str(), u, white);
        if self.best_lap_ms > 0 {
            let b = Txt::new().s("BEST ").time_ms(self.best_lap_ms as u32);
            e.text(2 * u, 16 * u, b.as_str(), u, yellow);
        }

        let kmh = (c.speed.max(0) as i64 * 4 >> 16) as u32;
        let sp = Txt::new().n(kmh).s(" KMH");
        e.text(2 * u, h - 8 * u, sp.as_str(), u, white);
        // speed bar
        let bar = (c.speed.max(0) as i64 * (30 * u) as i64 / VMAX as i64) as i32;
        e.rect(2 * u, h - 11 * u, 30 * u, 2 * u, rgb(30, 30, 30));
        e.rect(2 * u, h - 11 * u, bar.min(30 * u), 2 * u, if kmh > 120 { rgb(255, 90, 60) } else { rgb(90, 220, 90) });

        let pl = Txt::new().n(self.place as u32).s("/").n(NCARS as u32);
        e.text(w - font::width(pl.len(), u * 2) - 3 * u, h - 12 * u, pl.as_str(), u * 2, yellow);

        // minimap, top right
        let size = 36 * u;
        let (mx, my) = (w - size - 2 * u, 2 * u);
        e.rect(mx - u, my - u, size + 2 * u, size + 2 * u, rgb(20, 20, 24));
        for p in &self.mini {
            e.rect(mx + p[0] as i32 * (size - u) / 255, my + p[1] as i32 * (size - u) / 255, u, u, rgb(150, 150, 160));
        }
        for i in (0..NCARS).rev() {
            let p = self.cars[i].pos;
            let f = |v: i32| (((v >> 16) + 105) * 255 / 210).clamp(0, 255) as i32;
            let col = if i == 0 { rgb(255, 255, 255) } else { let c = CAR_PAL[i][0]; rgb(c[0], c[1], c[2]) };
            e.rect(mx + f(p[0]) * (size - u) / 255 - u / 2, my + f(p[1]) * (size - u) / 255 - u / 2, 2 * u, 2 * u, col);
        }

        match self.phase {
            Phase::Countdown => {
                let left = (COUNTDOWN_MS - self.phase_ms + 999) / 1000;
                let s = if left > 3 { Txt::new().s("READY") } else { Txt::new().n(left.max(1) as u32) };
                let big = u * 4;
                e.text((w - font::width(s.len(), big)) / 2, h / 3, s.as_str(), big, yellow);
            }
            Phase::Racing => {
                if self.phase_ms < 900 {
                    let big = u * 4;
                    e.text((w - font::width(2, big)) / 2, h / 3, "GO", big, rgb(120, 255, 120));
                }
            }
            Phase::Over => {
                let big = u * 2;
                let s = Txt::new().s("FINISH");
                e.text((w - font::width(s.len(), big)) / 2, h / 4, s.as_str(), big, yellow);
                let p = Txt::new().s("PLACE ").n(self.place as u32).s("/").n(NCARS as u32);
                e.text((w - font::width(p.len(), u * 2)) / 2, h / 4 + 14 * u, p.as_str(), u * 2, white);
                let tt = Txt::new().s("TIME ").time_ms(self.cars[0].finished_at as u32);
                e.text((w - font::width(tt.len(), u)) / 2, h / 4 + 28 * u, tt.as_str(), u, white);
                if self.best_lap_ms > 0 {
                    let b = Txt::new().s("BEST LAP ").time_ms(self.best_lap_ms as u32);
                    e.text((w - font::width(b.len(), u)) / 2, h / 4 + 36 * u, b.as_str(), u, white);
                }
                let k = Txt::new().s("OK = RACE AGAIN");
                e.text((w - font::width(k.len(), u)) / 2, h / 4 + 46 * u, k.as_str(), u, white);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeroed<T>() -> Box<T> {
        let layout = std::alloc::Layout::new::<T>();
        // SAFETY: both Engine and Game are plain integers; all-zero is valid.
        unsafe { Box::from_raw(std::alloc::alloc_zeroed(layout) as *mut T) }
    }

    fn rig() -> (Box<Engine>, Box<Game>) {
        let mut e = zeroed::<Engine>();
        e.init();
        let mut g = zeroed::<Game>();
        g.build(&mut e);
        g.reset();
        (e, g)
    }

    const GAS: Input = Input { gas: true, brake: false, left: false, right: false };

    /// A driver that follows the road: steers by the lateral offset and heading error to the centre line.
    fn drive(g: &mut Game, e: &Engine, dt: i32) -> Input {
        let t = &g.track;
        let c = &g.cars[0];
        let (idx, lat) = t.nearest(c.idx, c.pos);
        let ahead = (idx + 3) % N;
        let want = t.heading[ahead] - (lat >> 13).clamp(-300, 300);
        let diff = crate::track::angle_diff(want, c.hd >> 4);
        let _ = (e, dt);
        Input { gas: c.speed < 24 << 16, brake: false, left: diff < -40, right: diff > 40 }
    }

    #[test]
    fn nothing_moves_during_the_countdown_then_everyone_goes() {
        let (e, mut g) = rig();
        for _ in 0..50 {
            g.update(GAS, 20, &e.trig);
        }
        assert!(g.phase == Phase::Countdown);
        assert_eq!(g.cars[0].speed, 0);
        assert!(g.cars.iter().all(|c| c.speed == 0));
        for _ in 0..150 {
            g.update(GAS, 20, &e.trig);
        }
        assert!(g.phase == Phase::Racing);
        assert!(g.cars[0].speed > 10 << 16, "player speed {}", g.cars[0].speed >> 16);
        assert!(g.cars[1..].iter().all(|c| c.speed > 5 << 16));
    }

    #[test]
    fn a_following_driver_completes_three_laps_and_the_race_ends() {
        let (e, mut g) = rig();
        let mut frames = 0;
        while !g.finished() && frames < 60 * 50 * 3 {
            let inp = drive(&mut g, &e, 20);
            g.update(inp, 20, &e.trig);
            frames += 1;
        }
        assert!(g.finished(), "race did not finish in {frames} frames (crossings {}, idx {})", g.cars[0].crossings, g.cars[0].idx);
        assert_eq!(g.cars[0].crossings, LAPS + 1);
        assert!(g.best_lap_ms > 10_000 && g.best_lap_ms < 60_000, "best lap {} ms", g.best_lap_ms);
        assert!(g.place >= 1 && g.place <= NCARS as i32);
    }

    #[test]
    fn driving_straight_into_the_grass_is_slow_and_walled_in() {
        let (e, mut g) = rig();
        for _ in 0..200 {
            g.update(GAS, 20, &e.trig); // countdown, then flat out with no steering
        }
        for _ in 0..800 {
            g.update(GAS, 20, &e.trig);
        }
        let c = g.cars[0];
        let (_, lat) = g.track.nearest(c.idx, c.pos);
        assert!(lat.abs() <= WALL + (1 << 16), "escaped the walls: {}", lat >> 16);
        assert!(c.speed <= VMAX_OFF + (4 << 16) || lat.abs() < HALF_W + KERB, "speed {} off road", c.speed >> 16);
    }

    #[test]
    fn computer_cars_stay_on_the_road_and_lap_in_a_sane_time() {
        let (e, mut g) = rig();
        for _ in 0..(60 * 50) {
            g.update(Input::default(), 20, &e.trig);
            for i in 1..NCARS {
                let (_, lat) = g.track.nearest(g.cars[i].idx, g.cars[i].pos);
                assert!(lat.abs() < HALF_W, "car {i} left the road ({} units)", lat >> 16);
            }
        }
        // after a minute at ~25 u/s they have gone a few laps' worth of distance
        assert!(g.cars[1..].iter().all(|c| c.crossings >= 2), "{:?}", g.cars[1..].iter().map(|c| c.crossings).collect::<Vec<_>>());
    }

    #[test]
    fn braking_stops_and_reverses_slowly_and_restart_resets() {
        let (e, mut g) = rig();
        for _ in 0..300 {
            g.update(GAS, 20, &e.trig);
        }
        assert!(g.cars[0].speed > 15 << 16);
        let brake = Input { brake: true, ..Input::default() };
        for _ in 0..150 {
            g.update(brake, 20, &e.trig);
        }
        assert!(g.cars[0].speed <= 0 && g.cars[0].speed >= -(10 << 16));
        g.reset();
        assert!(g.phase == Phase::Countdown && g.cars[0].speed == 0 && g.race_ms == 0);
    }

    #[test]
    fn frames_render_at_both_sizes_through_a_whole_lap() {
        let (mut e, mut g) = rig();
        let mut most = 0;
        for half in [true, false] {
            e.set_size(half);
            for f in 0..400 {
                let inp = drive(&mut g, &e, 20);
                g.update(inp, 20, &e.trig);
                if f % 20 == 0 {
                    g.render(&mut e);
                    most = most.max(e.drawn);
                    assert!(e.drawn > 100 && e.drawn < 2500, "frame {f}: {} triangles", e.drawn);
                }
            }
        }
        assert!(most > 200);
    }

    /// `RACER_PPM=/tmp/r.ppm RACER_FRAMES=400 cargo test -p app-racer dump_frame` writes one frame to look at.
    #[test]
    fn dump_frame() {
        let Ok(path) = std::env::var("RACER_PPM") else { return };
        let frames: usize = std::env::var("RACER_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
        let (mut e, mut g) = rig();
        e.set_size(std::env::var("RACER_FULL").is_err());
        for _ in 0..frames {
            let inp = drive(&mut g, &e, 20);
            g.update(inp, 20, &e.trig);
        }
        g.render(&mut e);
        eprintln!("triangles drawn: {}", e.drawn);
        let mut out = format!("P6\n{} {}\n255\n", e.w, e.h).into_bytes();
        for &p in &e.fb[..e.w * e.h] {
            out.extend([((p >> 11) << 3) as u8, (((p >> 5) & 63) << 2) as u8, ((p & 31) << 3) as u8]);
        }
        std::fs::write(path, out).unwrap();
    }
}
