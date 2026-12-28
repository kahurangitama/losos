//! Cars, rules of the race modes and the heads-up display.
//!
//! Modes: a single race, a championship round, a time trial against the ghost of the best lap, elimination (the last
//! car is out each time the leader completes a lap) and checkpoint (beat the clock; every checkpoint gives time).
//! The player's car has its own physics; the computer cars follow the line of the road with lanes for overtaking.
use crate::car::{self, Look, PAINTS, SPECS};
use crate::fx::{Fx, Kind};
use crate::lights;
use crate::shapes::q;
use crate::track::{angle_diff, HALF_W, KERB};
use crate::world::{Time, Weather, World};
use sc_3d::mesh::mulq;
use sc_3d::*;
use sc_sdk::{key, rgb};

pub const MAX_CARS: usize = 6; // car 0 is the player
const WALL: i32 = 18 << 16; // invisible wall beside the road
const COUNTDOWN_MS: i32 = 4000;
pub const GHOST_MAX: usize = 3000; // 5 minutes at 10 samples a second
const GHOST_MS: i32 = 100;
pub const NAMES: [&str; MAX_CARS] = ["YOU", "VIPER", "BLAZE", "NOVA", "RAVEN", "BOLT"];
pub const POINTS: [i32; MAX_CARS] = [10, 7, 5, 3, 2, 1];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Race,
    Cup,
    TimeTrial,
    Elimination,
    Checkpoint,
}

#[derive(Clone, Copy)]
pub struct Setup {
    pub mode: Mode,
    pub track: usize,
    pub reverse: bool,
    pub laps: i32,
    pub opponents: usize,
    /// 0 easy, 1 normal, 2 hard.
    pub level: u8,
    pub car: usize,
    pub paint: usize,
    pub time: Time,
    pub weather: Weather,
    pub seed: u32,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup { mode: Mode::Race, track: 0, reverse: false, laps: 3, opponents: 5, level: 1, car: 0, paint: 0, time: Time::Day, weather: Weather::Clear, seed: 1 }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Input {
    pub gas: bool,
    pub brake: bool,
    pub left: bool,
    pub right: bool,
    pub nitro: bool,
}

impl Input {
    pub fn from_keys(held: u32) -> Input {
        let k = |a: u16, b: u16| held & (1 << a) != 0 || held & (1 << b) != 0;
        Input {
            gas: k(key::UP, key::DIGIT0 + 2),
            brake: k(key::DOWN, key::DIGIT0 + 8),
            left: k(key::LEFT, key::DIGIT0 + 4),
            right: k(key::RIGHT, key::DIGIT0 + 6),
            nitro: k(key::OK, key::DIGIT0 + 5),
        }
    }
}

/// What the race sounds like this frame, for a synthesiser.
#[derive(Clone, Copy, Default)]
pub struct Sfx {
    /// Engine speed 0..1000, throttle held, tyre squeal 0..256, nitro burning, wheels on the grass.
    pub rpm: i32,
    pub throttle: bool,
    pub skid: i32,
    pub boost: bool,
    pub offroad: bool,
    /// One-off sounds (`ev::*` bits) of this frame.
    pub events: u32,
}

pub mod ev {
    pub const BEEP: u32 = 1;
    pub const GO: u32 = 2;
    pub const LAP: u32 = 4;
    pub const RECORD: u32 = 8;
    pub const FINISH: u32 = 16;
    pub const HIT: u32 = 32;
    pub const CHECKPOINT: u32 = 64;
    pub const OUT: u32 = 128;
    pub const WIN: u32 = 256;
    pub const LOSE: u32 = 512;
    pub const BOOST: u32 = 1024;
}

#[derive(Clone, Copy, Default)]
struct Car {
    pos: [i32; 2],
    y: i32,
    pitch: i32,
    /// Heading in 1/16 of an angle unit (65536 = one turn).
    hd: i32,
    /// Forward speed (Q16 units per second).
    speed: i32,
    /// Steering lock, -256..256.
    steer: i32,
    wheel: i32,
    /// AI: position along the track in samples (Q16), lane, the lane it moves to, skill (percent of the corner cap).
    s: i32,
    lane: i32,
    lane_to: i32,
    skill: i32,
    phase: i32,
    idx: usize,
    crossings: i32,
    finished_at: i32,
    /// Finishing place (0 = not finished); out of the race (elimination).
    place_done: i32,
    out: bool,
    kind: usize,
    paint: usize,
    nitro: i32,
    boosting: bool,
    braking: bool,
    lap_start: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Phase {
    #[default]
    Countdown,
    Racing,
    Over,
}

#[derive(Clone, Copy, Default)]
pub struct GhostPt {
    pub x: i16,
    pub z: i16,
    pub hd: u16,
}

/// A recorded lap: positions (1/8 unit) and headings every 100 ms.
pub struct Ghost {
    pub n: usize,
    pub lap_ms: i32,
    pub kind: u8,
    pub paint: u8,
    pub pts: [GhostPt; GHOST_MAX],
}

impl Ghost {
    /// Position (x, z) and heading (1/16 angle units) at `ms` into the lap.
    pub fn at(&self, ms: i32) -> Option<([i32; 2], i32)> {
        if self.n < 2 || ms < 0 {
            return None;
        }
        let i = (ms / GHOST_MS) as usize;
        if i + 1 >= self.n {
            return None;
        }
        let f = (ms % GHOST_MS) as i64 * 65536 / GHOST_MS as i64;
        let (a, b) = (self.pts[i], self.pts[i + 1]);
        let lerp = |x: i16, y: i16| ((x as i64 * 8192) + (((y as i64 - x as i64) * 8192 * f) >> 16)) as i32;
        let dh = ((b.hd as i32 - a.hd as i32 + 32768) & 65535) - 32768;
        Some(([lerp(a.x, b.x), lerp(a.z, b.z)], (a.hd as i32 + ((dh as i64 * f) >> 16) as i32) & 65535))
    }
}

/// Banner in the middle of the screen for a while.
#[derive(Clone, Copy)]
struct Banner {
    text: Txt,
    sub: Txt,
    ms: i32,
    col: u16,
}

pub struct Game {
    pub w: World,
    pub setup: Setup,
    cars: [Car; MAX_CARS],
    pub ncars: usize,
    pub phase: Phase,
    phase_ms: i32,
    pub race_ms: i32,
    max_cross: i32,
    pub best_lap_ms: i32,
    pub last_lap_ms: i32,
    pub laps: [i32; 16],
    pub nlaps: usize,
    pub place: i32,
    cam_yaw: i32,
    cam_y: i32,
    pub cam_view: u8,
    fx: Fx,
    pub sfx: Sfx,
    finish_count: i32,
    banner: Banner,
    /// Elimination: how many have been knocked out.
    elim_done: i32,
    /// Checkpoint: time left (ms), next checkpoint of the lap (1, 2), checkpoints passed.
    pub time_left: i32,
    next_cp: usize,
    pub cps: i32,
    /// Time trial: the ghost to race (best lap) and the lap being recorded.
    pub ghost: Ghost,
    pub rec: Ghost,
    /// A lap better than the ghost was copied into `ghost` (to be saved).
    pub ghost_new: bool,
    wrong_ms: i32,
    hit_ms: i32,
    seed: u32,
    /// Lap record of this layout before the race (for "new record").
    pub record_ms: i32,
}

fn level_skill(level: u8) -> i32 {
    [80, 90, 98][level.min(2) as usize]
}

impl Game {
    /// Build the world for the setup and line the cars up. Keeps `ghost` and `record_ms` as the caller set them.
    pub fn start(&mut self, e: &mut Engine, setup: Setup) {
        self.setup = setup;
        self.w.build(e, setup.track, setup.reverse, setup.time, setup.weather);
        self.reset();
    }

