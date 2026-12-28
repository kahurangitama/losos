//! Soft added light from the engine's `flare` (a glow that faces the eye) and `glow` (a pool of light lying on the road):
//! street lamps, headlights and the pools they throw, tail lights, the nitro flame. Lights fade into the fog by hand,
//! because added light is not fogged by the engine.
use sc_3d::lit::{Detail, Ramp};
use sc_3d::Engine;

pub const WARM: usize = 0;
pub const RED: usize = 1;
pub const FIRE: usize = 2;
pub const COLD: usize = 3;

pub struct Lights {
    /// A round spot: bright in the middle, nothing at the edge.
    round: Detail,
    /// A long spot, brighter near its start (v = 63): the pool of a headlight.
    beam: Detail,
    ramps: [Ramp; 4],
}

impl Lights {
    pub fn build(&mut self) {
        for y in 0..64i32 {
            for x in 0..64i32 {
                let (dx, dy) = (x - 32, y - 32);
                let r2 = dx * dx + dy * dy;
                let f = (1024 - r2).max(0); // 0..1024
                self.round[(y * 64 + x) as usize] = (f * f / 8300).min(127) as i8;
                // the beam widens and fades away from the car
                let along = 63 - y; // 0 at the car .. 63 far
                let half = 10 + along * 22 / 63;
                let side = (32 - (dx.abs() * 32 / half.max(1))).max(0);
                let v = side * (90 - along) / 90 * 4;
                self.beam[(y * 64 + x) as usize] = v.clamp(0, 127) as i8;
            }
        }
        self.ramps[WARM].shine([70, 56, 20], [210, 190, 120], [255, 250, 220]);
        self.ramps[RED].shine([60, 0, 0], [200, 20, 20], [255, 120, 100]);
        self.ramps[FIRE].shine([110, 30, 0], [250, 130, 20], [255, 240, 160]);
        self.ramps[COLD].shine([10, 20, 50], [90, 140, 220], [220, 240, 255]);
    }

    /// How much dimmer a light at `at` is seen from `cam`: 0 near, down to -127 at the far end of the fog.
    pub fn fade(e: &Engine, cam: [i32; 3], at: [i32; 3]) -> Option<i32> {
        let (dx, dz) = ((at[0] - cam[0]) as i64 >> 8, (at[2] - cam[2]) as i64 >> 8);
        let d = (sc_3d::isqrt((dx * dx + dz * dz) as u64) << 8) as i32;
        if d > e.fog_far {
            return None;
        }
        let f = ((d - e.fog_near).max(0) as i64 * 110 / (e.fog_far - e.fog_near).max(1) as i64) as i32;
        Some(-f)
    }

    /// A glow facing the eye at `at`, half size `r` (Q16).
    pub fn spot(&self, e: &mut Engine, cam: [i32; 3], at: [i32; 3], r: i32, ramp: usize, dim: i32) {
        if let Some(f) = Self::fade(e, cam, at) {
            e.flare(at, [r, r], 0, &self.round, [0, 0, 63, 63], &self.ramps[ramp], dim + f);
        }
    }

    /// A pool of light on the road: the four corners (near left, near right, far right, far left), drawn under what stands.
    pub fn pool(&self, e: &mut Engine, cam: [i32; 3], c: [[i32; 3]; 4], beam: bool, ramp: usize, dim: i32) {
        let mid = [(c[0][0] + c[2][0]) / 2, c[0][1], (c[0][2] + c[2][2]) / 2];
        if let Some(f) = Self::fade(e, cam, mid) {
            let d = if beam { &self.beam } else { &self.round };
            e.glow(c, d, [[0, 63], [63, 63], [63, 0], [0, 0]], &self.ramps[ramp], dim + f, true);
        }
    }
}
