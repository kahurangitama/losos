//! Particles (tyre smoke, dust, rain spray, sparks, the nitro flame) and the weather drawn over the picture.
use sc_3d::Engine;

const MAX: usize = 96;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Smoke,
    Dust,
    Spray,
    Spark,
    Flame,
    Snow,
}

#[derive(Clone, Copy, Default)]
struct P {
    pos: [i32; 3],
    vel: [i32; 3],
    /// Remaining life and the life it started with (ms).
    life: i32,
    max: i32,
    kind: Kind,
}

pub struct Fx {
    ps: [P; MAX],
    next: usize,
    seed: u32,
    /// Screen-space weather: rain streaks or snow flakes, x and y in 1/256 of the screen, plus a speed.
    drops: [[i32; 3]; 64],
}

impl Fx {
    pub fn clear(&mut self) {
        for p in self.ps.iter_mut() {
            p.life = 0;
        }
        self.seed = 0x9e37_79b9;
        for i in 0..self.drops.len() {
            let r = self.rnd();
            self.drops[i] = [(r & 0xffff) as i32, ((r >> 16) & 0xffff) as i32, 200 + (r % 200) as i32];
        }
    }

    fn rnd(&mut self) -> u32 {
        let mut x = self.seed | 1;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        x
    }

    /// A random number in -r..r (Q16 if r is).
    pub fn jitter(&mut self, r: i32) -> i32 {
        if r <= 0 {
            return 0;
        }
        (self.rnd() % (2 * r as u32 + 1)) as i32 - r
    }

    pub fn emit(&mut self, kind: Kind, pos: [i32; 3], vel: [i32; 3], life: i32) {
        let p = &mut self.ps[self.next];
        *p = P { pos, vel, life, max: life, kind };
        self.next = (self.next + 1) % MAX;
    }

    pub fn update(&mut self, dt: i32) {
        for p in self.ps.iter_mut() {
            if p.life <= 0 {
                continue;
            }
            p.life -= dt;
            for i in 0..3 {
                p.pos[i] += (p.vel[i] as i64 * dt as i64 / 1000) as i32;
            }
            match p.kind {
                Kind::Spark => p.vel[1] -= 14 * dt * 65536 / 1000,
                Kind::Smoke | Kind::Dust | Kind::Spray => p.vel[1] += dt * 65536 / 1000,
                _ => {}
            }
        }
    }

    pub fn draw(&self, e: &mut Engine) {
        for p in self.ps.iter() {
            if p.life <= 0 {
                continue;
            }
            let age = 256 - p.life * 256 / p.max.max(1); // 0 new .. 256 gone
            let (size, col, mode) = match p.kind {
                Kind::Smoke => (9000 + age * 90, [200, 200, 204], 1),
                Kind::Dust => (9000 + age * 90, [190, 160, 116], 1),
                Kind::Spray => (8000 + age * 80, [190, 196, 206], 1),
                Kind::Spark => (5000, [255, 220 - (age / 2) as u8, 80], 2),
                Kind::Flame => (20000 - age * 50, [255, (200 - age / 2).max(40) as u8, (90 - age / 3).max(0) as u8], 2),
                Kind::Snow => (9000, [250, 250, 255], 0),
            };
            e.splat(p.pos, size, col, mode);
        }
    }

    /// Rain streaks or snow flakes across the screen; `speed` makes the rain slant and the snow rush.
    pub fn weather(&mut self, e: &mut Engine, rain: bool, speed: i32, dt: i32) {
        let (w, h) = (e.w as i32, e.h as i32);
        let u = e.unit();
        let n = if rain { 56 } else { 48 };
        let streak = rain as i32;
        for i in 0..n {
            let d = self.drops[i];
            let fall = if rain { d[2] * 9 } else { d[2] * 2 };
            let mut y = d[1] + fall * dt / 1000 * 256 / 256;
            let mut x = d[0] + if rain { -speed * dt / 600 } else { (self.rnd() % 3) as i32 * 40 - 40 - speed * dt / 900 };
            if y > 0xffff {
                y -= 0xffff;
                x = (self.rnd() & 0xffff) as i32;
            }
            x = x.rem_euclid(0x10000);
            self.drops[i] = [x, y, d[2]];
            let (sx, sy) = (x * w >> 16, y * h >> 16);
            if rain {
                let len = (3 + d[2] / 60) * u;
                let c = sc_sdk::rgb(170, 186, 210);
                for k in 0..len {
                    e.pixel(sx - k * streak / 3, sy + k, c);
                }
            } else {
                let s = if d[2] > 300 { 2 * u } else { u };
                e.rect(sx, sy, s, s, sc_sdk::rgb(250, 250, 255));
            }
        }
    }
}