    pub fn reset(&mut self) {
        let setup = self.setup;
        let n = self.w.track.n;
        self.ncars = match setup.mode {
            Mode::TimeTrial => 1,
            Mode::Elimination => 1 + setup.opponents.clamp(2, MAX_CARS - 1),
            _ => 1 + setup.opponents.min(MAX_CARS - 1),
        };
        self.seed = setup.seed | 1;
        // grid: two columns behind the line; the player starts last
        let mut used = [false; PAINTS.len()];
        used[setup.paint % PAINTS.len()] = true;
        for slot in 0..self.ncars {
            let i = if slot == self.ncars - 1 { 0 } else { slot + 1 };
            let back = -3 - 5 * (slot as i32 / 2);
            let lane = if slot % 2 == 0 { -3 } else { 3 };
            let s = ((n as i32) << 16) + back * 65536 / 4;
            let (pos, tan, hd, y) = self.w.track.at(s);
            let r = [tan[1], -tan[0]];
            let off = lane << 16;
            let mut c = Car { pos: [pos[0] + mulq(off, r[0]), pos[1] + mulq(off, r[1])], y, hd: hd << 4, s, lane: off, lane_to: off, idx: (s >> 16) as usize % n, nitro: 350, ..Car::default() };
            if i == 0 {
                c.kind = setup.car % SPECS.len();
                c.paint = setup.paint % PAINTS.len();
            } else {
                let r = self.rnd();
                c.kind = (r % 3) as usize;
                let mut p = (r >> 8) as usize % PAINTS.len();
                while used[p] {
                    p = (p + 1) % PAINTS.len();
                }
                used[p] = true;
                c.paint = p;
                let spread = (self.rnd() % 7) as i32 - 3;
                c.skill = level_skill(setup.level) + spread + 2 * i as i32 - 5;
                c.phase = (self.rnd() % 6000) as i32;
            }
            self.cars[i] = c;
        }
        for c in self.cars.iter_mut().skip(self.ncars) {
            *c = Car { out: true, ..Car::default() };
        }
        self.phase = Phase::Countdown;
        self.phase_ms = 0;
        self.race_ms = 0;
        self.max_cross = 0;
        self.best_lap_ms = 0;
        self.last_lap_ms = 0;
        self.nlaps = 0;
        self.place = self.ncars as i32;
        self.cam_yaw = self.cars[0].hd;
        self.cam_y = self.cars[0].y + q(3.3);
        self.fx.clear();
        self.sfx = Sfx::default();
        self.finish_count = 0;
        self.banner = Banner { text: Txt::new(), sub: Txt::new(), ms: 0, col: 0 };
        self.elim_done = 0;
        self.time_left = self.lap_par_ms() * 6 / 5 + 4000;
        self.next_cp = 1;
        self.cps = 0;
        self.rec.n = 0;
        self.ghost_new = false;
        self.wrong_ms = 0;
        self.hit_ms = 0;
    }

    fn rnd(&mut self) -> u32 {
        let mut x = self.seed | 1;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        x
    }

    /// A lap at the bronze medal speed (ms).
    pub fn lap_par_ms(&self) -> i32 {
        self.medal_ms(2)
    }

    /// Lap time for a medal: 0 gold, 1 silver, 2 bronze (a share of the ideal lap of the track).
    pub fn medal_ms(&self, m: usize) -> i32 {
        let f = crate::tracks::TRACKS[self.setup.track].par[m.min(2)];
        (self.w.track.ideal_ms as i64 * f as i64 / 100) as i32
    }

    pub fn finished(&self) -> bool {
        self.phase == Phase::Over
    }

    pub fn over_ms(&self) -> i32 {
        if self.phase == Phase::Over { self.phase_ms } else { 0 }
    }

    /// Distance covered, in 1/16 samples (negative before the line): for ranking.
    fn progress(&self, i: usize) -> i32 {
        let c = &self.cars[i];
        let n = self.w.track.n as i32;
        if i == 0 {
            (c.crossings - 1) * n * 16 + c.idx as i32 * 16
        } else {
            (c.s >> 12) - n * 16
        }
    }

    pub fn laps_total(&self) -> i32 {
        match self.setup.mode {
            Mode::TimeTrial => self.setup.laps.max(3),
            Mode::Elimination => self.ncars as i32 - 1,
            Mode::Checkpoint => 99,
            _ => self.setup.laps.max(1),
        }
    }

    pub fn update(&mut self, inp: Input, dt: i32) {
        let dt = dt.clamp(1, 50);
        self.sfx.events = 0;
        self.phase_ms += dt;
        match self.phase {
            Phase::Countdown => {
                let before = (self.phase_ms - dt) / 1000;
                let now = self.phase_ms / 1000;
                if now > before && now < 4 {
                    self.sfx.events |= ev::BEEP;
                }
                if self.phase_ms >= COUNTDOWN_MS {
                    self.phase = Phase::Racing;
                    self.phase_ms = 0;
                    self.sfx.events |= ev::GO;
                }
            }
            Phase::Racing => {
                self.race_ms += dt;
                if self.setup.mode == Mode::Checkpoint && self.max_cross >= 1 {
                    self.time_left -= dt;
                    if self.time_left <= 0 {
                        self.time_left = 0;
                        self.end_race(false);
                    }
                }
            }
            Phase::Over => {}
        }
        let go = self.phase != Phase::Countdown;
        let over = self.phase == Phase::Over;
        let mut input = if go && !over { inp } else { Input::default() };
        if over {
            input.brake = true;
        }
        self.step_player(input, dt, go);
        if go {
            for i in 1..self.ncars {
                if !self.cars[i].out {
                    self.step_ai(i, dt);
                }
            }
        }
        self.collide(dt);
        self.update_rules();
        self.record_ghost();
        self.fx.update(dt);
        if self.banner.ms > 0 {
            self.banner.ms -= dt;
        }

        // chase camera: heading lags a little, which makes corners readable; height follows the road softly
        let c = self.cars[0];
        let d = ((c.hd - self.cam_yaw + 32768) & 65535) - 32768;
        self.cam_yaw += (d as i64 * (8 * dt as i64).min(1000) / 1000) as i32;
        let want = c.y + q(3.3);
        self.cam_y += ((want - self.cam_y) as i64 * (6 * dt as i64).min(1000) / 1000) as i32;
    }

