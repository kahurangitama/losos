#![no_std]
pub mod input;
pub mod render;
pub mod save;
pub mod guide;
pub mod text;
pub mod ui;
pub const SIDE: usize = 32;
pub const CELLS: usize = SIDE * SIDE;
pub const FACTIONS: usize = 4;
pub const UNITS: usize = 96;
pub const CITIES: usize = 32;
pub const NONE: u8 = 255;
pub const NAMES: [&str; 4] = ["Aurelian", "Verdant", "Thalassic", "Ember"];
pub const TERRAIN: [&str; 5] = ["Water", "Grass", "Forest", "Hills", "Mountain"];
pub const RESOURCES: [&str; 4] = ["None", "Grain", "Timber", "Ore"];
pub const RELATIONS: [&str; 3] = ["Peace", "War", "Alliance"];
pub mod chronicle;
pub use chronicle::*;
pub mod rules;
pub use rules::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Tile {
    pub terrain: u8,
    pub resource: u8,
    pub seen: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub owner: u8,
    pub kind: u8,
    pub pos: u16,
    pub hp: u8,
    pub moves: u8,
}
impl Unit {
    pub const EMPTY: Self = Self {
        owner: NONE,
        kind: 0,
        pos: 0,
        hp: 0,
        moves: 0,
    };
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct City {
    pub owner: u8,
    pub pos: u16,
    pub pop: u8,
    pub food: u16,
    pub progress: u16,
    pub project: u8,
    pub buildings: u8,
    pub hp: u8,
}
impl City {
    pub const EMPTY: Self = Self {
        owner: NONE,
        pos: 0,
        pop: 0,
        food: 0,
        progress: 0,
        project: 0,
        buildings: 0,
        hp: 0,
    };
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kingdom {
    pub gold: u16,
    pub wood: u16,
    pub ore: u16,
    pub science: u16,
    pub tech: u32,
    pub house: u8,
    pub traded: u16,
    pub research: u8,
    pub aggression: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub turn: u32,
    pub code: u8,
    pub a: u8,
    pub b: u8,
    pub pos: u16,
}
impl Event {
    pub const EMPTY: Self = Self {
        turn: 0,
        code: 0,
        a: 0,
        b: 0,
        pos: 0,
    };
}
pub const EVENTS: usize = 24;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub seed: u64,
    pub turn: u32,
    pub map: [Tile; CELLS],
    pub units: [Unit; UNITS],
    pub cities: [City; CITIES],
    pub kingdoms: [Kingdom; FACTIONS],
    pub relations: [[u8; FACTIONS]; FACTIONS],
    pub events: [Event; EVENTS],
    pub event_head: u8,
    pub event_count: u8,
    pub observer: bool,
    pub scenario: u8,
    pub victor: u8,
    pub victory: u8,
    pub victory_turn: u32,
    pub contracts: [[u8; 4]; 4],
    pub market_used: [[u8; 4]; 4],
    pub politics: Politics,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    NotOwned,
    Occupied,
    Impassable,
    NoMoves,
    Peace,
    TooFar,
    Limit,
    Locked,
    Poor,
    NoTarget,
    Refused,
}
pub type Result<T> = core::result::Result<T, Error>;
pub fn hash(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
pub fn xy(p: u16) -> (i32, i32) {
    ((p as usize % SIDE) as i32, (p as usize / SIDE) as i32)
}
pub fn pos(x: i32, y: i32) -> Option<u16> {
    if x >= 0 && y >= 0 && x < SIDE as i32 && y < SIDE as i32 {
        Some((y * SIDE as i32 + x) as u16)
    } else {
        None
    }
}
pub fn dist(a: u16, b: u16) -> u16 {
    let (x, y) = xy(a);
    let (u, v) = xy(b);
    ((x - u).abs() + (y - v).abs()) as u16
}
pub fn neighbor(p: u16, d: usize) -> Option<u16> {
    let (x, y) = xy(p);
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][d % 4];
    pos(x + dx, y + dy)
}
pub fn passable(t: Tile) -> bool {
    t.terrain != 0 && t.terrain != 4
}
fn noise(seed: u64, x: usize, y: usize, scale: usize) -> i32 {
    let a = x / scale;
    let b = y / scale;
    let u = (x % scale) as i32;
    let v = (y % scale) as i32;
    let s = scale as i32;
    let h = |x: usize, y: usize| (hash(seed ^ ((x as u64) << 32) ^ y as u64) % 101) as i32;
    (h(a, b) * (s - u) * (s - v)
        + h(a + 1, b) * u * (s - v)
        + h(a, b + 1) * (s - u) * v
        + h(a + 1, b + 1) * u * v)
        / (s * s)
}
// Original terrain field, shared by generation and deterministic visual hydrology.
fn base_terrain(seed: u64, x: usize, y: usize) -> u8 {
    let e = (noise(seed, x, y, 8) * 2 + noise(seed ^ 77, x, y, 3)) / 3;
    let edge = x.min(y).min(SIDE - 1 - x).min(SIDE - 1 - y) as i32;
    let moist = noise(seed ^ 0xabc, x, y, 5);
    if edge == 0 || e + edge.min(5) * 3 < 35 {
        0
    } else if e > 85 {
        4
    } else if e > 68 {
        3
    } else if moist > 55 {
        2
    } else {
        1
    }
}
impl Game {
    pub fn new(seed: u64) -> Self {
        Self::campaign(seed, 0, 0)
    }
    pub fn campaign(seed: u64, house: u8, scenario: u8) -> Self {
        let mut g = Self {
            seed,
            turn: 1,
            map: [Tile::default(); CELLS],
            units: [Unit::EMPTY; UNITS],
            cities: [City::EMPTY; CITIES],
            kingdoms: [Kingdom {
                gold: 40,
                wood: 12,
                ore: 8,
                science: 0,
                tech: 0,
                house: 0,
                traded: 0,
                research: 0,
                aggression: 50,
            }; FACTIONS],
            relations: [[0; FACTIONS]; FACTIONS],
            events: [Event::EMPTY; EVENTS],
            event_head: 0,
            event_count: 0,
            observer: false,
            scenario: scenario.min(5),
            victor: NONE,
            victory: NONE,
            victory_turn: 0,
            contracts: [[0; 4]; 4],
            market_used: [[0; 4]; 4],
            politics: Politics::EMPTY,
        };
        for i in 0..4 {
            g.kingdoms[i].house = i as u8;
        }
        g.kingdoms[0].house = house.min(3);
        g.kingdoms[house.min(3) as usize].house = 0;
        let starts = [(5, 5), (26, 5), (5, 26), (26, 26)];
        for y in 0..SIDE {
            for x in 0..SIDE {
                let t = base_terrain(seed, x, y);
                let r = if hash(seed ^ ((y * SIDE + x) as u64).wrapping_mul(97)) % 5 == 0 {
                    match t {
                        1 => 1,
                        2 => 2,
                        3 => 3,
                        _ => 0,
                    }
                } else {
                    0
                };
                g.map[y * SIDE + x] = Tile {
                    terrain: t,
                    resource: r,
                    seen: 0,
                };
            }
        }
        // Guaranteed viable starts and traversable cross-map corridors, without flattening all geography.
        for (i, &(x, y)) in starts.iter().enumerate() {
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let p = pos(x + dx, y + dy).unwrap();
                    if !passable(g.map[p as usize]) {
                        g.map[p as usize].terrain = 1;
                        g.map[p as usize].resource = 0;
                    }
                }
            }
            let p = pos(x, y).unwrap();
            g.map[p as usize].resource = 1;
            g.map[pos(x - 1, y).unwrap() as usize] = Tile {
                terrain: 2,
                resource: 2,
                seen: 0,
            };
            g.map[pos(x, y - 1).unwrap() as usize] = Tile {
                terrain: 3,
                resource: 3,
                seen: 0,
            };
            g.cities[i] = City {
                owner: i as u8,
                pos: p,
                pop: 2,
                food: 0,
                progress: 0,
                project: 1,
                buildings: 0,
                hp: 20,
            };
            g.make_unit(i as u8, 0, pos(x + 1, y).unwrap()).unwrap();
            g.make_unit(i as u8, 1, pos(x, y + 1).unwrap()).unwrap();
            let h = g.kingdoms[i].house;
            g.kingdoms[i].aggression =
                ([65, 35, 25, 80][h as usize] as u64 + hash(seed ^ i as u64) % 19).min(100) as u8;
            if h == 2 {
                g.kingdoms[i].gold += 15
            }
            if h == 1 {
                g.kingdoms[i].wood += 8
            }
            let k = &mut g.kingdoms[i];
            match g.scenario {
                1 => {
                    k.gold += 15;
                    k.ore += 8;
                    k.aggression = k.aggression.saturating_add(10).min(100);
                }
                2 => {
                    k.gold += 35;
                    k.wood += 5;
                    k.tech |= 1;
                }
                3 => {
                    k.science += 24;
                    k.tech |= 1;
                }
                4 => {
                    k.gold += 20;
                    k.aggression = k.aggression.saturating_sub(20);
                }
                5 => {
                    k.gold += 25;
                    k.science += 12;
                }
                _ => {}
            }
        }
        for i in 5..=26 {
            for (x, y) in [(i, 5), (i, 26), (5, i), (26, i)] {
                let p = pos(x, y).unwrap() as usize;
                if !passable(g.map[p]) {
                    g.map[p].terrain = 1;
                    g.map[p].resource = 0;
                }
            }
        }
        for u in &mut g.units {
            if u.owner != NONE {
                u.moves = MOV[u.kind as usize];
            }
        }
        g.seed_history();
        g.reveal_all();
        g
    }
    pub fn unit_at(&self, p: u16) -> Option<usize> {
        self.units
            .iter()
            .position(|u| u.owner != NONE && u.pos == p)
    }
    pub fn city_at(&self, p: u16) -> Option<usize> {
        self.cities
            .iter()
            .position(|c| c.owner != NONE && c.pos == p)
    }
    pub fn alive(&self, f: u8) -> bool {
        self.cities.iter().any(|c| c.owner == f) || self.units.iter().any(|u| u.owner == f)
    }
    pub fn count_cities(&self, f: u8) -> usize {
        self.cities.iter().filter(|c| c.owner == f).count()
    }
    pub fn count_units(&self, f: u8) -> usize {
        self.units.iter().filter(|u| u.owner == f).count()
    }
    pub fn territory(&self, p: u16) -> u8 {
        let mut best = 4;
        let mut owner = NONE;
        for c in &self.cities {
            if c.owner != NONE {
                let d = dist(c.pos, p);
                if d < best {
                    best = d;
                    owner = c.owner;
                } else if d == best && owner != c.owner {
                    owner = NONE;
                }
            }
        }
        owner
    }
    pub fn visible(&self, f: u8, p: u16) -> bool {
        f < 4
            && p < CELLS as u16
            && (self
                .units
                .iter()
                .any(|u| u.owner == f && dist(u.pos, p) <= if u.kind == 0 { 4 } else { 2 })
                || self
                    .cities
                    .iter()
                    .any(|c| c.owner == f && dist(c.pos, p) <= 3))
    }
    fn reveal(&mut self, f: u8, p: u16, r: i32) {
        let (x, y) = xy(p);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() + dy.abs() <= r {
                    if let Some(p) = pos(x + dx, y + dy) {
                        self.map[p as usize].seen |= 1 << f;
                    }
                }
            }
        }
    }
    fn reveal_all(&mut self) {
        for i in 0..UNITS {
            let u = self.units[i];
            if u.owner != NONE {
                self.reveal(u.owner, u.pos, if u.kind == 0 { 4 } else { 2 });
            }
        }
        for i in 0..CITIES {
            let c = self.cities[i];
            if c.owner != NONE {
                self.reveal(c.owner, c.pos, 3);
            }
        }
    }
    fn log(&mut self, code: u8, a: u8, b: u8, p: u16) {
        self.events[self.event_head as usize] = Event {
            turn: self.turn,
            code,
            a,
            b,
            pos: p,
        };
        self.event_head = (self.event_head + 1) % EVENTS as u8;
        self.event_count = (self.event_count + 1).min(EVENTS as u8);
    }
    pub fn make_unit(&mut self, f: u8, k: u8, p: u16) -> Result<usize> {
        if f >= 4 || k as usize >= KINDS.len() || p as usize >= CELLS {
            return Err(Error::Invalid);
        }
        if !passable(self.map[p as usize]) {
            return Err(Error::Impassable);
        }
        if self.unit_at(p).is_some() || self.city_at(p).map_or(false, |i| self.cities[i].owner != f)
        {
            return Err(Error::Occupied);
        }
        let i = self
            .units
            .iter()
            .position(|u| u.owner == NONE)
            .ok_or(Error::Limit)?;
        self.units[i] = Unit {
            owner: f,
            kind: k,
            pos: p,
            hp: HP[k as usize],
            moves: 0,
        };
        self.reveal(f, p, 2);
        Ok(i)
    }
    pub fn move_unit(&mut self, f: u8, i: usize, p: u16) -> Result<()> {
        let u = *self.units.get(i).ok_or(Error::Invalid)?;
        if f >= 4 || u.owner != f {
            return Err(Error::NotOwned);
        }
        if p as usize >= CELLS {
            return Err(Error::Invalid);
        }
        if dist(u.pos, p) != 1 {
            return Err(Error::TooFar);
        }
        if !passable(self.map[p as usize]) {
            return Err(Error::Impassable);
        }
        let cost = if self.map[p as usize].terrain == 3 && u.kind != 0 {
            2
        } else {
            1
        };
        if u.moves < cost {
            return Err(Error::NoMoves);
        }
        if self.unit_at(p).is_some() || self.city_at(p).map_or(false, |c| self.cities[c].owner != f)
        {
            return self.attack(f, i, p);
        }
        self.units[i].pos = p;
        self.units[i].moves -= cost;
        self.reveal(f, p, if u.kind == 0 { 4 } else { 2 });
        Ok(())
    }
    pub fn attack(&mut self, f: u8, i: usize, p: u16) -> Result<()> {
        let u = *self.units.get(i).ok_or(Error::Invalid)?;
        if f >= 4 || u.owner != f {
            return Err(Error::NotOwned);
        }
        if p as usize >= CELLS {
            return Err(Error::Invalid);
        }
        if u.moves == 0 {
            return Err(Error::NoMoves);
        }
        if civilian(u.kind) {
            return Err(Error::Locked);
        }
        let d = dist(u.pos, p);
        if d == 0 || d > unit_range(u.kind) {
            return Err(Error::TooFar);
        }
        let target = self.unit_at(p);
        let city = self.city_at(p);
        let o = if let Some(j) = target {
            self.units[j].owner
        } else if let Some(j) = city {
            self.cities[j].owner
        } else {
            return Err(Error::NoTarget);
        };
        if f == o {
            return Err(Error::Occupied);
        }
        if self.relations[f as usize][o as usize] != 1 {
            return Err(Error::Peace);
        }
        let bonus = if self.kingdoms[f as usize].tech & 16 != 0 {
            2
        } else {
            0
        };
        let cover = if self.map[p as usize].terrain == 2 || self.map[p as usize].terrain == 3 {
            1
        } else {
            0
        };
        let house = self.kingdoms[f as usize].house;
        let trait_bonus = if house == 0 && (u.kind == 1 || u.kind == 5) {
            1
        } else if house == 3 && (u.kind == 4 || u.kind == 6) {
            2
        } else {
            0
        };
        let counter = if let Some(j) = target {
            if u.kind == 5 && self.units[j].kind == 4 {
                5
            } else {
                0
            }
        } else if u.kind == 6 {
            6
        } else {
            0
        };
        let damage = (ATT[u.kind as usize] + bonus + trait_bonus + counter)
            .saturating_sub(cover)
            .max(1);
        self.units[i].moves = 0;
        if let Some(j) = target {
            let v = self.units[j];
            self.units[j].hp = v.hp.saturating_sub(damage);
            if self.units[j].hp == 0 {
                self.units[j] = Unit::EMPTY;
                self.remember(o, f, -5);
                self.log(3, f, o, p);
            } else if d == 1 && !civilian(v.kind) {
                self.units[i].hp = u.hp.saturating_sub((ATT[v.kind as usize] / 2).max(1));
                if self.units[i].hp == 0 {
                    self.units[i] = Unit::EMPTY;
                    self.remember(f, o, -5);
                    self.log(3, o, f, u.pos);
                }
            }
        } else if let Some(j) = city {
            let defense = if self.kingdoms[o as usize].tech & 2 != 0 {
                1
            } else {
                0
            };
            self.cities[j].hp = self.cities[j].hp.saturating_sub(
                damage
                    .saturating_sub(
                        defense
                            + if self.cities[j].buildings & 64 != 0 {
                                2
                            } else {
                                0
                            },
                    )
                    .max(1),
            );
            if self.cities[j].hp == 0 {
                self.cities[j].owner = f;
                self.cities[j].hp = 10;
                self.cities[j].pop = self.cities[j].pop.saturating_sub(1).max(1);
                self.cities[j].progress = 0;
                self.cities[j].project = 1;
                self.politics.stability[j] = 32;
                self.politics.revolt[j] = 0;
                self.remember(o, f, -22);
                self.log(4, f, o, p);
                self.reveal(f, p, 3);
            }
        }
        Ok(())
    }
    pub fn found(&mut self, f: u8, i: usize) -> Result<()> {
        let u = *self.units.get(i).ok_or(Error::Invalid)?;
        if f >= 4 || u.owner != f {
            return Err(Error::NotOwned);
        }
        if u.kind != 3 {
            return Err(Error::Locked);
        }
        if u.moves == 0 {
            return Err(Error::NoMoves);
        }
        if self
            .cities
            .iter()
            .any(|c| c.owner != NONE && dist(c.pos, u.pos) < 4)
        {
            return Err(Error::Occupied);
        }
        if self.territory(u.pos) != NONE && self.territory(u.pos) != f {
            return Err(Error::Occupied);
        }
        let c = self
            .cities
            .iter()
            .position(|c| c.owner == NONE)
            .ok_or(Error::Limit)?;
        self.cities[c] = City {
            owner: f,
            pos: u.pos,
            pop: 1,
            food: 0,
            progress: 0,
            project: 1,
            buildings: 0,
            hp: 20,
        };
        self.politics.stability[c] = 75;
        self.politics.revolt[c] = 0;
        self.units[i] = Unit::EMPTY;
        self.reveal(f, u.pos, 3);
        self.log(1, f, 0, u.pos);
        Ok(())
    }
    pub fn project(&mut self, f: u8, i: usize, k: u8) -> Result<()> {
        let c = self.cities.get_mut(i).ok_or(Error::Invalid)?;
        if f >= 4 || c.owner != f {
            return Err(Error::NotOwned);
        }
        if k as usize >= PROJECTS.len() {
            return Err(Error::Invalid);
        }
        if c.buildings & building_bit(k) != 0 {
            return Err(Error::Occupied);
        }
        if self.kingdoms[f as usize].tech & PROJECT_REQ[k as usize] != PROJECT_REQ[k as usize] {
            return Err(Error::Locked);
        }
        if c.project != k {
            c.project = k;
            c.progress = 0;
        }
        Ok(())
    }
    pub fn research(&mut self, f: u8, k: u8) -> Result<()> {
        if f >= 4 || k as usize >= TECHS.len() {
            return Err(Error::Invalid);
        }
        if !self.research_available(f, k) {
            return Err(Error::Locked);
        }
        let a = &mut self.kingdoms[f as usize];
        a.research = k;
        Ok(())
    }
    pub fn diplomacy(&mut self, f: u8, o: u8, r: u8) -> Result<()> {
        if f >= 4 || o >= 4 || f == o || r >= 3 || !self.alive(f) || !self.alive(o) {
            return Err(Error::Invalid);
        }
        if self.relations[f as usize][o as usize] == r {
            return Ok(());
        }
        let old = self.relations[f as usize][o as usize];
        if r == 2
            && self.opinion(o, f) < -35
            && (self.kingdoms[f as usize].tech & (1 << 17) == 0 || self.opinion(o, f) < -75)
        {
            return Err(Error::Refused);
        }
        if r == 2
            && (self.relations[f as usize][o as usize] == 1
                || (self.kingdoms[o as usize].aggression > 70
                    && self.kingdoms[f as usize].tech & (1 << 17) == 0))
        {
            return Err(Error::Refused);
        }
        if r == 0
            && self.relations[f as usize][o as usize] == 1
            && self.count_units(o) > self.count_units(f) + 3
            && self.kingdoms[o as usize].aggression > 60
            && self.kingdoms[f as usize].tech & (1 << 17) == 0
        {
            return Err(Error::Refused);
        }
        self.relations[f as usize][o as usize] = r;
        self.relations[o as usize][f as usize] = r;
        self.remember_treaty(f, o, old, r);
        self.log(5, f, o, r as u16);
        Ok(())
    }
    pub fn trade(&mut self, f: u8, o: u8, kind: u8) -> Result<()> {
        self.exchange(f, o, kind, 5).map(|_| ())
    }
    pub fn yields(&self, c: City) -> (u16, u16, u16, u16, u16) {
        let mut food = 2u16;
        let mut prod = 1u16;
        let mut wood = 0;
        let mut ore = 0;
        for d in 0..5 {
            let p = if d == 4 {
                Some(c.pos)
            } else {
                neighbor(c.pos, d)
            };
            if let Some(p) = p {
                let t = self.map[p as usize];
                match t.terrain {
                    1 => food += 2,
                    2 => {
                        food += 1;
                        wood += 1;
                        prod += 1
                    }
                    3 => {
                        ore += 1;
                        prod += 2
                    }
                    _ => {}
                }
                match t.resource {
                    1 => food += 2,
                    2 => wood += 2,
                    3 => ore += 2,
                    _ => {}
                }
            }
        }
        if c.buildings & 1 != 0 {
            food += 3;
        }
        if self.kingdoms[c.owner as usize].tech & 1 != 0 {
            food += 2;
        }
        let k = self.kingdoms[c.owner as usize];
        let extra_gold = if c.buildings & 2 != 0 { 4 } else { 0 }
            + if c.buildings & 8 != 0 { 6 } else { 0 }
            + if k.house == 2 { 2 } else { 0 };
        if c.buildings & 32 != 0 {
            food += 4
        }
        if k.tech & (1 << 12) != 0 {
            food += 2
        }
        if k.house == 1 {
            food += 2;
            wood += 1
        }
        if k.house == 0 {
            prod += 1
        }
        if k.house == 3 {
            ore += 1
        }
        if k.tech & (1 << 7) != 0 {
            ore += 1
        }
        let mut prod = prod + c.pop as u16 / 2;
        let mut gold = c.pop as u16 + extra_gold;
        match self.local_hazard(c.pos) {
            1 => food = food.saturating_sub(5),
            2 => {
                food = food.saturating_sub(3);
                prod = prod.saturating_sub(2);
            }
            3 => {
                wood /= 2;
                prod = prod.saturating_sub(3);
            }
            4 => {
                prod /= 2;
                gold /= 2;
            }
            _ => {}
        }
        if self
            .city_at(c.pos)
            .map_or(false, |i| self.politics.revolt[i] > 0)
        {
            prod = 0;
            gold /= 2;
            wood /= 2;
            ore /= 2;
        }
        (food, prod, wood, ore, gold)
    }
    fn economy(&mut self, f: u8) {
        for i in 0..CITIES {
            let c = self.cities[i];
            if c.owner != f {
                continue;
            }
            let (food, prod, wood, ore, gold) = self.yields(c);
            let k = &mut self.kingdoms[f as usize];
            k.gold = k.gold.saturating_add(gold);
            k.wood = k.wood.saturating_add(wood);
            k.ore = k.ore.saturating_add(ore);
            if self.politics.revolt[i] == 0 {
                k.science = k.science.saturating_add(
                    c.pop as u16
                        + if c.buildings & 2 != 0 { 1 } else { 0 }
                        + if c.buildings & 128 != 0 { 5 } else { 0 }
                        + if k.tech & (1 << 5) != 0 { 2 } else { 0 },
                );
            }
            let city = &mut self.cities[i];
            city.food = city
                .food
                .saturating_add(food.saturating_sub(city.pop as u16));
            if food < city.pop as u16 {
                city.food = city.food.saturating_sub(city.pop as u16 - food);
                if city.food == 0 && city.pop > 1 {
                    city.pop -= 1;
                }
            }
            if city.food >= city.pop as u16 * 8 && city.pop < 12 {
                city.food -= city.pop as u16 * 8;
                city.pop += 1;
            }
            city.hp = (city.hp + 1).min(20);
            city.progress = city
                .progress
                .saturating_add(prod)
                .min(COST[c.project as usize]);
            if city.progress < COST[c.project as usize] || self.politics.revolt[i] > 0 {
                continue;
            }
            let k = self.kingdoms[f as usize];
            let w = if c.project == 2 || c.project >= 3 {
                5
            } else {
                2
            };
            let o = if matches!(project_unit(c.project), Some(1 | 2 | 4 | 5 | 6)) {
                3
            } else {
                0
            };
            if k.wood < w || k.ore < o || k.gold < 5 {
                continue;
            }
            let done = if building_bit(c.project) != 0 {
                self.cities[i].buildings |= building_bit(c.project);
                self.cities[i].project = 1;
                true
            } else if self.count_units(f) >= 24 {
                false
            } else {
                let mut spot = None;
                for d in 0..5 {
                    if let Some(p) = if d == 4 {
                        Some(c.pos)
                    } else {
                        neighbor(c.pos, d)
                    } {
                        if passable(self.map[p as usize])
                            && self.unit_at(p).is_none()
                            && self.city_at(p).map_or(true, |j| self.cities[j].owner == f)
                        {
                            spot = Some(p);
                            break;
                        }
                    }
                }
                spot.map_or(false, |p| {
                    self.make_unit(f, project_unit(c.project).unwrap(), p)
                        .is_ok()
                })
            };
            if done {
                self.kingdoms[f as usize].wood -= w;
                self.kingdoms[f as usize].ore -= o;
                self.kingdoms[f as usize].gold -= 5;
                self.cities[i].progress = 0;
                self.log(2, f, c.project, c.pos);
            }
        }
        let k = &mut self.kingdoms[f as usize];
        let r = k.research;
        if (r as usize) < TECHS.len() && k.tech & (1 << r) == 0 && k.science >= TCOST[r as usize] {
            k.science -= TCOST[r as usize];
            k.tech |= 1 << r;
            k.research = NONE;
            self.log(6, f, r, 0);
        }
        // Upkeep: if insolvent, troops disband one at a time; all factions use identical rules.
        let upkeep = self.count_units(f) as u16;
        let k = &mut self.kingdoms[f as usize];
        if k.gold < upkeep {
            if let Some(i) = self.units.iter().position(|u| u.owner == f && u.kind != 3) {
                self.units[i] = Unit::EMPTY;
            }
            k.gold = 0;
        } else {
            k.gold -= upkeep;
        }
    }
    pub fn ai(&mut self, f: u8) {
        if f >= 4 || !self.alive(f) {
            return;
        }
        self.political_ai(f);
        let k = self.kingdoms[f as usize];
        if k.research == NONE || k.tech & (1 << k.research) != 0 {
            let order = match k.house {
                0 => [0, 1, 7, 2, 4, 8, 3, 13, 14, 6, 5, 9, 10, 11, 12, 15, 16, 17],
                1 => [0, 10, 12, 3, 8, 5, 11, 1, 2, 7, 6, 9, 13, 14, 15, 16, 4, 17],
                2 => [0, 3, 9, 15, 8, 11, 5, 10, 16, 17, 1, 2, 7, 6, 4, 12, 13, 14],
                _ => [0, 6, 1, 2, 7, 4, 14, 3, 8, 13, 9, 5, 10, 11, 12, 15, 16, 17],
            };
            for t in order {
                if self.research(f, t).is_ok() {
                    break;
                }
            }
        }
        // Diplomacy utility: trade/alliances suit cautious kingdoms; aggressive kingdoms target nearby rivals.
        if self.turn % 13 == f as u32 {
            for o in 0..4u8 {
                if o == f || !self.alive(o) {
                    continue;
                }
                let r = self.relations[f as usize][o as usize];
                let mut near = 64;
                for c in &self.cities {
                    if c.owner == f {
                        for d in &self.cities {
                            if d.owner == o {
                                near = near.min(dist(c.pos, d.pos));
                            }
                        }
                    }
                }
                let score = k.aggression as i32
                    + ((self.count_units(f) as i32 - self.count_units(o) as i32) * 3)
                    - near as i32 * 2
                    - self.opinion(f, o) as i32 / 2;
                if r != 1 && score > if r == 2 { 85 } else { 45 } && self.scenario != 4 {
                    let _ = self.diplomacy(f, o, 1);
                } else if r == 1 && (score < 15 || self.scenario == 4) {
                    let _ = self.diplomacy(f, o, 0);
                } else if r == 0 && (score < 10 || self.scenario == 4) {
                    let _ = self.diplomacy(f, o, 2);
                }
                if k.wood < 8 {
                    let _ = self.trade(f, o, 0);
                }
                if k.ore < 5 {
                    let _ = self.trade(f, o, 1);
                }
                if k.gold < 30 && k.wood > 30 {
                    let _ = self.exchange(o, f, 0, 5);
                }
                if k.gold < 30 && k.ore > 30 {
                    let _ = self.exchange(o, f, 1, 5);
                }
                if k.tech & 8 != 0
                    && r != 1
                    && (k.wood < 20
                        || ((self.scenario == 2 || self.scenario == 4 || k.house == 2)
                            && k.traded < 120))
                {
                    let _ = self.contract(f, o, 1);
                }
            }
        }
        let city_count = self.count_cities(f);
        let unit_count = self.count_units(f);
        for i in 0..CITIES {
            let c = self.cities[i];
            if c.owner != f
                || (c.progress > 0
                    && !(project_unit(c.project).is_some()
                        && unit_count >= 24
                        && c.progress >= COST[c.project as usize]))
            {
                continue;
            }
            let has_settler = self.units.iter().any(|u| u.owner == f && u.kind == 3);
            let mut choice = 1u8;
            let mut best = i32::MIN;
            let war = (0..4).any(|o| self.relations[f as usize][o] == 1);
            for p in 0..PROJECTS.len() as u8 {
                if !self.project_available(f, c, p)
                    || (unit_count >= 24 && project_unit(p).is_some())
                {
                    continue;
                }
                let score = match p {
                    3 if !has_settler && city_count < 7 && unit_count < 18 => 100,
                    3 => -100,
                    4 => 85,
                    5 => 65,
                    10 => 55,
                    11 => 55,
                    12 => 45,
                    13 => 60,
                    14 => {
                        if war {
                            80
                        } else {
                            35
                        }
                    }
                    15 => 68,
                    0 => {
                        if unit_count < 3 {
                            55
                        } else {
                            3
                        }
                    }
                    1 => {
                        if war {
                            45
                        } else {
                            22
                        }
                    }
                    2 => {
                        if war {
                            55
                        } else {
                            23
                        }
                    }
                    6 => {
                        if war {
                            65
                        } else {
                            24
                        }
                    }
                    7 => {
                        if war {
                            62
                        } else {
                            24
                        }
                    }
                    8 => {
                        if war {
                            70
                        } else {
                            23
                        }
                    }
                    9 => {
                        if k.house == 2 && unit_count < 15 {
                            55
                        } else {
                            10
                        }
                    }
                    _ => 0,
                } + if k.house == 1 && (p == 4 || p == 13) {
                    10
                } else if k.house == 2 && (p == 5 || p == 11 || p == 9) {
                    10
                } else if k.house == 3 && (p == 6 || p == 8) {
                    12
                } else {
                    0
                };
                let score = score
                    + (hash(self.seed ^ self.turn as u64 ^ ((i as u64) << 16) ^ p as u64) % 7)
                        as i32;
                if score > best {
                    best = score;
                    choice = p
                }
            }
            if best != i32::MIN {
                let _ = self.project(f, i, choice);
            }
        }
        let supply = self.supply_map(f);
        let supply_range = self.supply_range(f);
        for i in 0..UNITS {
            if self.units[i].owner != f {
                continue;
            }
            for _ in 0..4 {
                let u = self.units[i];
                if u.owner != f || u.moves == 0 {
                    break;
                }
                if u.kind == 3 && self.found(f, i).is_ok() {
                    break;
                }
                let mut best = None;
                let mut score = i32::MIN;
                if !civilian(u.kind) {
                    for j in 0..UNITS {
                        let v = self.units[j];
                        if v.owner == NONE
                            || v.owner == f
                            || self.relations[f as usize][v.owner as usize] != 1
                            || !self.visible(f, v.pos)
                        {
                            continue;
                        }
                        if dist(u.pos, v.pos) <= unit_range(u.kind) {
                            let s = 100 - v.hp as i32;
                            if s > score {
                                score = s;
                                best = Some((v.pos, true));
                            }
                        }
                    }
                    for c in &self.cities {
                        if c.owner != NONE
                            && c.owner != f
                            && self.relations[f as usize][c.owner as usize] == 1
                            && dist(u.pos, c.pos) <= unit_range(u.kind)
                            && self.unit_at(c.pos).is_none()
                        {
                            let s = 110 - c.hp as i32;
                            if s > score {
                                score = s;
                                best = Some((c.pos, true));
                            }
                        }
                    }
                }
                if let Some((p, true)) = best {
                    let _ = self.attack(f, i, p);
                    break;
                }
                let mut target = None;
                let mut ts = i32::MIN;
                if u.kind == 3 {
                    for p in 0..CELLS as u16 {
                        if !passable(self.map[p as usize])
                            || self.map[p as usize].seen & (1 << f) == 0
                            || self
                                .cities
                                .iter()
                                .any(|c| c.owner != NONE && dist(c.pos, p) < 4)
                            || self.unit_at(p).is_some()
                        {
                            continue;
                        }
                        let s = 20 - dist(u.pos, p) as i32 * 2
                            + if self.map[p as usize].resource != 0 {
                                4
                            } else {
                                0
                            };
                        if s > ts {
                            ts = s;
                            target = Some(p);
                        }
                    }
                } else if u.kind == 7 {
                    target = self
                        .cities
                        .iter()
                        .filter(|c| c.owner == f)
                        .min_by_key(|c| dist(c.pos, u.pos))
                        .map(|c| c.pos);
                } else {
                    for c in &self.cities {
                        if c.owner != NONE
                            && c.owner != f
                            && self.relations[f as usize][c.owner as usize] == 1
                            && self.map[c.pos as usize].seen & (1 << f) != 0
                        {
                            let s = 100 - dist(u.pos, c.pos) as i32;
                            if s > ts {
                                ts = s;
                                target = Some(c.pos);
                            }
                        }
                    }
                }
                let retreat = !civilian(u.kind)
                    && u.kind != 0
                    && supply[u.pos as usize] > supply_range
                    && u.hp <= HP[u.kind as usize] / 2;
                if retreat {
                    target = self
                        .cities
                        .iter()
                        .filter(|c| c.owner == f)
                        .min_by_key(|c| dist(c.pos, u.pos))
                        .map(|c| c.pos);
                }
                if u.kind == 7 && target == Some(u.pos) {
                    break;
                }
                for d in 0..4 {
                    if let Some(p) = neighbor(u.pos, d) {
                        let t = self.map[p as usize];
                        if !passable(t)
                            || self.unit_at(p).is_some()
                            || self.city_at(p).map_or(false, |j| self.cities[j].owner != f)
                            || (t.terrain == 3 && u.kind != 0 && u.moves < 2)
                        {
                            continue;
                        }
                        let explore = if t.seen & (1 << f) == 0 { 12 } else { 0 };
                        let jitter = (hash(
                            self.seed ^ ((self.turn as u64) << 32) ^ ((i as u64) << 16) ^ p as u64,
                        ) % 7) as i32;
                        let s = explore
                            + jitter
                            + if retreat && supply[p as usize] <= supply_range {
                                25
                            } else {
                                0
                            }
                            + target
                                .map_or(0, |q| (dist(u.pos, q) as i32 - dist(p, q) as i32) * 15);
                        if s > score {
                            score = s;
                            best = Some((p, false));
                        }
                    }
                }
                if let Some((p, false)) = best {
                    if self.move_unit(f, i, p).is_err() {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
    }
    pub fn end_turn(&mut self) {
        self.end_turn_with(&mut || {});
    }
    /// `between` is called now and then, for what cannot wait until all have moved.
    pub fn end_turn_with(&mut self, between: &mut dyn FnMut()) {
        for f in 0..4u8 {
            if f != 0 || self.observer {
                self.ai(f);
                between();
            }
        }
        for f in 0..4u8 {
            self.economy(f);
            between();
        }
        self.run_contracts();
        self.world_event();
        self.political_tick();
        for f in 0..4u8 {
            let d = self.supply_map(f);
            between();
            for i in 0..UNITS {
                let u = self.units[i];
                if u.owner != f {
                    continue;
                }
                let supplied = self.supplied(u, &d);
                let city = self.cities.iter().find(|c| c.owner == f && c.pos == u.pos);
                if supplied {
                    self.units[i].moves = MOV[u.kind as usize];
                    if let Some(c) = city {
                        self.units[i].hp = (u.hp + 2 + if c.buildings & 16 != 0 { 3 } else { 0 })
                            .min(HP[u.kind as usize]);
                    }
                    if u.kind == 7 {
                        self.kingdoms[f as usize].gold =
                            self.kingdoms[f as usize].gold.saturating_add(3);
                    }
                } else {
                    self.units[i].moves = MOV[u.kind as usize].saturating_sub(1).max(1);
                    // Civilians/scouts forage; armies suffer attrition beyond the network.
                    if !civilian(u.kind) && u.kind != 0 {
                        self.units[i].hp = u.hp.saturating_sub(1);
                        if self.units[i].hp == 0 {
                            self.units[i] = Unit::EMPTY;
                        }
                    }
                }
            }
        }
        self.turn = self.turn.saturating_add(1);
        self.market_used = [[0; 4]; 4];
        self.reveal_all();
        if self.victor == NONE {
            if let Some((f, v)) = self.victory_candidate() {
                self.victor = f;
                self.victory = v;
                self.victory_turn = self.turn;
            }
        }
    }
    pub fn winner(&self) -> Option<(u8, u8)> {
        if self.victor != NONE {
            Some((self.victor, self.victory))
        } else {
            self.victory_candidate()
        }
    }
    pub fn validate(&self) -> bool {
        if !self.politics.valid() {
            return false;
        }
        if self.turn == 0 || self.event_head >= EVENTS as u8 || self.event_count > EVENTS as u8 {
            return false;
        }
        for t in &self.map {
            if t.terrain > 4 || t.resource > 3 || t.seen > 15 {
                return false;
            }
        }
        for (i, u) in self.units.iter().enumerate() {
            if u.owner == NONE {
                if *u != Unit::EMPTY {
                    return false;
                }
                continue;
            }
            if u.owner >= 4
                || u.kind as usize >= KINDS.len()
                || u.pos as usize >= CELLS
                || u.hp == 0
                || u.hp > HP[u.kind as usize]
                || u.moves > MOV[u.kind as usize]
                || !passable(self.map[u.pos as usize])
                || self.units[..i]
                    .iter()
                    .any(|v| v.owner != NONE && v.pos == u.pos)
            {
                return false;
            }
        }
        for (i, c) in self.cities.iter().enumerate() {
            if c.owner == NONE {
                if *c != City::EMPTY {
                    return false;
                }
                continue;
            }
            if c.owner >= 4
                || c.pos as usize >= CELLS
                || c.pop == 0
                || c.pop > 12
                || c.project as usize >= PROJECTS.len()
                || c.progress > COST[c.project as usize]
                || c.hp == 0
                || c.hp > 20
                || !passable(self.map[c.pos as usize])
                || self.cities[..i]
                    .iter()
                    .any(|d| d.owner != NONE && d.pos == c.pos)
            {
                return false;
            }
        }
        for (i, k) in self.kingdoms.iter().enumerate() {
            if k.tech > FULL_TECH
                || k.house >= 4
                || k.aggression > 100
                || (k.research != NONE && k.research as usize >= TECHS.len())
            {
                return false;
            }
            for j in 0..4 {
                if self.relations[i][j] > 2
                    || self.relations[i][j] != self.relations[j][i]
                    || (i == j && self.relations[i][j] != 0)
                {
                    return false;
                }
            }
        }
        if self.scenario > 5
            || (self.victor == NONE && (self.victory != NONE || self.victory_turn != 0))
            || (self.victor != NONE
                && (self.victor >= 4
                    || self.victory >= 5
                    || self.victory_turn == 0
                    || self.victory_turn > self.turn))
        {
            return false;
        }
        let mut houses = 0u8;
        for k in self.kingdoms {
            if houses & (1 << k.house) != 0 {
                return false;
            }
            houses |= 1 << k.house;
        }
        for i in 0..4 {
            for j in 0..4 {
                if self.contracts[i][j] > 2
                    || self.market_used[i][j] > 4
                    || self.market_used[i][j] != self.market_used[j][i]
                    || (i == j && (self.contracts[i][j] != 0 || self.market_used[i][j] != 0))
                {
                    return false;
                }
            }
        }
        for e in &self.events {
            if e.code > 22
                || e.a >= 4
                || e.pos as usize >= CELLS
                || e.turn > self.turn
                || (matches!(e.code, 3 | 4 | 5 | 15) && e.b >= 4)
                || (e.code == 2 && e.b as usize >= PROJECTS.len())
                || (e.code == 6 && e.b as usize >= TECHS.len())
                || (e.code == 5 && e.pos > 2)
                || (e.code == 16 && e.b > 3)
                || (matches!(e.code, 20 | 21 | 22) && !(1..=4).contains(&e.b))
            {
                return false;
            }
        }
        true
    }
}
