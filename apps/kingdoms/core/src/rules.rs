//! Compact, data-driven strategy rules. IDs 0..5 retain the legacy project/tech ordering.
use crate::*;
pub const KINDS: [&str; 8] = [
    "Scout", "Guard", "Archer", "Settler", "Cavalry", "Pikeman", "Siege", "Caravan",
];
pub const PROJECTS: [&str; 16] = [
    "Scout",
    "Guard",
    "Archer",
    "Settler",
    "Farm",
    "Market",
    "Cavalry",
    "Pikeman",
    "Siege",
    "Caravan",
    "Depot",
    "Bank",
    "Infirmary",
    "Granary",
    "Fortress",
    "Academy",
];
pub const TECHS: [&str; 18] = [
    "Farming",
    "Masonry",
    "Archery",
    "Trade",
    "Engineering",
    "Scholarship",
    "Horsemanship",
    "Metallurgy",
    "Logistics",
    "Currency",
    "Medicine",
    "Cartography",
    "Irrigation",
    "Fortification",
    "Machinery",
    "Guilds",
    "Universities",
    "Statecraft",
];
pub const COST: [u16; 16] = [
    18, 24, 32, 42, 28, 36, 46, 38, 58, 34, 44, 52, 48, 40, 56, 72,
];
pub const TCOST: [u16; 18] = [
    24, 30, 36, 42, 65, 80, 48, 52, 56, 60, 65, 58, 66, 76, 92, 82, 110, 125,
];
pub const REQ: [u32; 18] = [
    0,
    0,
    2,
    1,
    6,
    9,
    1,
    2,
    9,
    8,
    1,
    8,
    1 | (1 << 10),
    2 | (1 << 7),
    16 | (1 << 7),
    8 | (1 << 9),
    32 | (1 << 10),
    32 | (1 << 15),
];
pub const PROJECT_REQ: [u32; 16] = [
    0,
    0,
    4,
    0,
    1,
    8,
    1 << 6,
    1 << 7,
    1 << 14,
    1 << 15,
    1 << 8,
    1 << 9,
    1 << 10,
    1 << 12,
    1 << 13,
    1 << 16,
];
pub const HP: [u8; 8] = [8, 14, 10, 6, 16, 15, 12, 9];
pub const MOV: [u8; 8] = [3, 2, 2, 2, 4, 2, 2, 3];
pub const ATT: [u8; 8] = [3, 5, 4, 0, 7, 5, 5, 0];
pub const FULL_TECH: u32 = (1 << 18) - 1;
pub const HOUSE_TRAITS: [&str; 4] = [
    "Iron discipline",
    "Green abundance",
    "Merchant league",
    "Ashen cavalry",
];
pub const HOUSE_DESCRIPTIONS: [&str; 4] = [
    "Production +1; guard/pike attack +1",
    "Food +2; timber +1 per city",
    "Gold +2; cheaper imports; longer supply",
    "Ore +1; cavalry/siege attack +2",
];
pub const SCENARIOS: [&str; 6] = [
    "Open campaign",
    "Conquest",
    "Prosperity",
    "Knowledge",
    "Concord",
    "120-turn race",
];
pub const VICTORIES: [&str; 5] = ["Domination", "Prosperity", "Knowledge", "Concord", "Score"];
pub const EVENT_NAMES: [&str; 8] = [
    "Bountiful harvest",
    "Drought",
    "Merchant fair",
    "Ore discovery",
    "Scribes visit",
    "Plague",
    "Storm damage",
    "Timber windfall",
];
pub const fn project_unit(p: u8) -> Option<u8> {
    match p {
        0..=3 => Some(p),
        6..=9 => Some(p - 2),
        _ => None,
    }
}
pub const fn building_bit(p: u8) -> u8 {
    match p {
        4..=5 => 1 << (p - 4),
        10..=15 => 1 << (p - 8),
        _ => 0,
    }
}
pub const fn unit_range(k: u8) -> u16 {
    if k == 2 || k == 6 {
        2
    } else {
        1
    }
}
pub const fn civilian(k: u8) -> bool {
    k == 3 || k == 7
}
impl Game {
    pub fn faction_name(&self, f: u8) -> &'static str {
        NAMES[self.kingdoms[f as usize].house as usize]
    }
    pub fn project_available(&self, f: u8, c: City, p: u8) -> bool {
        (p as usize) < PROJECTS.len()
            && f < 4
            && c.owner == f
            && self.kingdoms[f as usize].tech & PROJECT_REQ[p as usize] == PROJECT_REQ[p as usize]
            && c.buildings & building_bit(p) == 0
    }
    pub fn research_available(&self, f: u8, t: u8) -> bool {
        f < 4
            && (t as usize) < TECHS.len()
            && self.kingdoms[f as usize].tech & (1 << t) == 0
            && self.kingdoms[f as usize].tech & REQ[t as usize] == REQ[t as usize]
    }
    pub fn supply_range(&self, f: u8) -> u8 {
        let k = self.kingdoms[f as usize];
        6 + if k.tech & (1 << 8) != 0 { 3 } else { 0 }
            + if k.tech & (1 << 11) != 0 { 2 } else { 0 }
            + if self
                .cities
                .iter()
                .any(|c| c.owner == f && c.buildings & 4 != 0)
            {
                2
            } else {
                0
            }
            + if k.house == 2 { 2 } else { 0 }
    }
    // Bounded multi-source BFS. Enemy units and cities block transit; civilians
    // have extra foraging range. The scratch is fixed, not saved or heap allocated.
    pub fn supply_map(&self, f: u8) -> [u8; CELLS] {
        let mut d = [255u8; CELLS];
        if f >= 4 {
            return d;
        }
        let mut queue = [0u16; CELLS];
        let (mut head, mut tail) = (0, 0);
        for c in &self.cities {
            if c.owner != NONE && c.owner != f && self.relations[f as usize][c.owner as usize] == 1
            {
                d[c.pos as usize] = 254
            }
            if c.owner == f {
                d[c.pos as usize] = 0;
                queue[tail] = c.pos;
                tail += 1
            }
        }
        for u in &self.units {
            if u.owner != NONE && u.owner != f && self.relations[f as usize][u.owner as usize] == 1
            {
                d[u.pos as usize] = 254
            }
        }
        let max = self.supply_range(f) + 4;
        while head < tail {
            let p = queue[head];
            head += 1;
            let z = d[p as usize];
            if z >= max {
                continue;
            }
            for k in 0..4 {
                if let Some(q) = neighbor(p, k) {
                    if d[q as usize] == 255 && passable(self.map[q as usize]) {
                        d[q as usize] = z + 1;
                        queue[tail] = q;
                        tail += 1;
                    }
                }
            }
        }
        d
    }
    pub fn supplied(&self, u: Unit, d: &[u8; CELLS]) -> bool {
        let extra = if u.kind == 0 || civilian(u.kind) {
            4
        } else {
            0
        };
        d[u.pos as usize] <= self.supply_range(u.owner) + extra
    }
    // Route BFS uses actual passable terrain and wartime blockers, irrespective
    // of decorative road splines. No merchant may trade through a closed route.
    pub fn commercial_distance(&self, f: u8, o: u8) -> Option<u8> {
        if f >= 4 || o >= 4 || f == o || self.relations[f as usize][o as usize] == 1 {
            return None;
        }
        let mut d = [255u8; CELLS];
        let mut q = [0u16; CELLS];
        let (mut h, mut n) = (0, 0);
        for c in &self.cities {
            if c.owner == f {
                d[c.pos as usize] = 0;
                q[n] = c.pos;
                n += 1;
            } else if c.owner == o {
                d[c.pos as usize] = 253;
            } else if c.owner != NONE && self.relations[f as usize][c.owner as usize] == 1 {
                d[c.pos as usize] = 254
            }
        }
        for u in &self.units {
            if u.owner != NONE && self.relations[f as usize][u.owner as usize] == 1 {
                d[u.pos as usize] = 254
            }
        }
        while h < n {
            let p = q[h];
            h += 1;
            let len = d[p as usize];
            if len >= 100 {
                continue;
            }
            for k in 0..4 {
                if let Some(v) = neighbor(p, k) {
                    if d[v as usize] == 253 {
                        return Some(len + 1);
                    }
                    if d[v as usize] == 255 && passable(self.map[v as usize]) {
                        d[v as usize] = len + 1;
                        q[n] = v;
                        n += 1;
                    }
                }
            }
        }
        None
    }
    // Quote credits a real seller balance. Saturation is rejected (not free goods).
    // amount is bounded to fixed lot sizes; a scarce seller commands a higher price.
    pub fn quote(&self, buyer: u8, seller: u8, kind: u8, amount: u8) -> Option<u16> {
        if buyer >= 4
            || seller >= 4
            || buyer == seller
            || kind > 1
            || ![5, 10, 20].contains(&amount)
            || !self.alive(buyer)
            || !self.alive(seller)
            || self.relations[buyer as usize][seller as usize] == 1
        {
            return None;
        }
        let k = self.kingdoms[seller as usize];
        let stock = if kind == 0 { k.wood } else { k.ore };
        let base = if stock >= 40 {
            6
        } else if stock >= 15 {
            8
        } else {
            10
        };
        let discount = if self.relations[buyer as usize][seller as usize] == 2 {
            2
        } else {
            0
        } + if self.kingdoms[buyer as usize].house == 2 {
            1
        } else {
            0
        };
        Some((base - discount).max(3) * (amount as u16 / 5))
    }
    pub fn exchange(&mut self, buyer: u8, seller: u8, kind: u8, amount: u8) -> Result<u16> {
        let price = self
            .quote(buyer, seller, kind, amount)
            .ok_or(Error::Invalid)?;
        let lots = amount / 5;
        if self.market_used[buyer as usize][seller as usize].saturating_add(lots) > 4 {
            return Err(Error::Limit);
        }
        if self.commercial_distance(buyer, seller).is_none() {
            return Err(Error::NoTarget);
        }
        let a = self.kingdoms[buyer as usize];
        let b = self.kingdoms[seller as usize];
        let n = amount as u16;
        let (have, stock) = if kind == 0 {
            (a.wood, b.wood)
        } else {
            (a.ore, b.ore)
        };
        if a.gold < price || stock < n || have > u16::MAX - n || b.gold > u16::MAX - price {
            return Err(Error::Poor);
        }
        self.kingdoms[buyer as usize].gold -= price;
        self.kingdoms[seller as usize].gold += price;
        if kind == 0 {
            self.kingdoms[buyer as usize].wood += n;
            self.kingdoms[seller as usize].wood -= n;
        } else {
            self.kingdoms[buyer as usize].ore += n;
            self.kingdoms[seller as usize].ore -= n;
        }
        self.market_used[buyer as usize][seller as usize] += lots;
        self.market_used[seller as usize][buyer as usize] += lots;
        for f in [buyer, seller] {
            let k = &mut self.kingdoms[f as usize];
            k.traded = k.traded.saturating_add(n)
        }
        self.remember(buyer, seller, lots as i8);
        self.remember(seller, buyer, lots as i8);
        Ok(price)
    }
    // A standing contract per ordered pair; every fifth turn execute one 5-unit lot.
    // 0=off, 1=timber, 2=ore. Interrupted contracts remain configured.
    pub fn contract(&mut self, buyer: u8, seller: u8, kind: u8) -> Result<()> {
        if buyer >= 4 || seller >= 4 || buyer == seller || kind > 2 {
            return Err(Error::Invalid);
        }
        if kind != 0
            && (self.kingdoms[buyer as usize].tech & 8 == 0
                || self.commercial_distance(buyer, seller).is_none())
        {
            return Err(Error::Locked);
        }
        self.contracts[buyer as usize][seller as usize] = kind;
        Ok(())
    }
    pub(super) fn run_contracts(&mut self) {
        if self.turn % 5 != 0 {
            return;
        }
        for b in 0..4 {
            for s in 0..4 {
                let k = self.contracts[b][s];
                if k > 0 && self.exchange(b as u8, s as u8, k - 1, 5).is_ok() {
                    self.log(15, b as u8, s as u8, k as u16)
                }
            }
        }
    }
    pub(super) fn world_event(&mut self) {
        if self.turn < 8 || self.turn % 7 != 0 {
            return;
        }
        let roll = hash(self.seed ^ ((self.turn as u64) << 21) ^ 0x7ea3f0);
        let f = (roll % 4) as u8;
        if !self.alive(f) {
            return;
        }
        let e = ((roll >> 8) % 8) as u8;
        let k = &mut self.kingdoms[f as usize];
        match e {
            0 => {
                for c in &mut self.cities {
                    if c.owner == f {
                        c.food = c.food.saturating_add(10)
                    }
                }
            }
            1 => {
                for c in &mut self.cities {
                    if c.owner == f {
                        c.food = c.food.saturating_sub(12)
                    }
                }
            }
            2 => k.gold = k.gold.saturating_add(24),
            3 => k.ore = k.ore.saturating_add(12),
            4 => k.science = k.science.saturating_add(16),
            5 => {
                for c in &mut self.cities {
                    if c.owner == f {
                        c.pop = c.pop.saturating_sub(1).max(1)
                    }
                }
            }
            6 => {
                for c in &mut self.cities {
                    if c.owner == f {
                        c.hp = c.hp.saturating_sub(4).max(1);
                        c.progress = c.progress.saturating_sub(8)
                    }
                }
            }
            _ => k.wood = k.wood.saturating_add(15),
        }
        self.log(7 + e, f, 0, 0)
    }
    pub fn score(&self, f: u8) -> u32 {
        let k = self.kingdoms[f as usize];
        self.count_cities(f) as u32 * 100
            + self.count_units(f) as u32 * 5
            + k.tech.count_ones() * 16
            + k.gold.min(1000) as u32 / 5
            + k.traded.min(500) as u32 / 5
            + self
                .cities
                .iter()
                .filter(|c| c.owner == f)
                .map(|c| c.pop as u32 * 4 + c.buildings.count_ones() * 12)
                .sum::<u32>()
    }
    pub fn victory_candidate(&self) -> Option<(u8, u8)> {
        let allowed = |v: u8| self.scenario == 0 || self.scenario == v + 1;
        if self.scenario == 5 && self.turn >= 120 {
            let mut best = None;
            let mut points = 0;
            for f in 0..4u8 {
                if self.alive(f) && (best.is_none() || self.score(f) > points) {
                    best = Some(f);
                    points = self.score(f)
                }
            }
            return best.map(|f| (f, 4));
        }
        for f in 0..4u8 {
            if !self.alive(f) {
                continue;
            }
            let k = self.kingdoms[f as usize];
            let cities = self.count_cities(f);
            if (allowed(0) || self.scenario != 5)
                && (0..4u8).filter(|&o| self.alive(o)).count() == 1
            {
                return Some((f, 0));
            }
            if allowed(1)
                && cities >= 5
                && k.gold >= 700
                && k.traded >= 80
                && k.tech & (1 << 9) != 0
            {
                return Some((f, 1));
            }
            if allowed(2)
                && k.tech == FULL_TECH
                && self
                    .cities
                    .iter()
                    .filter(|c| c.owner == f && c.buildings & 128 != 0)
                    .count()
                    >= 2
            {
                return Some((f, 2));
            }
            if allowed(3)
                && cities >= 3
                && k.tech & (1 << 17) != 0
                && k.traded >= 100
                && (0..4u8)
                    .filter(|&o| {
                        o != f && self.alive(o) && self.relations[f as usize][o as usize] == 2
                    })
                    .count()
                    == 3
            {
                return Some((f, 3));
            }
        }
        None
    }
}