    fn step_player(&mut self, inp: Input, dt: i32, go: bool) {
        let weather = self.setup.weather;
        let snowy = weather == Weather::Snow || self.setup.track == 3;
        let t = &self.w.track;
        let tr = &self.w.trig;
        let c = &mut self.cars[0];
        let spec = SPECS[c.kind];
        let (nearest, lat) = t.nearest(c.idx, c.pos);
        let off_road = lat.abs() > HALF_W + KERB + q(0.4);
        let mut vmax = if off_road { spec.vmax_off } else { spec.vmax } << 16;
        let mut accel = spec.accel << 16;
        if snowy && !off_road {
            accel = accel * 7 / 8;
        }
        // nitro
        let was_boosting = c.boosting;
        c.boosting = go && inp.nitro && c.nitro > 0 && inp.gas;
        if c.boosting {
            c.nitro = (c.nitro - 380 * dt / 1000).max(0);
            vmax = vmax * 5 / 4;
            accel = accel * 3 / 2;
        } else if go {
            c.nitro = (c.nitro + 25 * dt / 1000).min(1000);
        }
        let vmax = vmax as i64;
        let v = c.speed as i64;
        let mut a: i64 = 0; // Q16 units/s²
        if inp.gas {
            a = accel as i64 * (vmax - v).max(-vmax) / vmax;
        } else if !inp.brake {
            a = if v > 0 { -(5i64 << 16) } else { 5i64 << 16 };
            if off_road && v > vmax {
                a = -(30i64 << 16);
            }
        }
        let brake_f: i64 = match weather {
            Weather::Rain => 34,
            Weather::Snow => 30,
            _ => 42,
        };
        if inp.brake {
            a = if v > 0 { -(brake_f << 16) } else { -(10i64 << 16) };
            if v <= -(10i64 << 16) {
                a = 0;
            }
        }
        c.braking = inp.brake && v > 0;
        let was = c.speed;
        c.speed = (c.speed + (a * dt as i64 / 1000) as i32).max(-(10 << 16));
        // coasting or braking never reverses by itself
        if !inp.gas && ((was > 0 && c.speed < 0 && !inp.brake) || (was < 0 && c.speed > 0) || (c.speed.abs() < 20000 && !inp.brake && !inp.gas)) {
            c.speed = 0;
        }
        if !go {
            c.speed = 0;
        }

        // steering: the lock follows the keys, turn rate falls with speed, reversing flips it; wet and snowy roads grip less
        let target = (inp.right as i32 - inp.left as i32) * 256;
        let rate = if target == 0 { 1400 } else { 900 } * dt / 1000;
        c.steer += (target - c.steer).clamp(-rate, rate);
        let sp = c.speed.abs() as i64;
        let grip = (sp * 100 / (7 << 16)).min(100);
        let slow = 100 - sp * 40 / (spec.vmax as i64 * 65536);
        let surface: i64 = match weather {
            Weather::Rain => 88,
            Weather::Snow => 82,
            _ if snowy => 92,
            _ => 100,
        };
        let omega = c.steer as i64 * spec.turn as i64 / 256 * grip / 100 * slow.max(40) / 100 * surface / 100; // angle units/s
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
        let n = t.n;
        if prev >= n * 3 / 4 && idx < n / 4 {
            c.crossings += 1;
        } else if prev < n / 4 && idx >= n * 3 / 4 {
            c.crossings -= 1;
        }
        let wrong = angle_diff(t.heading[idx], c.hd >> 4).abs() > 1300 && c.speed > 3 << 16;
        let (y, pitch) = self.w.height(idx, self.cars[0].pos);
        let c = &mut self.cars[0];
        c.y = y;
        c.pitch = pitch;
        self.wrong_ms = if wrong { self.wrong_ms + dt } else { 0 };

        // sound and particles
        let skid = if c.speed > 18 << 16 { (c.steer.abs() * (c.speed >> 16) / 34).min(256) } else { 0 } + if c.braking && c.speed > 14 << 16 { 140 } else { 0 };
        let rpm_raw = (c.speed.abs() as i64 * 1000 / (spec.vmax as i64 * 65536)) as i32;
        // a five-speed box: the engine note climbs and drops through the gears
        let gear_span = 220;
        self.sfx.rpm = if c.speed == 0 { 150 } else { (250 + (rpm_raw % gear_span) * 750 / gear_span).min(1000) };
        self.sfx.throttle = inp.gas;
        self.sfx.skid = skid.min(256);
        self.sfx.boost = c.boosting;
        self.sfx.offroad = off_road && c.speed.abs() > 2 << 16;
        if c.boosting && !was_boosting {
            self.sfx.events |= ev::BOOST;
        }
        let cc = *c;
        self.emit_trail(0, &cc, off_road, skid);
    }

    /// Smoke, dust, spray and the nitro flame behind car `i`.
    fn emit_trail(&mut self, i: usize, c: &Car, off_road: bool, skid: i32) {
        let look = self.look(i);
        let spec = SPECS[c.kind];
        let fast = c.speed > 8 << 16;
        let rain = self.setup.weather == Weather::Rain;
        let r = self.rnd();
        if c.boosting {
            let ex = car::point(&self.w.trig, &look, [spec.exhaust[0], spec.exhaust[1], spec.exhaust[2] - 0.2]);
            let back = car::point(&self.w.trig, &look, [spec.exhaust[0], spec.exhaust[1], spec.exhaust[2] - 3.0]);
            let vel = [(back[0] - ex[0]) * 2, 0, (back[2] - ex[2]) * 2];
            self.fx.emit(Kind::Flame, ex, vel, 140);
        }
        if r % 4 != 0 {
            return;
        }
        let wheel = car::point(&self.w.trig, &look, [if r & 8 == 0 { -spec.wx } else { spec.wx }, 0.15, spec.wr]);
        let up = [self.fx.jitter(q(0.6)), q(0.8), self.fx.jitter(q(0.6))];
        if off_road && fast {
            let kind = if self.setup.track == 3 || self.setup.weather == Weather::Snow { Kind::Snow } else { Kind::Dust };
            self.fx.emit(kind, wheel, up, 600);
        } else if rain && fast {
            self.fx.emit(Kind::Spray, wheel, up, 500);
        } else if skid > 120 {
            self.fx.emit(Kind::Smoke, wheel, up, 700);
        }
    }

