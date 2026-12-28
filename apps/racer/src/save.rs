//! What the game remembers on the memory card: records of every layout, medals, trophies, what is unlocked, the
//! settings, a championship in progress (`/RACER.SAV`), and the best time trial lap of each layout as a ghost
//! (`/RACERG0.DAT` .. `/RACERG7.DAT`). Without a card nothing is kept and the game plays the same.
use crate::game::{Ghost, GhostPt, GHOST_MAX, MAX_CARS};

pub const LAYOUTS: usize = 8; // 4 tracks, both ways
pub const SAVE_PATH: &str = "/RACER.SAV";
const MAGIC: u32 = 0x5243_5232; // "RCR2"
const SIZE: usize = 4 + 1 + LAYOUTS * 20 + 5 * 4 + 14 + 4 + MAX_CARS * 2 + 4;

/// Records of one layout (track and direction).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Rec {
    pub best_lap: u32,
    pub best_race: u32,
    /// Time trial medal: 0 none, 1 bronze, 2 silver, 3 gold.
    pub medal: u8,
    pub wins: u16,
    pub podiums: u16,
    /// Checkpoint: most laps; elimination: wins.
    pub cp_laps: u16,
    pub elim_wins: u16,
}

/// A championship being driven: which cup, the next round, the points of every car.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Cup {
    pub active: bool,
    pub gold: bool,
    pub round: u8,
    pub seed: u16,
    pub points: [u16; MAX_CARS],
}

pub mod unlock {
    pub const RALLY: u32 = 1;
    pub const FORMULA: u32 = 2;
    pub const GOLD_CUP: u32 = 4;
    /// Reverse of track k: bit `REVERSE << k`.
    pub const REVERSE: u32 = 1 << 8;
    pub const BRONZE_WON: u32 = 1 << 16;
    pub const GOLD_WON: u32 = 1 << 17;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Save {
    pub recs: [Rec; LAYOUTS],
    pub unlocked: u32,
    pub races: u32,
    pub wins: u32,
    pub podiums: u32,
    /// Distance driven, in units.
    pub distance: u32,
    // settings
    pub car: u8,
    pub paint: u8,
    /// 0 auto, 1 high (240x320), 2 low (120x160).
    pub quality: u8,
    pub view: u8,
    pub fps: u8,
    pub level: u8,
    pub laps: u8,
    pub opponents: u8,
    pub track: u8,
    pub time: u8,
    pub weather: u8,
    pub reverse: u8,
    /// 0 music and effects, 1 effects, 2 off.
    pub sound: u8,
    /// 1: the road and the land have textures, 0: flat colours (faster).
    pub textures: u8,
    pub cup: Cup,
}

impl Default for Save {
    fn default() -> Save {
        Save {
            recs: [Rec::default(); LAYOUTS],
            unlocked: 0,
            races: 0,
            wins: 0,
            podiums: 0,
            distance: 0,
            car: 0,
            paint: 0,
            quality: 0,
            view: 0,
            fps: 0,
            level: 1,
            laps: 3,
            opponents: 5,
            track: 0,
            time: 0,
            weather: 0,
            reverse: 0,
            sound: 0,
            textures: 1,
            cup: Cup::default(),
        }
    }
}

struct W<'a> {
    b: &'a mut [u8],
    at: usize,
}

impl W<'_> {
    fn put(&mut self, v: u32, n: usize) {
        for k in 0..n {
            if self.at < self.b.len() {
                self.b[self.at] = (v >> (8 * k)) as u8;
            }
            self.at += 1;
        }
    }
}

struct R<'a> {
    b: &'a [u8],
    at: usize,
}

impl R<'_> {
    fn get(&mut self, n: usize) -> u32 {
        let mut v = 0u32;
        for k in 0..n {
            v |= (*self.b.get(self.at).unwrap_or(&0) as u32) << (8 * k);
            self.at += 1;
        }
        v
    }
}

