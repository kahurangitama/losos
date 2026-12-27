//! Fixed-size political simulation, historical grievances and regional hazards.
use crate::*;
pub const POWERS: [&str; 4] = ["Royal Muster", "Harvest Rite", "Trade Mission", "War Drums"];
pub const POWER_COST: u16 = 30;
pub const POWER_COOLDOWN: u8 = 12;
pub const HAZARDS: [&str; 5] = ["None", "Drought", "Flood", "Wildfire", "Earthquake"];
pub const HISTORIES: [&str; 6] = [
    "Border feud",
    "Trading pact",
    "Old betrayal",
    "Shared harvest",
    "Lost expedition",
    "Peace congress",
];
pub const HISTORY_DELTA: [i8; 6] = [-14, 12, -20, 8, -8, 16];
pub const POLITICAL_EVENTS: [&str; 7] = [
    "Royal decree",
    "Revolt",
    "Order restored",
    "Local festival",
    "Disaster begins",
    "Relief convoy",
    "Disaster ends",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct History {
    pub a: u8,
    pub b: u8,
    pub kind: u8,
    pub years_ago: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hazard {
    pub center: u16,
    pub kind: u8,
    pub left: u8,
}
impl Hazard {
    pub const NONE: Self = Self {
        center: 0,
        kind: 0,
        left: 0,
    };
    pub fn affects(self, p: u16) -> bool {
        self.left > 0 && dist(self.center, p) <= 5
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Politics {
    /// Directional opinion: [observer][actor], not the symmetric treaty.
    pub trust: [[i8; FACTIONS]; FACTIONS],
    pub betrayals: [[u8; FACTIONS]; FACTIONS],
    pub cooldown: [u8; FACTIONS],
    pub stability: [u8; CITIES],
    pub revolt: [u8; CITIES],
    pub hazards: [Hazard; FACTIONS],
}
impl Politics {
    pub const EMPTY: Self = Self {
        trust: [[0; 4]; 4],
        betrayals: [[0; 4]; 4],
        cooldown: [0; 4],
        stability: [75; CITIES],
        revolt: [0; CITIES],
        hazards: [Hazard::NONE; 4],
    };
    pub const SERIAL_BYTES: usize = 32 + 4 + CITIES * 2 + 4 * 4;
    pub fn valid(&self) -> bool {
        for i in 0..4 {
            if self.cooldown[i] > POWER_COOLDOWN {
                return false;
            }
            let h = self.hazards[i];
            if h.kind > 4
                || h.left > 5
                || h.center as usize >= CELLS
                || (h.left == 0 && h != Hazard::NONE)
                || (h.left != 0 && h.kind == 0)
            {
                return false;
            }
            for j in 0..4 {
                if !(-100..=100).contains(&self.trust[i][j])
                    || self.betrayals[i][j] > 15
                    || (i == j && (self.trust[i][j] != 0 || self.betrayals[i][j] != 0))
                {
                    return false;
                }
            }
        }
        self.stability.iter().all(|&x| x <= 100) && self.revolt.iter().all(|&x| x <= 4)
    }
}
impl Game {
    /// Historical chronology is derived from seed and house IDs, not player slots.
    pub fn history(&self) -> [History; 4] {
        core::array::from_fn(|i| {
            let roll = hash(self.seed ^ 0x686973746f7279 ^ ((i as u64) << 24));
            let a = (roll % 4) as u8;
            let b = (a + 1 + ((roll >> 8) % 3) as u8) % 4;
            let slot = |house| {
                self.kingdoms
                    .iter()
                    .position(|k| k.house == house)
                    .unwrap_or(0) as u8
            };
            History {
                a: slot(a),
                b: slot(b),
                kind: ((roll >> 16) % 6) as u8,
                years_ago: 88 - i as u8 * 20 - ((roll >> 24) % 12) as u8,
            }
        })
    }
    pub(crate) fn seed_history(&mut self) {
        for h in self.history() {
            let d = HISTORY_DELTA[h.kind as usize];
            self.remember(h.a, h.b, d);
            self.remember(h.b, h.a, d);
        }
    }
    pub(crate) fn remember(&mut self, observer: u8, actor: u8, change: i8) {
        if observer == actor || observer >= 4 || actor >= 4 {
            return;
        }
        let t = &mut self.politics.trust[observer as usize][actor as usize];
        *t = (*t as i16 + change as i16).clamp(-100, 100) as i8;
    }
    pub fn opinion(&self, observer: u8, actor: u8) -> i16 {
        if observer >= 4 || actor >= 4 {
            return 0;
        }
        self.politics.trust[observer as usize][actor as usize] as i16
            - self.politics.betrayals[observer as usize][actor as usize] as i16 * 5
    }
    pub(crate) fn remember_treaty(&mut self, actor: u8, other: u8, old: u8, new: u8) {
        let d = match (old, new) {
            (2, 1) => -40,
            (_, 1) => -20,
            (1, 0) => 10,
            (_, 2) => 15,
            (2, 0) => -12,
            _ => 0,
        };
        self.remember(other, actor, d);
        if old == 2 && new == 1 {
            let b = &mut self.politics.betrayals[other as usize][actor as usize];
            *b = b.saturating_add(1).min(15);
        }
    }
    pub fn power_available(&self, f: u8) -> bool {
        f < 4
            && self.alive(f)
            && self.politics.cooldown[f as usize] == 0
            && self.kingdoms[f as usize].gold >= POWER_COST
            && (self.kingdoms[f as usize].house != 3
                || ((0..4).any(|o| self.relations[f as usize][o] == 1 && self.alive(o as u8))
                    && self.units.iter().any(|u| {
                        u.owner == f && !civilian(u.kind) && u.moves < MOV[u.kind as usize]
                    })))
    }
    pub fn use_power(&mut self, f: u8) -> Result<()> {
        if !self.power_available(f) {
            return Err(Error::Locked);
        }
        let house = self.kingdoms[f as usize].house;
        self.kingdoms[f as usize].gold -= POWER_COST;
        self.politics.cooldown[f as usize] = POWER_COOLDOWN;
        match house {
            0 => {
                for c in &mut self.cities {
                    if c.owner == f {
                        c.progress = c.progress.saturating_add(8).min(COST[c.project as usize]);
                        c.hp = (c.hp + 4).min(20);
                    }
                }
            }
            1 => {
                for (i, c) in self.cities.iter_mut().enumerate() {
                    if c.owner == f {
                        c.food = c.food.saturating_add(24);
                        self.politics.stability[i] = (self.politics.stability[i] + 15).min(100);
                    }
                }
            }
            2 => {
                self.kingdoms[f as usize].science =
                    self.kingdoms[f as usize].science.saturating_add(16);
                for o in 0..4u8 {
                    if o != f && self.alive(o) && self.relations[f as usize][o as usize] != 1 {
                        self.remember(o, f, 18);
                    }
                }
            }
            _ => {
                for u in &mut self.units {
                    if u.owner == f && !civilian(u.kind) {
                        u.moves = MOV[u.kind as usize];
                    }
                }
            }
        }
        self.log(16, f, house, 0);
        Ok(())
    }
    pub fn festival(&mut self, f: u8, i: usize) -> Result<()> {
        if f >= 4 || i >= CITIES || self.cities[i].owner != f {
            return Err(Error::NotOwned);
        }
        if self.politics.stability[i] >= 85 && self.politics.revolt[i] == 0 {
            return Err(Error::Locked);
        }
        if self.kingdoms[f as usize].gold < 20 {
            return Err(Error::Poor);
        }
        self.kingdoms[f as usize].gold -= 20;
        self.politics.stability[i] = self.politics.stability[i].saturating_add(25).min(100);
        self.politics.revolt[i] = self.politics.revolt[i].saturating_sub(1);
        self.log(19, f, 0, self.cities[i].pos);
        Ok(())
    }
    pub fn relief(&mut self, f: u8) -> Result<()> {
        if f >= 4 || self.politics.hazards[f as usize].left == 0 {
            return Err(Error::NoTarget);
        }
        if self.kingdoms[f as usize].gold < 20 {
            return Err(Error::Poor);
        }
        self.kingdoms[f as usize].gold -= 20;
        let h = self.politics.hazards[f as usize];
        for (i, c) in self.cities.iter().enumerate() {
            if c.owner == f && h.affects(c.pos) {
                self.politics.stability[i] = (self.politics.stability[i] + 12).min(100);
            }
        }
        self.politics.hazards[f as usize].left = h.left.saturating_sub(2);
        if self.politics.hazards[f as usize].left == 0 {
            self.politics.hazards[f as usize] = Hazard::NONE;
        }
        self.log(21, f, h.kind, h.center);
        Ok(())
    }
    /// Hazard is geographical, so another kingdom's city in the same radius is affected.
    pub fn local_hazard(&self, p: u16) -> u8 {
        self.politics
            .hazards
            .iter()
            .find(|h| h.affects(p))
            .map_or(0, |h| h.kind)
    }
    pub(crate) fn political_ai(&mut self, f: u8) {
        let k = self.kingdoms[f as usize];
        if k.gold >= 45 && self.politics.hazards[f as usize].left >= 2 {
            let _ = self.relief(f);
        }
        if k.gold >= 45 {
            if let Some(i) = (0..CITIES).find(|&i| {
                self.cities[i].owner == f
                    && (self.politics.stability[i] < 35 || self.politics.revolt[i] > 0)
            }) {
                let _ = self.festival(f, i);
            }
        }
        if k.gold >= 60 {
            let conflict =
                (0..4).any(|o| self.relations[f as usize][o] == 1 && self.alive(o as u8));
            if k.house != 3 || conflict {
                let _ = self.use_power(f);
            }
        }
    }
    pub(crate) fn political_tick(&mut self) {
        for f in 0..4 {
            self.politics.cooldown[f] = self.politics.cooldown[f].saturating_sub(1);
            if self.turn % 8 == 0 {
                for t in &mut self.politics.trust[f] {
                    *t -= t.signum();
                }
            }
        }
        for i in 0..CITIES {
            let c = self.cities[i];
            if c.owner == NONE {
                continue;
            }
            let f = c.owner as usize;
            let war = (0..4).any(|o| self.relations[f][o] == 1 && self.alive(o as u8));
            let hazard = self.local_hazard(c.pos);
            let food = self.yields(c).0;
            let mut delta = if war { -1 } else { 2 };
            if food < c.pop as u16 {
                delta -= 4;
            }
            if c.hp < 12 {
                delta -= 4;
            }
            if self.kingdoms[f].gold < 10 {
                delta -= 2;
            }
            if c.buildings & 32 != 0 {
                delta += 1;
            }
            if hazard != 0 {
                delta -= 3;
            }
            if self.politics.revolt[i] > 0 {
                self.politics.revolt[i] -= 1;
                if self.politics.revolt[i] == 0 {
                    self.politics.stability[i] = self.politics.stability[i].max(28);
                    self.log(18, c.owner, 0, c.pos);
                }
            } else {
                self.politics.stability[i] =
                    (self.politics.stability[i] as i16 + delta).clamp(0, 100) as u8;
                if self.politics.stability[i] <= 12 {
                    self.politics.revolt[i] = 4;
                    self.cities[i].progress = self.cities[i].progress.saturating_sub(10);
                    self.cities[i].hp = self.cities[i].hp.saturating_sub(3).max(1);
                    self.log(17, c.owner, 0, c.pos);
                }
            }
        }
        for f in 0..4 {
            let h = self.politics.hazards[f];
            if h.left > 0 {
                self.politics.hazards[f].left -= 1;
                if h.left == 1 {
                    self.politics.hazards[f] = Hazard::NONE;
                    self.log(22, f as u8, h.kind, h.center);
                }
            }
        }
        if self.turn >= 11 && self.turn % 11 == 0 {
            let r = hash(self.seed ^ ((self.turn as u64) << 27) ^ 0xd15a57e2);
            let f = (r % 4) as u8;
            let count = self.count_cities(f);
            if count > 0 && self.politics.hazards[f as usize].left == 0 {
                let Some(c) = self
                    .cities
                    .iter()
                    .filter(|c| c.owner == f)
                    .nth(((r >> 8) % count as u64) as usize)
                    .copied()
                else {
                    return;
                };
                let h = Hazard {
                    center: c.pos,
                    kind: 1 + ((r >> 16) % 4) as u8,
                    left: 3 + ((r >> 24) % 3) as u8,
                };
                self.politics.hazards[f as usize] = h;
                for (i, c) in self.cities.iter_mut().enumerate() {
                    if c.owner != NONE && h.affects(c.pos) {
                        c.hp = c.hp.saturating_sub(if h.kind == 4 { 7 } else { 2 }).max(1);
                        c.food = c.food.saturating_sub(if h.kind == 1 { 16 } else { 6 });
                        self.politics.stability[i] = self.politics.stability[i].saturating_sub(10);
                    }
                }
                self.log(20, f, h.kind, h.center);
            }
        }
    }
}