    fn step_ai(&mut self, i: usize, dt: i32) {
        let gap = (self.progress(i) - self.progress(0)) / 16; // samples ahead of the player
        let n = self.w.track.n;
        let level = self.setup.level;
        let weather = self.setup.weather;
        // who is just ahead of this car, in which lane, how fast
        let me_prog = self.progress(i);
        let mut block: Option<(i32, i32)> = None;
        for j in 0..self.ncars {
            if j == i || self.cars[j].out {
                continue;
            }
            let d = self.progress(j) - me_prog;
            if d > 0 && d < 16 * 3 {
                let lane_j = if j == 0 { self.w.track.nearest(self.cars[0].idx, self.cars[0].pos).1 } else { self.cars[j].lane };
                if (lane_j - self.cars[i].lane).abs() < q(2.4) && self.cars[j].speed < self.cars[i].speed + (2 << 16) {
                    block = Some((lane_j, self.cars[j].speed));
                }
            }
        }
        let r = self.rnd();
        let t = &self.w.track;
        let tr = &self.w.trig;
        let c = &mut self.cars[i];
        let spec = SPECS[c.kind];
        let idx = (c.s >> 16) as usize % n;
        // rubber band: ease off when far ahead, push when far behind (stronger on easy)
        let pull = [3, 2, 1][level.min(2) as usize];
        let band = 100 - (gap.clamp(-30, 30) * pull) / 2;
        let wet: i64 = match weather {
            Weather::Rain => 94,
            Weather::Snow => 90,
            _ => 100,
        };
        let car_f = spec.vmax as i64 * 100 / 34;
        let mut target = (t.corner_cap[idx] as i64 * c.skill as i64 / 100 * band as i64 / 100 * wet / 100 * car_f / 100) as i32;
        // nitro on the straights
        let straight = t.bend[idx].abs() < 150;
        if !c.boosting && c.nitro > 600 && straight && r % 200 < (c.skill as u32 / 10) {
            c.boosting = true;
        }
        if c.boosting {
            c.nitro -= 380 * dt / 1000;
            if c.nitro <= 0 || !straight {
                c.boosting = false;
            }
            target = target * 6 / 5;
        } else {
            c.nitro = (c.nitro + 30 * dt / 1000).min(1000);
        }
        // pass a slower car: move to the side with more room
        if let Some((lane_j, sp)) = block {
            c.lane_to = if lane_j > 0 { lane_j - q(2.6) } else { lane_j + q(2.6) };
            c.lane_to = c.lane_to.clamp(-q(3.3), q(3.3));
            target = target.min(sp + (3 << 16)).max(sp - (2 << 16));
        } else if r % 1500 == 0 {
            c.lane_to = (((r >> 12) % 5) as i32 - 2) * q(1.4);
        }
        let ls = q(2.5) * dt / 1000;
        c.lane += (c.lane_to - c.lane).clamp(-ls, ls);
        c.braking = target < c.speed - (2 << 16);
        let acc = if target > c.speed { (spec.accel * 14 / 26) << 16 } else { -(25 << 16) };
        c.speed += ((acc as i64 * dt as i64 / 1000) as i32).clamp(-(target - c.speed).abs(), (target - c.speed).abs());
        let seg = t.seg[idx].max(1) as i64;
        c.s += (c.speed as i64 * dt as i64 / 1000 * 65536 / seg) as i32;
        c.wheel = (c.wheel + (c.speed as i64 * dt as i64 / 1000 * 1715 * 16 >> 16) as i32) & 65535;
        c.phase += dt;
        let (pos, tan, hd, y) = t.at(c.s);
        let rt = [tan[1], -tan[0]];
        let lane = c.lane + mulq(q(0.5), tr.sin(c.phase * 4096 / 6000));
        c.pos = [pos[0] + mulq(lane, rt[0]), pos[1] + mulq(lane, rt[1])];
        c.y = y + 5000;
        c.pitch = t.slope[idx];
        c.hd = hd << 4;
        c.steer = (t.bend[idx] / 3).clamp(-256, 256);
        c.idx = idx;
        c.crossings = (c.s >> 16) / n as i32;
        let cc = *c;
        self.emit_trail(i, &cc, false, 0);
    }

    /// Keep the player out of the computer cars (they follow the line and only budge sideways).
    fn collide(&mut self, dt: i32) {
        self.hit_ms -= dt;
        for i in 1..self.ncars {
            if self.cars[i].out {
                continue;
            }
            let (p, o) = (self.cars[0].pos, self.cars[i].pos);
            let (dx, dz) = ((p[0] - o[0]) as i64, (p[1] - o[1]) as i64);
            let d2 = dx * dx + dz * dz;
            let min = q(2.0) as i64;
            if d2 < min * min && d2 > 0 {
                let d = sc_3d::math::isqrt(d2 as u64) as i64;
                let push = min - d;
                let ai_speed = self.cars[i].speed;
                let me = &mut self.cars[0];
                me.pos[0] += (dx * push / d) as i32;
                me.pos[1] += (dz * push / d) as i32;
                let hard = me.speed - ai_speed > 6 << 16;
                if me.speed > ai_speed {
                    me.speed = (ai_speed + me.speed) / 2 - (1 << 16);
                }
                // the other car is nudged aside
                let r = self.w.track.right(self.cars[i].idx);
                let side = if dx * r[0] as i64 + dz * r[1] as i64 > 0 { -1 } else { 1 };
                self.cars[i].lane_to = (self.cars[i].lane + side * q(1.2)).clamp(-q(3.3), q(3.3));
                if self.hit_ms <= 0 {
                    self.hit_ms = 300;
                    self.sfx.events |= ev::HIT;
                    let at = [(p[0] + o[0]) / 2, (self.cars[0].y + self.cars[i].y) / 2 + q(0.6), (p[1] + o[1]) / 2];
                    for _ in 0..if hard { 10 } else { 5 } {
                        let v = [self.fx.jitter(q(5.0)), q(3.0) + self.fx.jitter(q(2.0)), self.fx.jitter(q(5.0))];
                        self.fx.emit(Kind::Spark, at, v, 450);
                    }
                }
            }
        }
        // slipstream: right behind another car the nitro fills fast
        let me = self.cars[0];
        let mp = self.progress(0);
        for i in 1..self.ncars {
            if self.cars[i].out {
                continue;
            }
            let d = self.progress(i) - mp;
            if d > 8 && d < 16 * 2 {
                let lat = self.w.track.nearest(me.idx, me.pos).1;
                if (lat - self.cars[i].lane).abs() < q(2.2) && me.speed > 15 << 16 {
                    self.cars[0].nitro = (self.cars[0].nitro + 260 * dt / 1000).min(1000);
                }
            }
        }
    }

    /// Car indices from first to last.
    fn rank(&self) -> [usize; MAX_CARS] {
        let mut order = [0usize; MAX_CARS];
        for (k, o) in order.iter_mut().enumerate() {
            *o = k;
        }
        let key = |i: usize| -> i64 {
            let c = &self.cars[i];
            if i >= self.ncars {
                return i64::MIN;
            }
            if c.place_done > 0 {
                return i64::MAX - c.place_done as i64;
            }
            if c.out {
                return i64::MIN / 2 + c.finished_at as i64;
            }
            self.progress(i) as i64
        };
        for a in 1..MAX_CARS {
            let mut b = a;
            while b > 0 && key(order[b]) > key(order[b - 1]) {
                order.swap(b, b - 1);
                b -= 1;
            }
        }
        order
    }

    fn banner(&mut self, text: Txt, sub: Txt, col: u16, ms: i32) {
        self.banner = Banner { text, sub, ms, col };
    }

    fn end_race(&mut self, win: bool) {
        if self.phase == Phase::Over {
            return;
        }
        self.phase = Phase::Over;
        self.phase_ms = 0;
        self.cars[0].finished_at = self.race_ms;
        self.sfx.events |= ev::FINISH | if win { ev::WIN } else { ev::LOSE };
    }