fn sum(b: &[u8]) -> u32 {
    b.iter().fold(0x1234_5678u32, |h, &x| h.rotate_left(5) ^ x as u32)
}

impl Save {
    pub const BYTES: usize = SIZE;

    pub fn encode(&self, out: &mut [u8; SIZE]) {
        let mut w = W { b: out, at: 0 };
        w.put(MAGIC, 4);
        w.put(2, 1);
        for r in &self.recs {
            w.put(r.best_lap, 4);
            w.put(r.best_race, 4);
            w.put(r.medal as u32, 1);
            w.put(r.wins as u32, 2);
            w.put(r.podiums as u32, 2);
            w.put(r.cp_laps as u32, 2);
            w.put(r.elim_wins as u32, 2);
            w.put(0, 3);
        }
        for v in [self.unlocked, self.races, self.wins, self.podiums, self.distance] {
            w.put(v, 4);
        }
        for v in [self.car, self.paint, self.quality, self.view, self.fps, self.level, self.laps, self.opponents, self.track, self.time, self.weather, self.reverse, self.sound, self.textures] {
            w.put(v as u32, 1);
        }
        w.put(self.cup.active as u32 | (self.cup.gold as u32) << 1 | (self.cup.round as u32) << 8 | (self.cup.seed as u32) << 16, 4);
        for p in self.cup.points {
            w.put(p as u32, 2);
        }
        let end = w.at;
        let s = sum(&w.b[..end]);
        w.put(s, 4);
    }

    /// Read a saved file; anything damaged or of another version gives the defaults.
    pub fn decode(b: &[u8]) -> Save {
        let mut s = Save::default();
        if b.len() < SIZE {
            return s;
        }
        let mut r = R { b, at: 0 };
        if r.get(4) != MAGIC || r.get(1) != 2 {
            return s;
        }
        let want = sum(&b[..SIZE - 4]);
        let got = u32::from_le_bytes([b[SIZE - 4], b[SIZE - 3], b[SIZE - 2], b[SIZE - 1]]);
        if want != got {
            return s;
        }
        for rec in s.recs.iter_mut() {
            rec.best_lap = r.get(4);
            rec.best_race = r.get(4);
            rec.medal = r.get(1) as u8;
            rec.wins = r.get(2) as u16;
            rec.podiums = r.get(2) as u16;
            rec.cp_laps = r.get(2) as u16;
            rec.elim_wins = r.get(2) as u16;
            r.get(3);
        }
        s.unlocked = r.get(4);
        s.races = r.get(4);
        s.wins = r.get(4);
        s.podiums = r.get(4);
        s.distance = r.get(4);
        let mut set = [0u8; 14];
        for v in set.iter_mut() {
            *v = r.get(1) as u8;
        }
        [s.car, s.paint, s.quality, s.view, s.fps, s.level, s.laps, s.opponents, s.track, s.time, s.weather, s.reverse, s.sound, s.textures] = set;
        let c = r.get(4);
        s.cup.active = c & 1 != 0;
        s.cup.gold = c & 2 != 0;
        s.cup.round = (c >> 8) as u8;
        s.cup.seed = (c >> 16) as u16;
        for p in s.cup.points.iter_mut() {
            *p = r.get(2) as u16;
        }
        // keep settings in range whatever the file says
        s.car %= 3;
        s.paint %= 8;
        s.quality %= 3;
        s.view %= 3;
        s.fps &= 1;
        s.level %= 3;
        s.laps = s.laps.clamp(1, 9);
        s.opponents = s.opponents.min(5);
        s.track %= 4;
        s.time %= 4;
        s.weather %= 5;
        s.reverse &= 1;
        s.sound %= 3;
        s.textures &= 1;
        s.cup.round = s.cup.round.min(3);
        s
    }

    pub fn has(&self, bits: u32) -> bool {
        self.unlocked & bits == bits
    }
}