    fn update_rules(&mut self) {
        let n = self.w.track.n;
        let order = self.rank();
        let active = (0..self.ncars).filter(|&i| !self.cars[i].out).count();
        let me = self.cars[0];
        if self.phase == Phase::Racing {
            self.place = order.iter().position(|&i| i == 0).unwrap_or(0) as i32 + 1;
        }
        if self.phase != Phase::Countdown && self.setup.mode != Mode::Checkpoint && self.setup.mode != Mode::Elimination {
            // the computer cars finish in order too
            let total = self.laps_total();
            for i in 1..self.ncars {
                let c = &mut self.cars[i];
                if !c.out && c.place_done == 0 && c.crossings > total {
                    self.finish_count += 1;
                    c.place_done = self.finish_count;
                    c.finished_at = self.race_ms;
                }
            }
        }
        if self.phase != Phase::Racing {
            return;
        }
        // crossing the line: the first time starts lap 1, each later one closes a lap (reversing does not count twice)
        if me.crossings > self.max_cross {
            self.max_cross = me.crossings;
            if me.crossings >= 2 {
                let lap = self.race_ms - self.cars[0].lap_start;
                self.last_lap_ms = lap;
                if self.nlaps < self.laps.len() {
                    self.laps[self.nlaps] = lap;
                    self.nlaps += 1;
                }
                if self.best_lap_ms == 0 || lap < self.best_lap_ms {
                    self.best_lap_ms = lap;
                }
                let record = self.record_ms == 0 || lap < self.record_ms;
                if record {
                    self.record_ms = lap;
                }
                self.sfx.events |= if record { ev::RECORD } else { ev::LAP };
                if self.setup.mode == Mode::TimeTrial && (self.ghost.n == 0 || lap < self.ghost.lap_ms) && self.rec.n > 10 {
                    // keep this lap as the ghost to beat
                    let rec_n = self.rec.n;
                    self.ghost.pts[..rec_n].copy_from_slice(&self.rec.pts[..rec_n]);
                    self.ghost.n = rec_n;
                    self.ghost.lap_ms = lap;
                    self.ghost.kind = me.kind as u8;
                    self.ghost.paint = me.paint as u8;
                    self.ghost_new = true;
                }
                let left = self.laps_total() - (me.crossings - 1);
                let t = if record {
                    Txt::new().s("LAP RECORD")
                } else if left == 1 && self.setup.mode != Mode::Checkpoint {
                    Txt::new().s("FINAL LAP")
                } else {
                    Txt::new().s("LAP ").n(me.crossings.min(99) as u32)
                };
                let sub = Txt::new().time_ms(lap as u32);
                self.banner(t, sub, if record { rgb(120, 255, 140) } else { rgb(255, 220, 60) }, 2000);
            }
            self.cars[0].lap_start = self.race_ms;
            self.rec.n = 0;
            if self.setup.mode == Mode::Checkpoint {
                if me.crossings >= 2 {
                    self.checkpoint();
                }
                self.next_cp = 1;
            }
            if me.crossings > self.laps_total() && self.setup.mode != Mode::Elimination {
                self.finish_count += 1;
                self.cars[0].place_done = self.finish_count;
                self.place = self.finish_count;
                let win = self.place == 1 || self.setup.mode == Mode::TimeTrial;
                self.end_race(win);
            }
        }
        // checkpoints at a third and two thirds of the lap
        if self.setup.mode == Mode::Checkpoint && me.crossings >= 1 && self.next_cp <= 2 {
            let mark = self.next_cp * n / 3;
            if me.idx >= mark && me.idx < mark + 8 {
                self.checkpoint();
                self.next_cp += 1;
            }
        }
        // elimination: each time the leader closes a lap, the last car is out
        if self.setup.mode == Mode::Elimination && active > 1 {
            let leader_laps = (0..self.ncars).filter(|&i| !self.cars[i].out).map(|i| self.cars[i].crossings - 1).max().unwrap_or(0);
            if leader_laps > self.elim_done {
                self.elim_done += 1;
                let last = order[..self.ncars].iter().rev().copied().find(|&i| !self.cars[i].out);
                if let Some(l) = last {
                    self.cars[l].out = true;
                    self.cars[l].finished_at = self.race_ms;
                    self.sfx.events |= ev::OUT;
                    self.banner(Txt::new().s(NAMES[l]).s(" IS OUT"), Txt::new().n((active - 1) as u32).s(" LEFT"), rgb(255, 120, 80), 2200);
                    if l == 0 {
                        self.place = active as i32;
                        self.end_race(false);
                    } else if active - 1 == 1 {
                        self.place = 1;
                        self.end_race(true);
                    }
                }
            }
        }
    }

    fn checkpoint(&mut self) {
        let laps = (self.cars[0].crossings - 1).max(0);
        // each lap gives a little less time
        let gain = (self.lap_par_ms() / 3) * (100 - (laps * 4).min(40)) / 100;
        self.time_left += gain;
        self.cps += 1;
        self.sfx.events |= ev::CHECKPOINT;
        self.banner(Txt::new().s("CHECKPOINT"), Txt::new().s("+").time_ms(gain as u32), rgb(120, 220, 255), 1500);
    }

    fn record_ghost(&mut self) {
        if self.setup.mode != Mode::TimeTrial || self.phase != Phase::Racing || self.cars[0].crossings < 1 {
            return;
        }
        let into = self.race_ms - self.cars[0].lap_start;
        let want = (into / GHOST_MS) as usize + 1;
        let c = self.cars[0];
        while self.rec.n < want && self.rec.n < GHOST_MAX {
            self.rec.pts[self.rec.n] = GhostPt { x: (c.pos[0] >> 13) as i16, z: (c.pos[1] >> 13) as i16, hd: c.hd as u16 };
            self.rec.n += 1;
        }
    }

    /// Finishing order for the results: car index, finished (or out), time.
    pub fn results(&self) -> [(usize, bool, i32); MAX_CARS] {
        let order = self.rank();
        let mut r = [(0usize, false, 0i32); MAX_CARS];
        for (k, &i) in order.iter().enumerate() {
            let c = &self.cars[i];
            r[k] = (i, c.place_done > 0, c.finished_at);
        }
        r
    }

    pub fn is_out(&self, i: usize) -> bool {
        self.cars[i].out
    }

    pub fn car_paint(&self, i: usize) -> [u8; 3] {
        PAINTS[self.cars[i].paint]
    }

    // ----- drawing -----

    fn look(&self, i: usize) -> Look {
        let c = &self.cars[i];
        Look {
            kind: c.kind,
            pos: [c.pos[0], c.y, c.pos[1]],
            hd: c.hd >> 4,
            pitch: c.pitch,
            steer: c.steer,
            spin: c.wheel >> 4,
            pal: car::palette(PAINTS[c.paint]),
            ghost: false,
            lit: self.setup.time == Time::Night || self.setup.weather == Weather::Fog,
            braking: c.braking,
        }
    }

    pub fn camera(&self, e: &Engine) -> Camera {
        let c = self.cars[0];
        if self.cam_view == 2 {
            // bonnet
            let a = c.hd >> 4;
            let (s, co) = (e.trig.sin(a) as i64, e.trig.cos(a) as i64);
            let fwd = q(0.4) as i64;
            return Camera { pos: [c.pos[0] + ((s * fwd) >> 14) as i32, c.y + q(1.35), c.pos[1] + ((co * fwd) >> 14) as i32], yaw: a, pitch: -40 + c.pitch / 2 };
        }
        let ang = self.cam_yaw >> 4;
        let (s, co) = (e.trig.sin(ang) as i64, e.trig.cos(ang) as i64);
        let (dist, up, pitch) = if self.cam_view == 1 { (q(12.5) as i64, q(2.6), -230) } else { (q(8.0) as i64, 0, -160) };
        let pos = [c.pos[0] - ((s * dist) >> 14) as i32, self.cam_y + up, c.pos[1] - ((co * dist) >> 14) as i32];
        Camera { pos, yaw: ang, pitch: pitch + c.pitch / 3 }
    }

    pub fn render(&mut self, e: &mut Engine) {
        let c = self.cars[0];
        let spec = SPECS[c.kind];
        // a wider view at speed and under nitro
        let speed_f = (c.speed.max(0) as i64 * 14 / (spec.vmax as i64 * 65536)) as i32;
        let want = 100 + speed_f + if c.boosting { 10 } else { 0 };
        e.fov += (want - e.fov).clamp(-2, 2);
        let cam = self.camera(e);
        self.render_scene(e, &cam, self.cam_view != 2);
        match self.setup.weather {
            Weather::Rain => self.fx.weather(e, true, c.speed >> 10, 33),
            Weather::Snow => self.fx.weather(e, false, c.speed >> 10, 33),
            _ => {}
        }
        self.draw_hud(e);
    }

    /// The world and the cars from `cam`, without the display (menus draw it behind themselves).
    pub fn render_scene(&mut self, e: &mut Engine, cam: &Camera, show_player: bool) {
        let c = self.cars[0];
        e.begin_frame(cam);
        let lights = match self.phase {
            Phase::Countdown => (self.phase_ms / 1000).clamp(0, 3) as u8,
            Phase::Racing if self.race_ms < 1500 => 4,
            _ => 0,
        };
        self.w.draw(e, cam.pos, lights);
        let night = self.setup.time == Time::Night;
        if self.setup.mode == Mode::TimeTrial && self.phase == Phase::Racing && c.crossings >= 1 {
            let into = self.race_ms - c.lap_start;
            if let Some((p, hd)) = self.ghost.at(into) {
                let (idx, _) = self.w.track.nearest(c.idx, p);
                let (y, pitch) = self.w.height(idx, p);
                let l = Look {
                    kind: self.ghost.kind as usize % 3,
                    pos: [p[0], y, p[1]],
                    hd: hd >> 4,
                    pitch,
                    steer: 0,
                    spin: 0,
                    pal: car::palette([200, 230, 255]),
                    ghost: true,
                    lit: false,
                    braking: false,
                };
                car::draw(e, &self.w.cars, &self.w.shadow_pal, &l);
            }
        }
        let lit = self.setup.time == Time::Night || self.setup.weather == Weather::Fog;
        if night {
            // the pools of the headlights lie under the cars
            for i in 0..self.ncars {
                if self.cars[i].out {
                    continue;
                }
                let l = self.look(i);
                let s = SPECS[l.kind];
                let z = s.lamp[2];
                let c = [[-0.9, z + 0.3], [0.9, z + 0.3], [4.2, z + 15.0], [-4.2, z + 15.0]].map(|[x, zz]| car::point(&e.trig, &l, [x, 0.08, zz]));
                self.w.lights.pool(e, cam.pos, c, true, lights::WARM, if i == 0 { 8 } else { -12 });
            }
        }
        for i in (0..self.ncars).rev() {
            if self.cars[i].out || (i == 0 && !show_player) {
                continue;
            }
            let l = self.look(i);
            car::draw(e, &self.w.cars, &self.w.shadow_pal, &l);
        }
        // added light over the cars: headlights, tail lights, the nitro flame
        for i in 0..self.ncars {
            if self.cars[i].out || (i == 0 && !show_player) {
                continue;
            }
            let l = self.look(i);
            let s = SPECS[l.kind];
            if lit {
                for x in [-s.lamp[0], s.lamp[0]] {
                    let p = car::point(&e.trig, &l, [x, s.lamp[1], s.lamp[2] + 0.15]);
                    self.w.lights.spot(e, cam.pos, p, q(0.55), lights::WARM, -10);
                }
            }
            if lit || l.braking {
                for x in [-s.lamp[0], s.lamp[0]] {
                    let p = car::point(&e.trig, &l, [x * 0.95, s.lamp[1] + 0.15, s.exhaust[2] - 0.05]);
                    self.w.lights.spot(e, cam.pos, p, q(if l.braking { 0.45 } else { 0.3 }), lights::RED, if l.braking { -10 } else { -40 });
                }
            }
            if self.cars[i].boosting {
                let p = car::point(&e.trig, &l, [s.exhaust[0], s.exhaust[1], s.exhaust[2] - 0.5]);
                self.w.lights.spot(e, cam.pos, p, q(0.8), lights::FIRE, 0);
            }
        }
        self.fx.draw(e);
    }

    /// Where the player's car is (x, y, z) and its heading (angle units): for the menu cameras.
    pub fn player_at(&self) -> ([i32; 3], i32) {
        let c = &self.cars[0];
        ([c.pos[0], c.y, c.pos[1]], c.hd >> 4)
    }

    /// Change the player's car between races (the garage).
    pub fn set_player_car(&mut self, kind: usize, paint: usize) {
        self.cars[0].kind = kind % SPECS.len();
        self.cars[0].paint = paint % PAINTS.len();
    }