pub fn ghost_path(layout: usize) -> &'static str {
    ["/RACERG0.DAT", "/RACERG1.DAT", "/RACERG2.DAT", "/RACERG3.DAT", "/RACERG4.DAT", "/RACERG5.DAT", "/RACERG6.DAT", "/RACERG7.DAT"][layout % LAYOUTS]
}

pub const GHOST_HEAD: usize = 12;
pub const GHOST_BYTES: usize = GHOST_HEAD + GHOST_MAX * 6;

/// Ghost file: "RG", kind, paint, lap ms, samples, then x, z, heading per sample (little endian).
pub fn ghost_encode(g: &Ghost, out: &mut [u8; GHOST_BYTES]) -> usize {
    let n = g.n.min(GHOST_MAX);
    out[0] = b'R';
    out[1] = b'G';
    out[2] = g.kind;
    out[3] = g.paint;
    out[4..8].copy_from_slice(&(g.lap_ms as u32).to_le_bytes());
    out[8..12].copy_from_slice(&(n as u32).to_le_bytes());
    for (k, p) in g.pts[..n].iter().enumerate() {
        let o = GHOST_HEAD + 6 * k;
        out[o..o + 2].copy_from_slice(&p.x.to_le_bytes());
        out[o + 2..o + 4].copy_from_slice(&p.z.to_le_bytes());
        out[o + 4..o + 6].copy_from_slice(&p.hd.to_le_bytes());
    }
    GHOST_HEAD + 6 * n
}

pub fn ghost_decode(b: &[u8], g: &mut Ghost) -> bool {
    g.n = 0;
    if b.len() < GHOST_HEAD || &b[..2] != b"RG" {
        return false;
    }
    let n = u32::from_le_bytes([b[8], b[9], b[10], b[11]]) as usize;
    if n < 2 || n > GHOST_MAX || b.len() < GHOST_HEAD + 6 * n {
        return false;
    }
    g.kind = b[2] % 3;
    g.paint = b[3] % 8;
    g.lap_ms = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as i32;
    for k in 0..n {
        let o = GHOST_HEAD + 6 * k;
        g.pts[k] = GhostPt { x: i16::from_le_bytes([b[o], b[o + 1]]), z: i16::from_le_bytes([b[o + 2], b[o + 3]]), hd: u16::from_le_bytes([b[o + 4], b[o + 5]]) };
    }
    g.n = n;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_round_trips_and_damage_gives_defaults() {
        let mut s = Save::default();
        s.recs[3] = Rec { best_lap: 23456, best_race: 70123, medal: 2, wins: 4, podiums: 9, cp_laps: 7, elim_wins: 1 };
        s.unlocked = unlock::RALLY | unlock::REVERSE << 2;
        s.races = 12;
        s.distance = 123456;
        s.car = 1;
        s.paint = 5;
        s.textures = 0;
        s.cup = Cup { active: true, gold: false, round: 2, seed: 777, points: [17, 12, 10, 5, 3, 1] };
        let mut b = [0u8; Save::BYTES];
        s.encode(&mut b);
        assert_eq!(Save::decode(&b), s);
        b[20] ^= 0x40;
        assert_eq!(Save::decode(&b), Save::default());
        assert_eq!(Save::decode(&b[..10]), Save::default());
    }

    #[test]
    fn ghost_round_trips() {
        let mut g: Box<Ghost> = crate::game::tests::zeroed();
        g.n = 3;
        g.lap_ms = 41234;
        g.kind = 2;
        g.paint = 6;
        g.pts[1] = GhostPt { x: -1200, z: 3000, hd: 65000 };
        let mut b = Box::new([0u8; GHOST_BYTES]);
        let n = ghost_encode(&g, &mut b);
        let mut h: Box<Ghost> = crate::game::tests::zeroed();
        assert!(ghost_decode(&b[..n], &mut h));
        assert_eq!((h.n, h.lap_ms, h.kind, h.paint, h.pts[1].x, h.pts[1].z, h.pts[1].hd), (3, 41234, 2, 6, -1200, 3000, 65000));
        assert!(!ghost_decode(&b[..5], &mut h));
    }
}