    fn draw_hud(&self, e: &mut Engine) {
        let u = e.unit();
        let (w, h) = (e.w as i32, e.h as i32);
        let white = rgb(255, 255, 255);
        let yellow = rgb(255, 220, 60);
        let c = &self.cars[0];
        let mode = self.setup.mode;

        // top left: lap and times
        let total = self.laps_total();
        let lap = c.crossings.clamp(1, total.max(1));
        let l = if mode == Mode::Checkpoint { Txt::new().s("LAP ").n(lap as u32) } else { Txt::new().s("LAP ").n(lap as u32).s("/").n(total as u32) };
        e.text(2 * u, 2 * u, l.as_str(), u, white);
        let into = if self.phase == Phase::Racing && c.crossings >= 1 { self.race_ms - c.lap_start } else { 0 };
        let t = if mode == Mode::TimeTrial { Txt::new().time_ms(into as u32) } else { Txt::new().time_ms(self.race_ms as u32) };
        e.text(2 * u, 9 * u, t.as_str(), u, white);
        let best = if mode == Mode::TimeTrial && self.ghost.n > 0 { self.ghost.lap_ms } else { self.best_lap_ms };
        if best > 0 {
            let b = Txt::new().s("BEST ").time_ms(best as u32);
            e.text(2 * u, 16 * u, b.as_str(), u, yellow);
        }
        if mode == Mode::Checkpoint {
            let s = self.time_left / 1000;
            let col = if s < 6 && (self.race_ms / 250) % 2 == 0 { rgb(255, 60, 60) } else { white };
            let tl = Txt::new().n(s as u32).s(".").n(((self.time_left / 100) % 10) as u32);
            e.text((w - font::width(tl.len(), 3 * u)) / 2, 3 * u, tl.as_str(), 3 * u, col);
        }

        // bottom left: speed, its bar and the nitro
        let kmh = (c.speed.max(0) as i64 * 4 >> 16) as u32;
        let sp = Txt::new().n(kmh);
        e.text(2 * u, h - 13 * u, sp.as_str(), 2 * u, white);
        e.text(2 * u + font::width(sp.len(), 2 * u) + 2 * u, h - 8 * u, "KMH", u, white);
        let spec = SPECS[c.kind];
        let bar = (c.speed.max(0) as i64 * (36 * u) as i64 / (spec.vmax as i64 * 65536 * 5 / 4)) as i32;
        e.rect(2 * u, h - 16 * u, 36 * u, 2 * u, rgb(30, 30, 30));
        e.rect(2 * u, h - 16 * u, bar.min(36 * u), 2 * u, if kmh > 130 { rgb(255, 90, 60) } else { rgb(90, 220, 90) });
        let nb = c.nitro * 36 * u / 1000;
        e.rect(2 * u, h - 19 * u, 36 * u, u + u / 2, rgb(20, 20, 40));
        e.rect(2 * u, h - 19 * u, nb, u + u / 2, if c.boosting { rgb(255, 160, 40) } else { rgb(70, 160, 255) });
        e.text(40 * u, h - 20 * u, "N2O", u, if c.nitro > 100 { rgb(140, 200, 255) } else { rgb(90, 90, 110) });

        // bottom right: place, or the gap to the ghost
        if mode != Mode::TimeTrial && mode != Mode::Checkpoint {
            let active = (0..self.ncars).filter(|&i| !self.cars[i].out || i == 0).count();
            let pl = Txt::new().n(self.place.max(1) as u32);
            let of = Txt::new().s("/").n(active as u32);
            let big = 3 * u;
            let x = w - font::width(pl.len(), big) - font::width(of.len(), u) - 4 * u;
            e.text(x, h - 17 * u, pl.as_str(), big, yellow);
            e.text(x + font::width(pl.len(), big) + u, h - 8 * u, of.as_str(), u, yellow);
        } else if mode == Mode::TimeTrial && self.ghost.n > 0 && self.phase == Phase::Racing && c.crossings >= 1 {
            if let Some(gt) = self.ghost_time_at(c.idx) {
                let d = into - gt;
                let s = if d >= 0 { Txt::new().s("+").time_ms(d as u32) } else { Txt::new().s("-").time_ms((-d) as u32) };
                e.text(w - font::width(s.len(), u * 2) - 3 * u, h - 12 * u, s.as_str(), u * 2, if d <= 0 { rgb(120, 255, 140) } else { rgb(255, 120, 90) });
            }
        }

        // minimap, top right
        let size = 34 * u;
        let (mx, my) = (w - size - 2 * u, 2 * u);
        e.veil(mx - u, my - u, size + 2 * u, size + 2 * u, rgb(10, 10, 14), 1);
        for p in &self.w.mini[..self.w.track.n] {
            e.rect(mx + p[0] as i32 * (size - u) / 255, my + p[1] as i32 * (size - u) / 255, u, u, rgb(170, 170, 180));
        }
        let s0 = self.w.mini[0];
        e.rect(mx + s0[0] as i32 * (size - u) / 255 - u, my + s0[1] as i32 * (size - u) / 255 - u, 3 * u, 3 * u, white);
        for i in (0..self.ncars).rev() {
            if self.cars[i].out {
                continue;
            }
            let p = self.w.mini_xy(self.cars[i].pos);
            let col = if i == 0 {
                white
            } else {
                let c = PAINTS[self.cars[i].paint];
                rgb(c[0], c[1], c[2])
            };
            let sz = if i == 0 { 3 * u } else { 2 * u };
            e.rect(mx + p[0] as i32 * (size - u) / 255 - sz / 2, my + p[1] as i32 * (size - u) / 255 - sz / 2, sz, sz, col);
        }

        // middle: countdown, banners, warnings
        match self.phase {
            Phase::Countdown => {
                let left = (COUNTDOWN_MS - self.phase_ms + 999) / 1000;
                let s = if left > 3 { Txt::new().s("READY") } else { Txt::new().n(left.max(1) as u32) };
                let big = u * 5;
                e.text((w - font::width(s.len(), big)) / 2, h / 3, s.as_str(), big, yellow);
                let name = Txt::new().s(crate::tracks::TRACKS[self.setup.track].title).s(if self.setup.reverse { " REV" } else { "" });
                e.text((w - font::width(name.len(), 2 * u)) / 2, h / 3 + 32 * u, name.as_str(), 2 * u, white);
            }
            Phase::Racing if self.phase_ms < 900 => {
                let big = u * 5;
                e.text((w - font::width(2, big)) / 2, h / 3, "GO", big, rgb(120, 255, 120));
            }
            _ => {}
        }
        if self.banner.ms > 0 && self.phase != Phase::Countdown {
            let b = &self.banner;
            e.text((w - font::width(b.text.len(), 2 * u)) / 2, h / 4, b.text.as_str(), 2 * u, b.col);
            e.text((w - font::width(b.sub.len(), u * 2)) / 2, h / 4 + 13 * u, b.sub.as_str(), u * 2, white);
        }
        if self.wrong_ms > 1200 && (self.wrong_ms / 300) % 2 == 0 {
            e.text((w - font::width(9, 2 * u)) / 2, h / 2, "WRONG WAY", 2 * u, rgb(255, 60, 60));
        }
    }

    /// Time into the ghost's lap when it was nearest to sample `idx`.
    fn ghost_time_at(&self, idx: usize) -> Option<i32> {
        if self.ghost.n < 2 {
            return None;
        }
        let target = self.w.track.p[idx];
        let mut best = (i64::MAX, 0usize);
        for k in (0..self.ghost.n).step_by(2) {
            let g = self.ghost.pts[k];
            let (dx, dz) = ((((g.x as i64) << 13) - target[0] as i64) >> 8, (((g.z as i64) << 13) - target[1] as i64) >> 8);
            let d = dx * dx + dz * dz;
            if d < best.0 {
                best = (d, k);
            }
        }
        Some(best.1 as i32 * GHOST_MS)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn zeroed<T>() -> Box<T> {
        let layout = std::alloc::Layout::new::<T>();
        // SAFETY: Engine and Game hold integers, arrays and enums whose first variant is 0; all-zero is valid.
        unsafe { Box::from_raw(std::alloc::alloc_zeroed(layout) as *mut T) }
    }

    pub fn rig(setup: Setup) -> (Box<Engine>, Box<Game>) {
        let mut e = zeroed::<Engine>();
        e.init();
        let mut g = zeroed::<Game>();
        g.w.trig.init();
        g.start(&mut e, setup);
        (e, g)
    }

    /// A driver that follows the road: steers by the lateral offset and heading error to the centre line.
    pub fn drive(g: &Game) -> Input {
        let t = &g.w.track;
        let c = &g.cars[0];
        let (idx, lat) = t.nearest(c.idx, c.pos);
        let ahead = (idx + 3) % t.n;
        let want = t.heading[ahead] - (lat >> 11).clamp(-400, 400);
        let diff = angle_diff(want, c.hd >> 4);
        let slow = t.corner_cap[idx].min(t.corner_cap[ahead]) + (3 << 16);
        Input { gas: c.speed < slow, brake: c.speed > slow + (6 << 16), left: diff < -20, right: diff > 20, nitro: t.bend[idx].abs() < 100 }
    }

    const GAS: Input = Input { gas: true, brake: false, left: false, right: false, nitro: false };

    #[test]
    fn nothing_moves_during_the_countdown_then_everyone_goes() {
        let (_e, mut g) = rig(Setup::default());
        for _ in 0..50 {
            g.update(GAS, 20);
        }
        assert!(g.phase == Phase::Countdown);
        assert!(g.cars.iter().all(|c| c.speed == 0));
        for _ in 0..250 {
            g.update(GAS, 20);
        }
        assert!(g.phase == Phase::Racing);
        assert!(g.cars[0].speed > 10 << 16, "player speed {}", g.cars[0].speed >> 16);
        assert!(g.cars[1..g.ncars].iter().all(|c| c.speed > 5 << 16));
    }

    fn run_race(setup: Setup, max_s: i32) -> Box<Game> {
        let (_e, mut g) = rig(setup);
        let mut frames = 0;
        while !g.finished() && frames < max_s * 50 {
            let inp = drive(&g);
            g.update(inp, 20);
            frames += 1;
        }
        g
    }

    #[test]
    fn a_following_driver_finishes_every_track_both_ways() {
        for track in 0..4 {
            for reverse in [false, true] {
                let g = run_race(Setup { track, reverse, laps: 2, ..Setup::default() }, 400);
                assert!(g.finished(), "track {track} rev {reverse}: not finished (crossings {}, idx {})", g.cars[0].crossings, g.cars[0].idx);
                let par = g.lap_par_ms();
                assert!(g.best_lap_ms > par / 2 && g.best_lap_ms < par * 2, "track {track}: best lap {} ms, par {par}", g.best_lap_ms);
                assert!(g.place >= 1 && g.place <= g.ncars as i32);
                eprintln!("track {track} rev {reverse}: best lap {} ms, gold {} silver {} bronze {}, place {}", g.best_lap_ms, g.medal_ms(0), g.medal_ms(1), g.medal_ms(2), g.place);
            }
        }
    }

    #[test]
    fn computer_cars_stay_on_the_road_and_lap_in_a_sane_time() {
        for track in 0..4 {
            let (_e, mut g) = rig(Setup { track, ..Setup::default() });
            for _ in 0..(75 * 50) {
                g.update(Input::default(), 20);
                for i in 1..g.ncars {
                    let (_, lat) = g.w.track.nearest(g.cars[i].idx, g.cars[i].pos);
                    assert!(lat.abs() < HALF_W, "track {track}: car {i} left the road ({} units)", lat >> 16);
                }
            }
            assert!(g.cars[1..g.ncars].iter().all(|c| c.crossings >= 2), "track {track}: {:?}", g.cars[1..g.ncars].iter().map(|c| c.crossings).collect::<Vec<_>>());
        }
    }

    #[test]
    fn time_trial_records_a_ghost_and_races_it() {
        let g = run_race(Setup { mode: Mode::TimeTrial, laps: 3, ..Setup::default() }, 400);
        assert!(g.finished());
        assert_eq!(g.ncars, 1);
        assert!(g.ghost.n > 100, "ghost samples {}", g.ghost.n);
        assert!(g.ghost_new);
        assert_eq!(g.ghost.lap_ms, g.best_lap_ms);
        let (p, _) = g.ghost.at(5000).unwrap();
        let d = g.w.track.distance(p).0;
        assert!(d < HALF_W + KERB + q(3.0), "ghost {} units off the line", d >> 16);
    }

    #[test]
    fn elimination_knocks_cars_out_until_one_is_left() {
        let g = run_race(Setup { mode: Mode::Elimination, opponents: 3, ..Setup::default() }, 600);
        assert!(g.finished());
        let out = (0..g.ncars).filter(|&i| g.cars[i].out).count();
        assert!((1..=3).contains(&out), "out {out}");
        let r = g.results();
        assert!(r[..g.ncars].iter().any(|x| x.0 == 0));
    }

    #[test]
    fn checkpoint_gives_time_and_ends_when_it_runs_out() {
        let (_e, mut g) = rig(Setup { mode: Mode::Checkpoint, ..Setup::default() });
        let mut frames = 0;
        // drive well for two minutes, then stop
        while !g.finished() && frames < 900 * 50 {
            let inp = if frames < 120 * 50 { drive(&g) } else { Input::default() };
            g.update(inp, 20);
            frames += 1;
        }
        assert!(g.finished(), "checkpoint never ended");
        assert!(g.cps >= 3, "checkpoints {}", g.cps);
        assert_eq!(g.time_left, 0);
    }

    #[test]
    fn nitro_burns_and_makes_the_car_faster() {
        let (_e, mut g) = rig(Setup { opponents: 0, ..Setup::default() });
        for _ in 0..(5 * 50) {
            g.update(GAS, 20);
        }
        let before = g.cars[0].nitro;
        g.update(Input { nitro: true, ..GAS }, 20);
        assert!(g.cars[0].boosting);
        for _ in 0..30 {
            g.update(Input { nitro: true, ..GAS }, 20);
        }
        assert!(g.cars[0].nitro < before);
    }

    #[test]
    fn braking_stops_and_reverses_slowly_and_restart_resets() {
        let (_e, mut g) = rig(Setup::default());
        for _ in 0..350 {
            g.update(GAS, 20);
        }
        assert!(g.cars[0].speed > 15 << 16);
        let brake = Input { brake: true, ..Input::default() };
        for _ in 0..150 {
            g.update(brake, 20);
        }
        assert!(g.cars[0].speed <= 0 && g.cars[0].speed >= -(10 << 16));
        g.reset();
        assert!(g.phase == Phase::Countdown && g.cars[0].speed == 0 && g.race_ms == 0);
    }

    #[test]
    fn frames_render_within_the_engine_limits_on_every_track_and_weather() {
        let combos = [(0, Time::Day, Weather::Clear), (1, Time::Sunset, Weather::Clear), (2, Time::Night, Weather::Rain), (3, Time::Day, Weather::Snow), (0, Time::Night, Weather::Fog)];
        for (track, time, weather) in combos {
            let (mut e, mut g) = rig(Setup { track, time, weather, ..Setup::default() });
            eprintln!("track {track}: pool {} vertices, {} triangles, {} props", e.pool.nv, e.pool.nt, g.w.np);
            assert!(e.pool.nv < sc_3d::mesh::MAXV - 200 && e.pool.nt < sc_3d::mesh::MAXT - 200, "track {track}: pool {} vertices, {} triangles", e.pool.nv, e.pool.nt);
            let mut most = 0;
            for half in [true, false] {
                e.set_size(half);
                for f in 0..600 {
                    let inp = drive(&g);
                    g.update(inp, 20);
                    if f % 30 == 0 {
                        g.render(&mut e);
                        most = most.max(e.drawn);
                        assert!(e.drawn > 100 && e.drawn < 3200, "track {track} frame {f}: {} triangles", e.drawn);
                    }
                }
            }
            eprintln!("track {track}: most triangles in a frame {most}");
        }
    }

    /// `RACER_SHOTS=/tmp/s cargo test -p app-racer shots -- --nocapture` writes pictures of every track to look at.
    #[test]
    fn shots() {
        let Ok(path) = std::env::var("RACER_SHOTS") else { return };
        let combos = [
            (0, Time::Day, Weather::Clear, 0u8, 700),
            (1, Time::Sunset, Weather::Clear, 0, 900),
            (2, Time::Night, Weather::Clear, 0, 800),
            (3, Time::Day, Weather::Snow, 0, 1000),
            (2, Time::Day, Weather::Rain, 1, 600),
            (0, Time::Sunset, Weather::Fog, 2, 500),
            (3, Time::Night, Weather::Clear, 0, 1200),
            (1, Time::Day, Weather::Clear, 0, 260),
        ];
        let half = std::env::var("RACER_HALF").is_ok();
        for (k, &(track, time, weather, view, frames)) in combos.iter().enumerate() {
            let (mut e, mut g) = rig(Setup { track, time, weather, ..Setup::default() });
            e.set_size(half);
            g.cam_view = view;
            g.w.textured = std::env::var("RACER_FLAT").is_err();
            for _ in 0..frames {
                let inp = drive(&g);
                g.update(inp, 20);
            }
            g.render(&mut e);
            eprintln!("shot {k}: triangles drawn {}", e.drawn);
            let mut out = format!("P6\n{} {}\n255\n", e.w, e.h).into_bytes();
            for &p in &e.fb[..e.w * e.h] {
                out.extend([((p >> 11) << 3) as u8, (((p >> 5) & 63) << 2) as u8, ((p & 31) << 3) as u8]);
            }
            std::fs::write(format!("{path}{k}.ppm"), out).unwrap();
        }
    }
}
