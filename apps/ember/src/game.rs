//! One descent: the hero, the monsters, the loot and the ember. Goes in steps of `TICK` ms and knows nothing of the screen.
//!
//! Places are Q16, one cell of the map = 1.
use crate::item::{Affix, Item, BAG, SLOTS};
use crate::map::{at, xz, Map, Rng, Style, CELLS, FAR};
use sc_3d::{isqrt, Trig};

pub const TICK: i32 = 25;
pub const ONE: i32 = 65536;
pub const EMBER: i32 = 1000;
/// The heart of the night lies here; below it the stairs go on.
pub const LAST: i32 = 12;
/// Every so many floors somebody guards the way.
pub const GUARD: i32 = 4;

pub const WARRIOR: u8 = 0;
pub const MAGE: u8 = 1;

/// Gifts at a new level, and what legendary things can do. Four of each kind; three of one kind wake the kind itself.
pub mod power {
    pub const BRAND: u8 = 0;
    pub const PYRE: u8 = 1;
    pub const BELLOWS: u8 = 2;
    pub const WICK: u8 = 3;
    pub const RIME: u8 = 4;
    pub const SHATTER: u8 = 5;
    pub const ICE_SKIN: u8 = 6;
    pub const COLD_HEART: u8 = 7;
    pub const LEECH: u8 = 8;
    pub const RAGE: u8 = 9;
    pub const SPIKES: u8 = 10;
    pub const PHOENIX: u8 = 11;
    pub const CHAIN: u8 = 12;
    pub const WIND: u8 = 13;
    pub const TWICE: u8 = 14;
    pub const STATIC: u8 = 15;
    pub const MAGNET: u8 = 16;
    pub const MIDAS: u8 = 17;
    pub const SCENT: u8 = 18;
    pub const FLASK: u8 = 19;
    /// Warrior.
    pub const REACH: u8 = 20;
    pub const CYCLONE: u8 = 21;
    /// Mage.
    pub const SPLIT: u8 = 22;
    pub const PIERCE: u8 = 23;
}
use power::*;
pub const POWERS: usize = 24;
pub const FIRE: u32 = 0;
pub const FROST: u32 = 1;
pub const BLOOD: u32 = 2;
pub const STORM: u32 = 3;
pub const GREED: u32 = 4;
/// These have to be bought at home first.
pub const LOCKED: u32 = 1 << PYRE | 1 << SHATTER | 1 << PHOENIX | 1 << TWICE | 1 << STATIC | 1 << MIDAS | 1 << CYCLONE | 1 << PIERCE;

/// What waits behind a gate.
pub mod omen {
    pub const CALM: u8 = 0;
    pub const SWARM: u8 = 1;
    pub const GLOOM: u8 = 2;
    pub const FRENZY: u8 = 3;
    pub const GIANTS: u8 = 4;
    pub const DROUGHT: u8 = 5;
    pub const HOARD: u8 = 6;
    pub const HUNT: u8 = 7;
    pub const TRAPS: u8 = 8;
    pub const MIMICS: u8 = 9;
    pub const COUNT: i32 = 10;
}

pub mod mob {
    pub const SLIME: u8 = 0;
    pub const BONES: u8 = 1;
    pub const BAT: u8 = 2;
    pub const ARCHER: u8 = 3;
    pub const GHOST: u8 = 4;
    pub const BRUTE: u8 = 5;
    pub const BOMBER: u8 = 6;
    pub const SHAMAN: u8 = 7;
    pub const MIMIC: u8 = 8;
    /// Comes when the ember is out, and cannot be killed.
    pub const SHADE: u8 = 9;
    pub const KING: u8 = 10;
    pub const MOTHER: u8 = 11;
    pub const EYE: u8 = 12;
}
pub struct Kind {
    pub hp: i32,
    pub hit: i32,
    /// Cells in 10 s.
    pub speed: i32,
    pub xp: i32,
    /// Q16
    pub size: i32,
    pub from: i32,
    pub often: i32,
    /// ms between the raised arm and the blow
    pub windup: i32,
}
const fn kind(hp: i32, hit: i32, speed: i32, xp: i32, size: i32, from: i32, often: i32, windup: i32) -> Kind {
    Kind { hp, hit, speed, xp, size: size * ONE / 100, from, often, windup }
}
pub const KINDS: [Kind; 13] = [
    kind(18, 6, 15, 4, 30, 1, 10, 350),
    kind(24, 8, 20, 5, 28, 1, 10, 400),
    kind(10, 5, 34, 4, 22, 1, 7, 200),
    kind(16, 7, 18, 6, 26, 2, 7, 550),
    kind(22, 9, 17, 7, 28, 3, 5, 400),
    kind(60, 18, 15, 13, 42, 4, 4, 800),
    kind(14, 22, 29, 7, 26, 3, 5, 650),
    kind(30, 7, 15, 12, 28, 5, 3, 700),
    kind(55, 14, 24, 16, 36, 99, 0, 300),
    kind(9999, 14, 23, 0, 34, 99, 0, 300),
    kind(330, 16, 19, 90, 55, 99, 0, 600),
    kind(420, 15, 16, 110, 70, 99, 0, 500),
    kind(560, 14, 13, 150, 55, 99, 0, 700),
];

pub mod elite {
    pub const FAST: u8 = 1;
    pub const TOUGH: u8 = 2;
    pub const FIERY: u8 = 3;
    pub const VAMPIRE: u8 = 4;
    pub const SPLIT: u8 = 5;
    pub const FROSTY: u8 = 6;
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Act {
    #[default]
    Sleep,
    Walk,
    /// The arm is raised.
    Raise,
    /// A brute runs.
    Charge,
    Rest,
}

#[derive(Clone, Copy, Default)]
pub struct Mob {
    pub kind: u8,
    pub elite: u8,
    pub small: bool,
    pub id: u16,
    pub hp: i32,
    pub max: i32,
    pub hit: i32,
    pub x: i32,
    pub z: i32,
    pub dir: i32,
    pub act: Act,
    pub t: i32,
    pub cool: i32,
    pub slow: i32,
    pub ice: i32,
    pub burn: i32,
    burnt: i32,
    pub flash: i32,
    pub push: (i32, i32),
    pub age: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Shot {
    pub x: i32,
    pub z: i32,
    pub v: (i32, i32),
    pub life: i32,
    pub hit: i32,
    pub ours: bool,
    pierce: bool,
    last: u16,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Gold(i32),
    Ember(i32),
    Potion,
    Item(Item),
}
#[derive(Clone, Copy)]
pub struct Drop {
    pub x: i32,
    pub z: i32,
    pub what: What,
    /// It flies out of the monster first, and cannot be taken yet.
    pub age: i32,
    from: (i32, i32),
}
impl Drop {
    /// Where it is now and how high.
    pub fn place(&self) -> [i32; 3] {
        let t = self.age.min(300);
        let mix = |a: i32, b: i32| a + ((b - a) as i64 * t as i64 / 300) as i32;
        [mix(self.from.0, self.x), (t * (300 - t) * 2), mix(self.from.1, self.z)]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Thing {
    Chest { mimic: bool, open: bool },
    Brazier { lit: bool },
    Urn,
    Spikes,
    Gate,
}
#[derive(Clone, Copy)]
pub struct Prop {
    pub cell: u16,
    pub what: Thing,
    pub gone: bool,
}

/// A spark of something, only to be seen.
#[derive(Clone, Copy)]
pub struct Spark {
    pub p: [i32; 3],
    pub v: [i32; 3],
    pub life: i32,
    pub color: u8,
}
#[derive(Clone, Copy)]
pub struct Number {
    pub p: [i32; 3],
    pub n: i32,
    pub age: i32,
    /// 0 a blow, 1 a hard one, 2 the hero is hurt, 3 healed, 4 gold
    pub color: u8,
}

pub struct List<T, const M: usize> {
    a: [Option<T>; M],
    n: usize,
}
impl<T: Copy, const M: usize> List<T, M> {
    pub fn push(&mut self, t: T) -> bool {
        let room = self.n < M;
        if room {
            self.a[self.n] = Some(t);
            self.n += 1;
        }
        room
    }
    pub fn clear(&mut self) {
        self.n = 0;
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.a[..self.n].iter().flatten()
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.a[..self.n].iter_mut().flatten()
    }
    pub fn keep(&mut self, mut f: impl FnMut(&mut T) -> bool) {
        let mut to = 0;
        for i in 0..self.n {
            if let Some(mut t) = self.a[i] {
                if f(&mut t) {
                    self.a[to] = Some(t);
                    to += 1;
                }
            }
        }
        self.n = to;
    }
    fn get(&self, i: usize) -> Option<T> {
        if i < self.n { self.a[i] } else { None }
    }
}

/// What is heard; bits of `Game::heard`.
pub mod sound {
    pub const SWING: u32 = 1;
    pub const HIT: u32 = 1 << 1;
    pub const KILL: u32 = 1 << 2;
    pub const HURT: u32 = 1 << 3;
    pub const GOLD: u32 = 1 << 4;
    pub const ITEM: u32 = 1 << 5;
    pub const LEGEND: u32 = 1 << 6;
    pub const CHEST: u32 = 1 << 7;
    pub const SKILL: u32 = 1 << 8;
    pub const LIGHT: u32 = 1 << 9;
    pub const LEVEL: u32 = 1 << 10;
    pub const DEATH: u32 = 1 << 11;
    pub const DRINK: u32 = 1 << 12;
    pub const BOSS: u32 = 1 << 13;
    pub const DARK: u32 = 1 << 14;
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Note {
    None,
    Item(Item),
    BagFull,
    Dark,
    Guarded,
    GuardDead,
    Mimic,
    Phoenix,
    Heart,
}

/// What the app has to ask the player.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    Nothing,
    Level,
    Gate,
    Dead,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mode {
    /// With all that was bought at home, and with an heirloom.
    #[default]
    Free,
    /// The same for everybody that day.
    Daily,
    Code,
}

/// All that goes from floor to floor, and into the save.
#[derive(Clone, Copy)]
pub struct Hero {
    pub class: u8,
    pub mode: Mode,
    pub seed: u32,
    pub day: u32,
    pub floor: i32,
    pub omen: u8,
    pub hp: i32,
    pub ember: i32,
    pub gold: i32,
    pub level: i32,
    pub xp: i32,
    pub potions: i32,
    /// Gifts, not those of things.
    pub gifts: u32,
    /// Which powers can turn up at all.
    pub pool: u32,
    pub kills: i32,
    pub vow: i32,
    pub risen: bool,
    pub won: bool,
    /// Levels for which no gift was chosen yet.
    pub due: i32,
    pub seconds: i32,
    pub extra_life: i32,
    pub extra_potions: i32,
    pub worn: [Option<Item>; SLOTS],
    pub bag: [Option<Item>; BAG],
}

impl Hero {
    pub fn new(class: u8, mode: Mode, seed: u32) -> Hero {
        Hero {
            class, mode, seed, day: 0, floor: 1, omen: omen::CALM, hp: 1, ember: EMBER, gold: 0, level: 1, xp: 0, potions: 2, gifts: 0,
            pool: u32::MAX >> (32 - POWERS), kills: 0, vow: 0, risen: false, won: false, due: 0, seconds: 0, extra_life: 0, extra_potions: 0,
            worn: [None; SLOTS], bag: [None; BAG],
        }
    }
    /// Powers this class can have.
    pub fn open_powers(&self) -> u32 {
        self.pool & !(if self.class == WARRIOR { 1 << SPLIT | 1 << PIERCE } else { 1 << REACH | 1 << CYCLONE })
    }
    pub fn powers(&self) -> u32 {
        self.worn.iter().flatten().filter(|i| i.power > 0).fold(self.gifts, |a, i| a | 1 << (i.power - 1))
    }
    pub fn has(&self, p: u8) -> bool {
        self.powers() >> p & 1 != 0
    }
    /// How many of a kind; at three it wakes.
    pub fn of_kind(&self, kind: u32) -> u32 {
        (self.powers() >> (kind * 4) & 15).count_ones()
    }
    pub fn awake(&self, kind: u32) -> bool {
        self.of_kind(kind) >= 3
    }
    pub fn most_potions(&self) -> i32 {
        3 + self.extra_potions + 2 * self.has(FLASK) as i32
    }
    pub fn next_level(&self) -> i32 {
        30 + 22 * self.level + 3 * self.level * self.level
    }
    pub fn score(&self) -> i32 {
        ((self.floor - 1) * 250 + self.kills * 5 + self.gold + self.won as i32 * 2000) * (10 + self.vow * 2) / 10
    }
    pub fn stats(&self) -> Stats {
        let mut a = [0; crate::item::AFFIXES];
        let (mut weapon, mut armour, mut base) = (3, 0, 9);
        for i in self.worn.iter().flatten() {
            i.affixes().for_each(|(k, v)| a[k] += v);
            if i.slot == 0 { (weapon, base) = (i.main(), i.base % 3) } else { armour += i.main() }
        }
        let get = |x: Affix| a[x as usize];
        let warrior = self.class == WARRIOR;
        // the heavy ones are slow
        let pace = [100, 118, 145, 100][(base as usize).min(3)];
        let mut most = if warrior { 95 } else { 84 };
        most += (self.level - 1) * 8 + get(Affix::Life) + self.extra_life + 25 * self.has(COLD_HEART) as i32;
        let mut hit = (if warrior { 7 } else { 9 } + weapon) * (100 + (self.level - 1) * 7) * [100, 112, 140, 100][(base as usize).min(3)] / 100;
        let mut more = 100 + get(Affix::Damage);
        if self.has(RAGE) {
            more += 70 * (most - self.hp).max(0) / most;
        }
        if self.has(MIDAS) {
            more += (self.gold / 12).min(60);
        }
        hit = hit * more / 100;
        let haste = 100 + get(Affix::Haste) + 25 * self.awake(BLOOD) as i32;
        Stats {
            life: most,
            hit,
            swing: ((if warrior { 420 } else { 400 }) * pace / haste).max(150),
            speed: (if warrior { 33 } else { 34 }) * (100 + get(Affix::Speed).min(40) + 18 * self.has(WIND) as i32) / 100,
            armour: armour * (100 + get(Affix::Armour)) / 100 + get(Affix::Armour) / 2,
            crit: 5 + get(Affix::Crit) + 20 * self.awake(STORM) as i32,
            crit_hit: 160 + get(Affix::CritDamage),
            on_kill: get(Affix::LifeOnKill) + 2 * self.has(LEECH) as i32,
            gold: 100 + get(Affix::Gold) + 25 * self.has(MAGNET) as i32 + 50 * self.awake(GREED) as i32,
            drain: (100 - 30 * self.has(WICK) as i32) * 100 / (100 + get(Affix::Thrift)),
            skill: 100 + get(Affix::Skill),
            burn: if self.has(BRAND) { 100 } else { get(Affix::Burn) },
            cold: if self.has(RIME) { 100 } else { get(Affix::Cold) },
            shock: if self.has(CHAIN) { 100 } else { get(Affix::Shock) },
            thorns: get(Affix::Thorns) + (6 + self.level * 2) * self.has(SPIKES) as i32,
            find: get(Affix::Find),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub life: i32,
    /// Hundredths.
    pub hit: i32,
    pub swing: i32,
    /// Cells in 10 s.
    pub speed: i32,
    pub armour: i32,
    pub crit: i32,
    pub crit_hit: i32,
    pub on_kill: i32,
    pub gold: i32,
    /// Percent of the usual.
    pub drain: i32,
    pub skill: i32,
    pub burn: i32,
    pub cold: i32,
    pub shock: i32,
    pub thorns: i32,
    pub find: i32,
}

#[derive(Clone, Copy, Default)]
pub struct Input {
    pub x: i32,
    pub z: i32,
    pub hit: bool,
    pub skill: [bool; 2],
    pub drink: bool,
}

pub const SKILL_COST: [i32; 2] = [45, 85];
pub const SKILL_COOL: [i32; 2] = [3000, 6500];

pub struct Game {
    pub hero: Hero,
    pub stats: Stats,
    pub map: Map,
    pub start: usize,
    pub gate: usize,
    pub x: i32,
    pub z: i32,
    pub dir: i32,
    /// ms since the blow began, while it lasts
    pub swing: i32,
    pub swung: i32,
    pub cool: [i32; 2],
    pub dash: i32,
    pub spin: i32,
    pub safe: i32,
    pub chill: i32,
    ice_cool: i32,
    pub step: i32,
    pub mobs: List<Mob, 72>,
    pub shots: List<Shot, 40>,
    pub drops: List<Drop, 72>,
    pub props: List<Prop, 48>,
    pub sparks: List<Spark, 60>,
    pub numbers: List<Number, 14>,
    pub heard: u32,
    pub note: Note,
    pub note_age: i32,
    pub ask: Ask,
    /// The guard of this floor, while it lives: its kind.
    pub boss: Option<u8>,
    /// The gate was looked at and left.
    declined: bool,
    dark: i32,
    drained: i32,
    ids: u16,
    pub time: i32,
    pub shake: i32,
    r: Rng,
    trig: Trig,
}

fn away(ax: i32, az: i32, bx: i32, bz: i32) -> i32 {
    let (dx, dz) = ((ax as i64 - bx as i64) >> 4, (az as i64 - bz as i64) >> 4);
    (isqrt((dx * dx + dz * dz) as u64) as i32) << 4
}
/// Angle of a direction, 4096 = a turn, 0 = +z, a quarter = +x. Right to a degree.
pub fn heading(x: i32, z: i32) -> i32 {
    let (a, b) = (x.unsigned_abs().min(z.unsigned_abs()) as i64, x.unsigned_abs().max(z.unsigned_abs()) as i64);
    if b == 0 {
        return 0;
    }
    let t = a * 1024 / b;
    let oct = (t * (690 - t * 178 / 1024) / 1024) as i32; // atan(t)
    let first = if x.unsigned_abs() <= z.unsigned_abs() { oct } else { 1024 - oct };
    let half = if z >= 0 { first } else { 2048 - first };
    (if x >= 0 { half } else { -half }) & 4095
}
fn turn(from: i32, to: i32) -> i32 {
    ((to - from + 2048) & 4095) - 2048
}
pub fn middle(c: usize) -> (i32, i32) {
    let (x, z) = xz(c);
    (x * ONE + ONE / 2, z * ONE + ONE / 2)
}
const fn cells(tenth: i32) -> i32 {
    // cells in 10 s -> Q16 in a tick
    (tenth as i64 * ONE as i64 * TICK as i64 / 10_000) as i32
}

impl Game {
    pub fn trig(&mut self) {
        self.trig.init();
    }
    pub fn cell(&self) -> usize {
        at(self.x >> 16, self.z >> 16)
    }
    /// How far the ember shines, Q16.
    pub fn light(&self) -> i32 {
        2 * ONE + (self.hero.ember as i64 * (45 * ONE / 10) as i64 / EMBER as i64) as i32
    }
    pub fn style(&self) -> Style {
        [Style::Halls, Style::Caves, Style::Cells][((self.hero.floor - 1) / GUARD % 3) as usize]
    }

    /// Set out for the floor in `hero`.
    pub fn enter(&mut self, hero: Hero) {
        self.hero = hero;
        self.r = Rng::new(hero.seed, hero.floor as u32 * 16 + hero.omen as u32);
        let style = if self.r.chance(25) { [Style::Halls, Style::Caves, Style::Cells][self.r.below(3) as usize] } else { self.style() };
        let mut r = self.r;
        (self.start, self.gate) = self.map.make(&mut r, style);
        self.r = r;
        (self.x, self.z) = middle(self.start);
        (self.swing, self.swung, self.cool, self.dash, self.spin, self.safe, self.chill, self.ice_cool, self.step) = (0, 0, [0; 2], 0, 0, 1500, 0, 0, 0);
        (self.dir, self.heard, self.note, self.note_age, self.ask, self.boss, self.declined, self.dark, self.shake, self.time) = (2048, 0, Note::None, 0, Ask::Nothing, None, false, 0, 0, 0);
        self.mobs.clear();
        self.shots.clear();
        self.drops.clear();
        self.props.clear();
        self.sparks.clear();
        self.numbers.clear();
        self.stats = self.hero.stats();
        if self.hero.floor == 1 && self.hero.level == 1 && self.hero.xp == 0 {
            self.hero.hp = self.stats.life;
        }
        self.furnish();
        self.map.look(self.start, 6);
        self.map.spread(self.start, true);
    }

    /// A free floor cell some steps from the start.
    fn spot(&mut self, least: u16) -> usize {
        for k in 0..4000 {
            let c = self.r.below(CELLS as i32) as usize;
            let far = self.map.from[c];
            if self.map.open[c] != 0 && far != FAR && (far >= least || k > 2000) && c != self.gate && c != self.start && self.props.iter().all(|p| p.cell as usize != c) {
                return c;
            }
        }
        self.start
    }

    fn furnish(&mut self) {
        let (floor, o) = (self.hero.floor, self.hero.omen);
        self.props.push(Prop { cell: self.gate as u16, what: Thing::Gate, gone: false });
        let put = |g: &mut Game, n: i32, least: u16, what: Thing| {
            for _ in 0..n {
                let cell = g.spot(least) as u16;
                g.props.push(Prop { cell, what, gone: false });
            }
        };
        let braziers = if o == omen::GLOOM { 4 } else { 3 };
        put(self, braziers, 9, Thing::Brazier { lit: false });
        let chests = 2 + (o == omen::HOARD) as i32 * 3 + self.r.below(2);
        for _ in 0..chests {
            let odds = if o == omen::MIMICS { 60 } else if floor > 1 { 12 } else { 0 };
            let mimic = self.r.chance(odds);
            put(self, 1, 12, Thing::Chest { mimic, open: false });
        }
        let urns = self.r.range(5, 9);
        put(self, urns, 3, Thing::Urn);
        let spikes = self.r.range(0, 2) + floor / 3 + if o == omen::TRAPS { 12 } else { 0 };
        put(self, spikes.min(18), 4, Thing::Spikes);

        let mut n = (9 + floor * 5 / 4).min(26);
        n = match o { omen::SWARM => n * 16 / 10, omen::GIANTS => n * 6 / 10, omen::CALM => n * 9 / 10, _ => n };
        while n > 0 {
            // they stand about in small bands
            let c = self.spot(8);
            let band = self.r.range(1, 3).min(n);
            for _ in 0..band {
                let k = self.pick();
                let odds = (6 + floor + self.hero.vow) * if o == omen::HUNT { 3 } else { 1 };
                let e = if self.r.chance(odds.min(60)) { self.r.range(1, 6) as u8 } else { 0 };
                let (x, z) = middle(c);
                let (dx, dz) = (self.r.range(-ONE / 4, ONE / 4), self.r.range(-ONE / 4, ONE / 4));
                self.spawn(k, e, x + dx, z + dz, false);
            }
            n -= band;
        }
        if floor % GUARD == 0 {
            let k = mob::KING + (floor / GUARD - 1) as u8 % 3;
            let (x, z) = middle(self.gate);
            self.spawn(k, 0, x, z, false);
            self.boss = Some(k);
        }
    }

    fn pick(&mut self) -> u8 {
        let floor = self.hero.floor;
        let all = |k: &Kind| if k.from <= floor { k.often } else { 0 };
        let mut n = self.r.below(KINDS.iter().map(all).sum());
        for (i, k) in KINDS.iter().enumerate() {
            n -= all(k);
            if n < 0 {
                return i as u8;
            }
        }
        mob::SLIME
    }

    pub fn spawn(&mut self, kind: u8, elite: u8, x: i32, z: i32, small: bool) -> bool {
        let k = &KINDS[kind as usize];
        let f = self.hero.floor - 1;
        let vow = 100 + self.hero.vow * 10;
        let mut hp = k.hp * (100 + f * 30 + f * f * 7) / 100 * vow / 100;
        let mut hit = k.hit * (100 + f * 19 + f * f * 4) / 100 * vow / 100;
        if kind >= mob::KING {
            // their number in the table is for the floor they first stand on
            let first = (kind - mob::KING) as i32 * GUARD + GUARD - 1;
            hp = hp * 100 / (100 + first * 9);
            hit = hit * 100 / (100 + first * 4);
        } else if self.hero.omen == omen::GIANTS {
            (hp, hit) = (hp * 2, hit * 14 / 10);
        }
        if elite > 0 {
            (hp, hit) = (hp * 24 / 10, hit * 13 / 10);
        }
        if elite == elite::TOUGH {
            hp = hp * 17 / 10;
        }
        if small {
            (hp, hit) = (hp * 45 / 100, hit * 6 / 10);
        }
        self.ids = self.ids.wrapping_add(1).max(1);
        let (id, dir, cool) = (self.ids, self.r.below(4096), self.r.range(300, 1200));
        self.mobs.push(Mob { kind, elite, small, id, hp: hp.max(1), max: hp.max(1), hit: hit.max(1), x, z, dir, cool, ..Mob::default() })
    }

    // ---- moving

    fn blocked(&self, x: i32, z: i32, r: i32) -> bool {
        [(-r, -r), (r, -r), (-r, r), (r, r)].iter().any(|d| !self.map.is_open((x + d.0) >> 16, (z + d.1) >> 16))
    }
    fn slide(&self, x: &mut i32, z: &mut i32, d: (i32, i32), r: i32) -> bool {
        let a = self.blocked(*x + d.0, *z, r);
        if !a {
            *x += d.0;
        }
        let b = self.blocked(*x, *z + d.1, r);
        if !b {
            *z += d.1;
        }
        a || b
    }
    fn along(&self, dir: i32, by: i32) -> (i32, i32) {
        (((self.trig.sin(dir) as i64 * by as i64) >> 14) as i32, ((self.trig.cos(dir) as i64 * by as i64) >> 14) as i32)
    }

    // ---- a tick

    pub fn tick(&mut self, i: Input) {
        if self.ask != Ask::Nothing {
            return;
        }
        self.time += TICK;
        self.note_age += TICK;
        if self.time % 1000 < TICK {
            self.hero.seconds += 1;
        }
        self.stats = self.hero.stats();
        self.hero.hp = self.hero.hp.min(self.stats.life);
        self.burn_down();
        self.walk(i);
        self.act(i);
        self.touch();
        self.think();
        self.fly();
        self.take();
        self.bury();
        self.fade();
        if self.hero.hp <= 0 {
            self.fall();
        } else if self.hero.due > 0 && self.ask == Ask::Nothing {
            self.ask = Ask::Level;
        }
    }

    fn burn_down(&mut self) {
        let rate = if self.hero.omen == omen::GLOOM { 160 } else { 100 };
        // a full ember lasts two and a half minutes
        self.drained += self.stats.drain * rate / 100 * TICK;
        let one = 150 * 100;
        self.hero.ember = (self.hero.ember - self.drained / one).max(0);
        self.drained %= one;
        if self.hero.ember > 0 {
            self.dark = 0;
            return;
        }
        self.dark += TICK;
        if self.dark == TICK {
            self.say(Note::Dark);
            self.heard |= sound::DARK;
        }
        if self.dark > 4000 && self.mobs.iter().all(|m| m.kind != mob::SHADE) {
            // out of the dark, some steps away
            let c = (0..CELLS).filter(|&c| (5..9).contains(&self.map.flow[c])).max_by_key(|&c| (self.map.flow[c], c)).unwrap_or(self.start);
            let (x, z) = middle(c);
            self.spawn(mob::SHADE, 0, x, z, false);
            self.mobs.iter_mut().for_each(|m| if m.kind == mob::SHADE { m.act = Act::Walk });
        }
    }

    fn walk(&mut self, i: Input) {
        let before = self.cell();
        let mut speed = cells(self.stats.speed);
        if self.chill > 0 {
            self.chill -= TICK;
            speed = speed * 6 / 10;
        }
        let r = 17000;
        let (mut x, mut z) = (self.x, self.z);
        if self.dash > 0 {
            self.dash -= TICK;
            let d = self.along(self.dir, cells(150));
            self.slide(&mut x, &mut z, d, r);
            self.sweep(ONE, 2100, 130 * self.stats.skill / 100, true);
        } else if i.x != 0 || i.z != 0 {
            let want = heading(i.x, i.z);
            if self.swing == 0 {
                self.dir = (self.dir + turn(self.dir, want) * 2 / 5) & 4095;
                if turn(self.dir, want).abs() < 60 {
                    self.dir = want;
                }
            } else {
                speed = speed * 6 / 10;
            }
            let d = self.along(want, speed);
            self.slide(&mut x, &mut z, d, r);
            self.step += TICK;
        } else {
            self.step = 0;
        }
        (self.x, self.z) = (x, z);
        let now = self.cell();
        if now != before || self.time % 500 < TICK {
            self.map.look(now, (self.light() >> 16) + 1);
            self.map.spread(now, true);
        }
    }

    fn act(&mut self, i: Input) {
        self.safe = (self.safe - TICK).max(0);
        self.ice_cool = (self.ice_cool - TICK).max(0);
        self.cool.iter_mut().for_each(|c| *c = (*c - TICK).max(0));
        if self.spin > 0 {
            let before = self.spin;
            self.spin -= TICK;
            if before / 200 != self.spin / 200 {
                self.sweep(17 * ONE / 10, 4096, 85 * self.stats.skill / 100, true);
            }
        }
        if i.drink && self.hero.potions > 0 && self.hero.hp < self.stats.life {
            self.hero.potions -= 1;
            self.heal(self.stats.life * 45 / 100);
            self.heard |= sound::DRINK;
        }
        for k in 0..2 {
            if i.skill[k] && self.cool[k] == 0 && self.hero.ember >= SKILL_COST[k] {
                self.hero.ember -= SKILL_COST[k];
                self.cool[k] = SKILL_COOL[k];
                self.heard |= sound::SKILL;
                self.skill(k);
                if self.hero.has(STATIC) {
                    self.lightning(3, 150);
                }
            }
        }
        if self.swing > 0 {
            let before = self.swing;
            self.swing += TICK;
            let hit_at = self.stats.swing * 4 / 10;
            if before < hit_at && self.swing >= hit_at {
                self.blow();
            }
            if self.swing >= self.stats.swing {
                self.swing = 0;
            }
        }
        if i.hit && self.swing == 0 && self.dash <= 0 {
            self.swing = 1;
            self.swung += 1;
            self.heard |= sound::SWING;
            // towards whom it may concern
            let range = if self.hero.class == WARRIOR { 2 * ONE } else { 7 * ONE };
            if let Some((_, m)) = self.nearest(self.x, self.z, range, 0) {
                self.dir = heading(m.x - self.x, m.z - self.z);
            }
        }
    }

    fn blow(&mut self) {
        if self.hero.class == WARRIOR {
            let reach = 14 * ONE / 10 + if self.hero.has(REACH) { ONE / 2 } else { 0 };
            self.sweep(reach, 1500, 100, false);
            return;
        }
        let fan: &[i32] = if self.hero.has(SPLIT) { &[-170, 0, 170] } else { &[0] };
        for a in fan {
            let v = self.along(self.dir + a, cells(95));
            let hit = if fan.len() > 1 { 65 } else { 100 };
            self.shots.push(Shot { x: self.x, z: self.z, v, life: 900, hit, ours: true, pierce: self.hero.has(PIERCE), last: 0 });
        }
    }

    fn skill(&mut self, k: usize) {
        let power = self.stats.skill;
        match (self.hero.class, k) {
            (WARRIOR, 0) => (self.dash, self.safe) = (225, self.safe.max(300)),
            (WARRIOR, _) => self.spin = if self.hero.has(CYCLONE) { 2400 } else { 1200 },
            (_, 0) => {
                // away in a flash, with a bang behind
                self.burst(self.x, self.z, 17 * ONE / 10, 120 * power / 100, false);
                let (mut x, mut z) = (self.x, self.z);
                for _ in 0..16 {
                    let d = self.along(self.dir, ONE / 4);
                    if self.blocked(x + d.0, z + d.1, 17000) {
                        break;
                    }
                    (x, z) = (x + d.0, z + d.1);
                }
                (self.x, self.z, self.safe) = (x, z, self.safe.max(400));
                self.puff(x, z, 6, 3);
            }
            _ => self.burst(self.x, self.z, 3 * ONE, 140 * power / 100, true),
        }
    }

    /// All around a place; `ice`: they freeze.
    fn burst(&mut self, x: i32, z: i32, r: i32, percent: i32, ice: bool) {
        self.puff(x, z, 14, if ice { 2 } else { 0 });
        self.shake = 200;
        for i in 0..self.mobs.len() {
            let Some(m) = self.mobs.get(i) else { continue };
            if away(m.x, m.z, x, z) < r + KINDS[m.kind as usize].size {
                self.strike(i, percent, false);
                if ice {
                    self.with(i, |m| m.ice = if m.kind >= mob::SHADE { 600 } else { 2500 });
                }
            }
        }
    }

    fn with(&mut self, i: usize, f: impl FnOnce(&mut Mob)) {
        if let Some(Some(m)) = self.mobs.a[..self.mobs.n].get_mut(i) {
            f(m);
        }
    }

    /// A shot gets from one place to the other without grazing a corner. The last half cell does not count.
    fn clear(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        let n = away(a.0, a.1, b.0, b.1) * 5 / ONE;
        (1..n - 2).all(|i| self.map.is_open((a.0 + (b.0 - a.0) / n * i) >> 16, (a.1 + (b.1 - a.1) / n * i) >> 16))
    }

    /// The nearest that can be hit, not the one called `but`.
    fn nearest(&self, x: i32, z: i32, r: i32, but: u16) -> Option<(usize, Mob)> {
        self.mobs.iter().copied().enumerate().filter(|(_, m)| m.hp > 0 && m.id != but && m.kind != mob::SHADE).map(|(i, m)| (away(m.x, m.z, x, z), i, m))
            .filter(|(d, _, m)| *d < r && self.clear((x, z), (m.x, m.z))).min_by_key(|a| a.0).map(|a| (a.1, a.2))
    }

    /// A blow around the hero over so much of a turn.
    fn sweep(&mut self, reach: i32, arc: i32, percent: i32, once: bool) {
        for i in 0..self.mobs.len() {
            let Some(m) = self.mobs.get(i) else { continue };
            let d = away(m.x, m.z, self.x, self.z);
            let size = KINDS[m.kind as usize].size;
            if d > reach + size || (once && m.flash > 60) {
                continue;
            }
            if d > size + ONE / 4 && turn(self.dir, heading(m.x - self.x, m.z - self.z)).abs() > arc / 2 {
                continue;
            }
            if !self.map.sight((self.x >> 16, self.z >> 16), (m.x >> 16, m.z >> 16)) {
                continue;
            }
            self.strike(i, percent, true);
        }
        let reach = reach + ONE / 5;
        let (x, z, dir) = (self.x, self.z, self.dir);
        for p in 0..self.props.len() {
            let Some(q) = self.props.get(p) else { continue };
            let (a, b) = middle(q.cell as usize);
            if q.what == Thing::Urn && !q.gone && away(a, b, x, z) < reach && turn(dir, heading(a - x, b - z)).abs() < arc / 2 + 300 {
                self.smash(p);
            }
        }
    }

    fn smash(&mut self, p: usize) {
        let Some(Some(q)) = self.props.a.get_mut(p) else { return };
        q.gone = true;
        let (x, z) = middle(q.cell as usize);
        self.puff(x, z, 7, 5);
        self.heard |= sound::HIT;
        let dice = self.r.below(100);
        let floor = self.hero.floor;
        if dice < 50 {
            let n = self.r.range(2, 5) + floor;
            self.scatter(x, z, What::Gold(n));
        } else if dice < 72 {
            self.scatter(x, z, What::Ember(40));
        } else if dice < 80 && self.hero.omen != omen::DROUGHT {
            self.scatter(x, z, What::Potion);
        }
    }

    /// The hero hits monster `i` with so many percent of his blow. `whole`: with all that hangs on it.
    fn strike(&mut self, i: usize, percent: i32, whole: bool) {
        let Some(m) = self.mobs.get(i) else { return };
        if m.hp <= 0 {
            return;
        }
        if m.kind == mob::SHADE {
            // only pushed back
            let push = self.along(heading(m.x - self.x, m.z - self.z), cells(90));
            self.with(i, |m| (m.push, m.flash) = (push, 120));
            return;
        }
        let s = self.stats;
        let mut n = (s.hit as i64 * percent as i64 / 10_000) as i32;
        n = n * self.r.range(88, 112) / 100;
        let crit = self.r.chance(s.crit);
        if crit {
            n = n * s.crit_hit / 100;
        }
        if self.hero.has(SHATTER) && (m.slow > 0 || m.ice > 0) {
            n = n * 160 / 100;
        }
        let (burn, cold, shock, twice) = (self.r.chance(s.burn), self.r.chance(s.cold), self.r.chance(s.shock), self.r.chance(20));
        let freeze = self.hero.awake(FROST) && self.r.chance(15);
        let push = self.along(heading(m.x - self.x, m.z - self.z), cells(if m.kind >= mob::KING { 8 } else if whole { 60 } else { 25 }));
        self.with(i, |m| {
            m.push = push;
            if whole && burn {
                m.burn = 3000;
            }
            if whole && cold {
                m.slow = 2200;
                if freeze && m.kind < mob::SHADE {
                    m.ice = 1300;
                }
            }
        });
        self.wound(i, n.max(1), crit as u8);
        self.heard |= sound::HIT;
        if whole && self.hero.has(TWICE) && twice {
            self.wound(i, (n * 7 / 10).max(1), 0);
        }
        if whole && shock {
            if let Some((j, o)) = self.nearest(m.x, m.z, 3 * ONE, m.id) {
                self.arc(m.x, m.z, o.x, o.z);
                self.wound(j, (n / 2).max(1), 0);
            }
        }
    }

    fn lightning(&mut self, count: usize, percent: i32) {
        let mut last = 0;
        for _ in 0..count {
            if let Some((i, m)) = self.nearest(self.x, self.z, 5 * ONE, last) {
                last = m.id;
                self.arc(self.x, self.z, m.x, m.z);
                self.wound(i, (self.stats.hit as i64 * percent as i64 / 10_000) as i32, 0);
            }
        }
    }

    fn arc(&mut self, ax: i32, az: i32, bx: i32, bz: i32) {
        for k in 0..5 {
            let mix = |a: i32, b: i32| a + (b - a) / 5 * k;
            let y = self.r.range(ONE / 3, ONE * 2 / 3);
            self.sparks.push(Spark { p: [mix(ax, bx), y, mix(az, bz)], v: [0; 3], life: 160, color: 3 });
        }
    }

    fn wound(&mut self, i: usize, n: i32, color: u8) {
        let mut at = [0; 3];
        self.with(i, |m| {
            m.hp -= n;
            m.flash = 130;
            at = [m.x, ONE, m.z];
            if m.act == Act::Sleep {
                (m.act, m.t) = (Act::Walk, 0);
            }
        });
        self.number(at, n, color);
        self.puff(at[0], at[2], 2, 1);
    }

    fn number(&mut self, p: [i32; 3], n: i32, color: u8) {
        if self.numbers.len() == 14 {
            let mut first = true;
            self.numbers.keep(|_| !core::mem::take(&mut first));
        }
        self.numbers.push(Number { p, n, age: 0, color });
    }

    fn puff(&mut self, x: i32, z: i32, n: i32, color: u8) {
        for _ in 0..n {
            let v = [self.r.range(-2600, 2600), self.r.range(1200, 4600), self.r.range(-2600, 2600)];
            let life = self.r.range(250, 600);
            self.sparks.push(Spark { p: [x, ONE / 3, z], v, life, color });
        }
    }

    pub fn heal(&mut self, n: i32) {
        let n = n.min(self.stats.life - self.hero.hp);
        if n > 0 {
            self.hero.hp += n;
            self.number([self.x, ONE, self.z], n, 3);
        }
    }

    /// True if it went through.
    fn hurt(&mut self, n: i32, by: Option<usize>) -> bool {
        if self.safe > 0 || self.hero.hp <= 0 {
            return false;
        }
        let guard = if self.spin > 0 { 65 } else { 100 };
        let n = (n * 70 / (70 + self.stats.armour) * guard / 100).max(1);
        self.hero.hp -= n;
        (self.safe, self.shake) = (350, 220);
        self.heard |= sound::HURT;
        self.number([self.x, ONE, self.z], n, 2);
        self.puff(self.x, self.z, 4, 1);
        if let Some(i) = by {
            if self.stats.thorns > 0 && self.mobs.get(i).is_some_and(|m| m.kind != mob::SHADE) {
                self.wound(i, self.stats.thorns, 0);
            }
            let elite = self.mobs.get(i).map_or(0, |m| m.elite);
            if elite == elite::FROSTY {
                self.chill = 1500;
            }
            if elite == elite::VAMPIRE {
                self.with(i, |m| m.hp = (m.hp + m.max / 8).min(m.max));
            }
        }
        if self.hero.has(ICE_SKIN) && self.ice_cool == 0 {
            self.ice_cool = 8000;
            self.puff(self.x, self.z, 10, 2);
            for i in 0..self.mobs.len() {
                if self.mobs.get(i).is_some_and(|m| m.kind < mob::SHADE && away(m.x, m.z, self.x, self.z) < 5 * ONE / 2) {
                    self.with(i, |m| m.ice = 2000);
                }
            }
        }
        true
    }

    fn fall(&mut self) {
        if self.hero.has(PHOENIX) && !self.hero.risen {
            self.hero.risen = true;
            self.hero.hp = self.stats.life / 2;
            self.safe = 2000;
            self.burst(self.x, self.z, 3 * ONE, 250, false);
            self.say(Note::Phoenix);
            return;
        }
        self.hero.hp = 0;
        self.ask = Ask::Dead;
        self.heard |= sound::DEATH;
    }

    pub fn say(&mut self, n: Note) {
        (self.note, self.note_age) = (n, 0);
    }

    // ---- monsters

    fn think(&mut self) {
        let here = (self.x >> 16, self.z >> 16);
        for i in 0..self.mobs.len() {
            let Some(mut m) = self.mobs.get(i) else { continue };
            if m.hp <= 0 {
                continue;
            }
            m.age += TICK;
            m.flash = (m.flash - TICK).max(0);
            m.slow = (m.slow - TICK).max(0);
            if m.kind == mob::SHADE && self.hero.ember > 0 {
                m.hp = 0;
                self.puff(m.x, m.z, 8, 4);
                self.with(i, |o| *o = m);
                continue;
            }
            if m.burn > 0 {
                m.burn -= TICK;
                m.burnt += TICK;
                if m.burnt >= 500 {
                    m.burnt = 0;
                    let n = (self.stats.hit / 100 * if self.hero.awake(FIRE) { 36 } else { 18 } / 100).max(1);
                    m.hp -= n;
                    self.number([m.x, ONE, m.z], n, 1);
                    self.puff(m.x, m.z, 1, 0);
                }
            }
            let size = KINDS[m.kind as usize].size.min(ONE * 45 / 100);
            if m.push != (0, 0) {
                let p = m.push;
                if m.kind == mob::GHOST { (m.x, m.z) = (m.x + p.0, m.z + p.1) } else { self.slide(&mut m.x, &mut m.z, p, size.min(26000)); }
                m.push = (p.0 * 7 / 10, p.1 * 7 / 10);
            }
            if m.ice > 0 {
                m.ice -= TICK;
            } else {
                self.with(i, |o| *o = m);
                let before = m.hp;
                self.behave(i, &mut m, here, size);
                // what thorns and ice did to it meanwhile
                if let Some(o) = self.mobs.get(i) {
                    m.hp = (m.hp + o.hp - before).min(m.max);
                    m.ice = m.ice.max(o.ice);
                    m.flash = m.flash.max(o.flash);
                }
            }
            self.with(i, |o| *o = m);
        }
    }

    fn behave(&mut self, i: usize, m: &mut Mob, here: (i32, i32), size: i32) {
        let k = &KINDS[m.kind as usize];
        let d = away(m.x, m.z, self.x, self.z);
        let cell = (m.x >> 16, m.z >> 16);
        let sees = d < 9 * ONE && self.map.sight(cell, here);
        let to = heading(self.x - m.x, self.z - m.z);
        let frenzy = if self.hero.omen == omen::FRENZY { 130 } else { 100 };
        let mut speed = k.speed * frenzy / 100;
        if m.elite == elite::FAST {
            speed = speed * 15 / 10;
        }
        if m.slow > 0 {
            speed = speed * 55 / 100;
        }
        let touch = size + 17000 + ONE / 3;
        m.cool = (m.cool - TICK * frenzy / 100).max(0);
        match m.act {
            Act::Sleep => {
                // they see the ember
                if sees && d < self.light().min(6 * ONE) {
                    m.act = Act::Walk;
                    if m.kind >= mob::KING {
                        self.heard |= sound::BOSS;
                    }
                }
            }
            Act::Walk => {
                let ranged = matches!(m.kind, mob::ARCHER | mob::SHAMAN | mob::EYE);
                let mut go = if m.kind == mob::GHOST || m.kind == mob::SHADE || (sees && d < 3 * ONE) {
                    to
                } else {
                    // down the steps to the hero
                    let c = at(cell.0, cell.1);
                    let best = [c - 1, c + 1, c - crate::map::N, c + crate::map::N].into_iter().filter(|&n| self.map.open[n] != 0).min_by_key(|&n| self.map.flow[n]);
                    match best {
                        Some(n) if self.map.flow[c] != 0 => {
                            let (x, z) = middle(n);
                            heading(x - m.x, z - m.z)
                        }
                        _ => to,
                    }
                };
                if m.kind == mob::BAT {
                    go += self.trig.sin(m.age * 5 + m.id as i32 * 900) / 18;
                }
                if ranged && sees && d < 3 * ONE {
                    go = to + 2048;
                    speed = speed * 7 / 10;
                }
                if !(ranged && sees && (3 * ONE..11 * ONE / 2).contains(&d)) && d > touch * 7 / 10 {
                    // not all in one place
                    let mut v = self.along(go, cells(speed));
                    if let Some(o) = self.mobs.iter().find(|o| o.id != m.id && o.hp > 0 && away(o.x, o.z, m.x, m.z) < size + 12000) {
                        let a = self.along(heading(m.x - o.x, m.z - o.z), cells(speed) / 2);
                        v = (v.0 + a.0, v.1 + a.1);
                    }
                    if m.kind == mob::GHOST || m.kind == mob::SHADE { (m.x, m.z) = (m.x + v.0, m.z + v.1) } else { self.slide(&mut m.x, &mut m.z, v, size.min(26000)); }
                }
                m.dir = if ranged && sees { to } else { (m.dir + turn(m.dir, go) / 4) & 4095 };
                let ready = m.cool == 0 && match m.kind {
                    mob::ARCHER | mob::EYE => sees && d < 6 * ONE,
                    mob::SHAMAN => sees && d < 7 * ONE,
                    mob::BRUTE => sees && d < 4 * ONE,
                    mob::KING | mob::MOTHER => sees && d < 5 * ONE,
                    _ => d < touch,
                };
                if ready {
                    (m.act, m.t, m.dir) = (Act::Raise, 0, to);
                }
            }
            Act::Raise => {
                m.t += TICK * frenzy / 100;
                if m.t >= k.windup {
                    (m.act, m.t) = (Act::Rest, 0);
                    m.cool = self.r.range(500, 900);
                    self.deed(i, m, d, touch, to);
                }
            }
            Act::Charge => {
                m.t += TICK;
                let v = self.along(m.dir, cells(75));
                let wall = self.slide(&mut m.x, &mut m.z, v, size.min(26000));
                if d < touch && self.hurt(m.hit, Some(i)) || wall || m.t > 900 {
                    (m.act, m.t, m.cool) = (Act::Rest, 0, 1600);
                }
            }
            Act::Rest => {
                m.t += TICK;
                if m.t > if m.kind == mob::BRUTE { 900 } else { 300 } {
                    m.act = Act::Walk;
                }
            }
        }
    }

    fn deed(&mut self, i: usize, m: &mut Mob, d: i32, touch: i32, to: i32) {
        let shot = |g: &mut Game, dir: i32, speed: i32, hit: i32| {
            let v = g.along(dir, cells(speed));
            g.shots.push(Shot { x: m.x, z: m.z, v, life: 2200, hit, ours: false, pierce: false, last: 0 });
        };
        match m.kind {
            mob::ARCHER => {
                shot(self, to, 52, m.hit);
                m.cool += 900;
            }
            mob::SHAMAN => {
                if self.mobs.len() < 50 {
                    let (dx, dz) = self.along(to + 1024, ONE / 2);
                    let (x, z) = if self.blocked(m.x + dx, m.z + dz, 18000) { (m.x, m.z) } else { (m.x + dx, m.z + dz) };
                    self.spawn(mob::BONES, 0, x, z, true);
                    self.puff(x, z, 6, 4);
                }
                shot(self, to, 40, m.hit);
                m.cool += 3600;
            }
            mob::BRUTE => (m.act, m.dir) = (Act::Charge, to),
            mob::BOMBER => {
                m.hp = 0;
                self.bang(m.x, m.z, m.hit);
            }
            mob::KING => {
                if d < touch + ONE / 2 {
                    self.hurt(m.hit * 13 / 10, Some(i));
                    self.shake = 250;
                } else if m.hp < m.max * 6 / 10 && self.mobs.len() < 34 {
                    for a in [900, -900] {
                        let (dx, dz) = self.along(to + a, ONE);
                        if !self.blocked(m.x + dx, m.z + dz, 18000) {
                            self.spawn(mob::BONES, 0, m.x + dx, m.z + dz, true);
                        }
                    }
                    self.puff(m.x, m.z, 10, 4);
                    m.cool += 3000;
                } else {
                    for a in [-260, 0, 260] {
                        shot(self, to + a, 50, m.hit * 7 / 10);
                    }
                }
            }
            mob::MOTHER => {
                if d < touch + ONE / 2 {
                    self.hurt(m.hit * 13 / 10, Some(i));
                }
                if self.mobs.len() < 34 {
                    let (dx, dz) = self.along(to + 700, ONE);
                    if !self.blocked(m.x + dx, m.z + dz, 18000) {
                        self.spawn(mob::SLIME, 0, m.x + dx, m.z + dz, true);
                    }
                }
                for a in 0..6 {
                    shot(self, to + a * 683, 36, m.hit * 6 / 10);
                }
                m.cool += 1300;
            }
            mob::EYE => {
                // rings and fans by turns
                if m.age / 4000 % 2 == 0 {
                    for a in 0..10 {
                        shot(self, a * 410 + m.age % 410, 40, m.hit * 7 / 10);
                    }
                    m.cool += 900;
                } else {
                    for a in [-380, -190, 0, 190, 380] {
                        shot(self, to + a, 56, m.hit * 8 / 10);
                    }
                    m.cool += 300;
                }
            }
            _ => {
                if d < touch + ONE / 5 {
                    self.hurt(m.hit, Some(i));
                }
            }
        }
    }

    /// Something goes off, for friend and foe.
    fn bang(&mut self, x: i32, z: i32, hit: i32) {
        self.puff(x, z, 16, 0);
        self.shake = 300;
        self.heard |= sound::KILL;
        if away(x, z, self.x, self.z) < 15 * ONE / 10 {
            self.hurt(hit, None);
        }
        for i in 0..self.mobs.len() {
            if self.mobs.get(i).is_some_and(|m| m.hp > 0 && m.kind != mob::SHADE && away(m.x, m.z, x, z) < 15 * ONE / 10) {
                self.wound(i, hit, 1);
            }
        }
    }

    fn fly(&mut self) {
        let mut shots = core::mem::replace(&mut self.shots, List { a: [None; 40], n: 0 });
        shots.keep(|s| {
            (s.x, s.z, s.life) = (s.x + s.v.0, s.z + s.v.1, s.life - TICK);
            if s.life <= 0 || !self.map.is_open(s.x >> 16, s.z >> 16) {
                self.puff(s.x - s.v.0, s.z - s.v.1, 2, if s.ours { 3 } else { 1 });
                return false;
            }
            if !s.ours {
                return !(away(s.x, s.z, self.x, self.z) < 24000 && self.dash <= 0 && self.hurt(s.hit, None));
            }
            for i in 0..self.mobs.len() {
                let Some(m) = self.mobs.get(i) else { continue };
                if m.hp > 0 && m.kind != mob::SHADE && m.id != s.last && away(m.x, m.z, s.x, s.z) < KINDS[m.kind as usize].size + 9000 {
                    self.strike(i, s.hit, true);
                    s.last = m.id;
                    return s.pierce;
                }
            }
            for p in 0..self.props.len() {
                if self.props.get(p).is_some_and(|q| q.what == Thing::Urn && !q.gone && q.cell as usize == at(s.x >> 16, s.z >> 16)) {
                    self.smash(p);
                    return s.pierce;
                }
            }
            true
        });
        // nothing of these can come from the loop above but keep what did
        for s in self.shots.iter() {
            shots.push(*s);
        }
        self.shots = shots;
    }

    /// The dead leave the scene and something behind.
    fn bury(&mut self) {
        for i in 0..self.mobs.len() {
            let Some(m) = self.mobs.get(i) else { continue };
            if m.hp > 0 || m.kind == mob::SHADE {
                continue;
            }
            self.puff(m.x, m.z, 9, if m.kind == mob::SLIME || m.kind == mob::MOTHER { 6 } else { 5 });
            self.heard |= sound::KILL;
            self.hero.kills += 1;
            let f = self.hero.floor;
            let mut xp = KINDS[m.kind as usize].xp * (10 + f * 3) / 10;
            xp = if m.small { xp / 3 } else if m.elite > 0 { xp * 3 } else { xp };
            self.learn(xp);
            if self.stats.on_kill > 0 && !m.small {
                self.heal(self.stats.on_kill);
            }
            let spark = if self.hero.has(BELLOWS) { 28 } else { 14 };
            self.hero.ember = (self.hero.ember + if m.small { spark / 3 } else { spark }).min(EMBER);
            if m.burn > 0 && self.hero.has(PYRE) {
                self.burst(m.x, m.z, 17 * ONE / 10, 80, false);
            }
            if m.elite == elite::FIERY {
                self.bang(m.x, m.z, m.hit * 12 / 10);
            }
            if m.elite == elite::SPLIT && !m.small || m.kind == mob::SLIME && !m.small && f >= 3 {
                for d in [-12000, 12000] {
                    self.spawn(m.kind, 0, m.x + d, m.z, true);
                }
                self.mobs.iter_mut().filter(|o| o.age == 0 && o.small).for_each(|o| o.act = Act::Walk);
            }
            self.loot(&m);
        }
        let boss = self.boss.filter(|k| self.mobs.iter().any(|m| m.kind == *k && m.hp <= 0));
        self.mobs.keep(|m| m.hp > 0);
        if boss.is_some() {
            self.boss = None;
            // first the loot, then the gate
            self.declined = true;
            if self.hero.floor == LAST && !self.hero.won {
                self.hero.won = true;
                self.say(Note::Heart);
            } else {
                self.say(Note::GuardDead);
            }
            self.hero.ember = EMBER;
            self.heard |= sound::LEVEL;
        }
    }

    pub fn learn(&mut self, xp: i32) {
        self.hero.xp += xp;
        while self.hero.xp >= self.hero.next_level() {
            self.hero.xp -= self.hero.next_level();
            self.hero.level += 1;
            self.hero.due += 1;
            self.stats = self.hero.stats();
            self.heal(self.stats.life / 3);
            self.heard |= sound::LEVEL;
            self.puff(self.x, self.z, 14, 3);
        }
    }

    fn loot(&mut self, m: &Mob) {
        let (o, f) = (self.hero.omen, self.hero.floor);
        let greed = match o { omen::SWARM => 120, omen::FRENZY => 160, omen::HUNT => 150, omen::TRAPS => 150, _ => 100 };
        if m.small {
            return;
        }
        let boss = m.kind >= mob::KING;
        if boss {
            for _ in 0..5 {
                let n = self.r.range(8, 14) * (3 + f) / 3;
                self.scatter(m.x, m.z, What::Gold(n));
            }
            self.find(m.x, m.z, 3);
            self.find(m.x, m.z, 2);
            self.scatter(m.x, m.z, What::Potion);
            return;
        }
        if m.elite > 0 || m.kind == mob::MIMIC {
            let rare = self.r.chance(if o == omen::HUNT { 45 } else { 25 });
            self.find(m.x, m.z, 1 + rare as u8);
        } else {
            let odds = if o == omen::GIANTS { 26 } else { 13 };
            if self.r.chance(odds + self.stats.find / 6) {
                self.find(m.x, m.z, 0);
            }
        }
        if self.r.chance(45) || m.elite > 0 {
            let n = (self.r.range(2, 5) + f * 3 / 2) * greed / 100 * if m.elite > 0 { 3 } else { 1 };
            self.scatter(m.x, m.z, What::Gold(n));
        }
        if self.r.chance(6) && o != omen::DROUGHT {
            self.scatter(m.x, m.z, What::Potion);
        }
    }

    fn find(&mut self, x: i32, z: i32, least: u8) {
        let luck = self.stats.find + if self.hero.omen == omen::DROUGHT { 80 } else { 0 } + self.hero.vow * 5;
        let level = self.hero.floor + self.r.below(2);
        let pool = self.hero.open_powers();
        let i = Item::roll(&mut self.r, self.hero.class, level, luck, least, pool);
        self.scatter(x, z, What::Item(i));
    }

    pub fn scatter(&mut self, x: i32, z: i32, what: What) {
        // a ghost may die in a wall
        let (x, z) = if self.map.is_open(x >> 16, z >> 16) { (x, z) } else { (self.x, self.z) };
        let (mut a, mut b) = middle(at(x >> 16, z >> 16));
        for _ in 0..8 {
            let (dx, dz) = (self.r.range(-ONE * 8 / 10, ONE * 8 / 10), self.r.range(-ONE * 8 / 10, ONE * 8 / 10));
            if !self.blocked(x + dx, z + dz, 14000) && self.map.sight((x >> 16, z >> 16), ((x + dx) >> 16, (z + dz) >> 16)) {
                (a, b) = (x + dx, z + dz);
                break;
            }
        }
        if self.drops.len() == 72 {
            // the oldest coins go first
            let mut one = true;
            self.drops.keep(|d| !(matches!(d.what, What::Gold(_)) && core::mem::take(&mut one)));
        }
        self.drops.push(Drop { x: a, z: b, what, age: 0, from: (x, z) });
    }

    // ---- what lies and stands about

    fn take(&mut self) {
        let mut drops = core::mem::replace(&mut self.drops, List { a: [None; 72], n: 0 });
        let pull = if self.hero.has(MAGNET) { 4 * ONE } else { 13 * ONE / 10 };
        drops.keep(|d| {
            d.age += TICK;
            if d.age < 350 {
                return true;
            }
            let far = away(d.x, d.z, self.x, self.z);
            if !matches!(d.what, What::Item(_)) && far < pull && far > 9000 && self.map.sight((d.x >> 16, d.z >> 16), (self.x >> 16, self.z >> 16)) {
                let v = self.along(heading(self.x - d.x, self.z - d.z), cells(70));
                (d.x, d.z) = (d.x + v.0, d.z + v.1);
                d.from = (d.x, d.z);
            }
            if far > 44000 {
                return true;
            }
            match d.what {
                What::Gold(n) => {
                    let n = (n * self.stats.gold * (100 + self.hero.vow * 10) / 10_000).max(1);
                    self.hero.gold += n;
                    self.number([self.x, ONE * 5 / 4, self.z], n, 4);
                    self.heard |= sound::GOLD;
                }
                What::Ember(n) => {
                    self.hero.ember = (self.hero.ember + n).min(EMBER);
                    self.heard |= sound::LIGHT;
                }
                What::Potion => {
                    if self.hero.potions >= self.hero.most_potions() {
                        return true;
                    }
                    self.hero.potions += 1;
                    self.heard |= sound::ITEM;
                }
                What::Item(i) => return !self.pocket(i),
            }
            false
        });
        for d in self.drops.iter() {
            drops.push(*d);
        }
        self.drops = drops;
    }

    /// Put a thing on, if nothing is there, or into the bag.
    pub fn pocket(&mut self, i: Item) -> bool {
        let s = i.slot as usize;
        if self.hero.worn[s].is_none() && i.fits(self.hero.class) {
            self.hero.worn[s] = Some(i);
        } else if let Some(p) = self.hero.bag.iter_mut().find(|b| b.is_none()) {
            *p = Some(i);
        } else {
            if self.note != Note::BagFull || self.note_age > 2500 {
                self.say(Note::BagFull);
            }
            return false;
        }
        self.heard |= if i.rarity == 3 { sound::LEGEND } else { sound::ITEM };
        self.say(Note::Item(i));
        true
    }

    fn touch(&mut self) {
        let mut at_gate = false;
        for p in 0..self.props.len() {
            let Some(q) = self.props.get(p) else { continue };
            let (x, z) = middle(q.cell as usize);
            let d = away(x, z, self.x, self.z);
            if q.gone || d > 8 * ONE / 10 {
                continue;
            }
            match q.what {
                Thing::Brazier { lit: false } => {
                    self.set(p, Thing::Brazier { lit: true });
                    self.hero.ember = (self.hero.ember + 380).min(EMBER);
                    self.puff(x, z, 12, 0);
                    self.heard |= sound::LIGHT;
                }
                Thing::Chest { mimic: true, open: false } => {
                    if let Some(Some(q)) = self.props.a.get_mut(p) {
                        q.gone = true;
                    }
                    self.spawn(mob::MIMIC, 0, x, z, false);
                    self.mobs.iter_mut().filter(|m| m.kind == mob::MIMIC && m.act == Act::Sleep).for_each(|m| (m.act, m.cool) = (Act::Walk, 500));
                    self.say(Note::Mimic);
                    self.heard |= sound::BOSS;
                }
                Thing::Chest { mimic: false, open: false } => {
                    self.set(p, Thing::Chest { mimic: false, open: true });
                    self.heard |= sound::CHEST;
                    self.find(x, z, 1);
                    if self.r.chance(35) {
                        self.find(x, z, 0);
                    }
                    for _ in 0..3 {
                        let n = self.r.range(4, 8) + self.hero.floor * 2;
                        self.scatter(x, z, What::Gold(n));
                    }
                }
                Thing::Spikes if d < ONE / 2 && self.spikes_up(p) && self.dash <= 0 => {
                    self.hurt(9 + self.hero.floor * 2, None);
                }
                Thing::Gate if d < ONE * 6 / 10 => at_gate = true,
                _ => {}
            }
        }
        if !at_gate {
            self.declined = false;
        } else if self.boss.is_some() {
            if self.note != Note::Guarded || self.note_age > 3000 {
                self.say(Note::Guarded);
            }
        } else if !self.declined {
            self.declined = true;
            self.ask = Ask::Gate;
        }
    }

    fn set(&mut self, p: usize, what: Thing) {
        if let Some(Some(q)) = self.props.a.get_mut(p) {
            q.what = what;
        }
    }

    pub fn spikes_up(&self, p: usize) -> bool {
        (self.time + p as i32 * 370) % 2400 > 1500
    }

    fn fade(&mut self) {
        self.shake = (self.shake - TICK).max(0);
        self.sparks.keep(|s| {
            s.life -= TICK;
            for i in 0..3 {
                s.p[i] += s.v[i];
            }
            if s.v != [0; 3] {
                s.v[1] -= 330;
            }
            if s.p[1] < 1000 {
                (s.p[1], s.v[1]) = (1000, -s.v[1] / 2);
            }
            s.life > 0
        });
        self.numbers.keep(|n| {
            n.age += TICK;
            n.age < 800
        });
    }

    // ---- choices

    /// Three gifts to choose from; the same ones until one is taken.
    pub fn gifts(&self) -> [Option<u8>; 3] {
        let mut r = Rng::new(self.hero.seed ^ 0x61f7, (self.hero.level - self.hero.due) as u32);
        let mut left = self.hero.open_powers() & !self.hero.powers();
        core::array::from_fn(|_| {
            let n = left.count_ones();
            if n == 0 {
                return None;
            }
            let mut k = r.below(n as i32);
            let p = (0..32).find(|p| left >> p & 1 != 0 && { k -= 1; k < 0 })?;
            left &= !(1 << p);
            Some(p as u8)
        })
    }
    pub fn accept(&mut self, gift: Option<u8>) {
        match gift {
            Some(p) => self.hero.gifts |= 1 << p,
            None => self.hero.extra_life += 10,
        }
        self.hero.due -= 1;
        self.stats = self.hero.stats();
        self.ask = Ask::Nothing;
    }

    /// The omens over the two ways on.
    pub fn omens(&self) -> [u8; 2] {
        let mut r = Rng::new(self.hero.seed ^ 0x0e3d, self.hero.floor as u32);
        let a = r.below(omen::COUNT);
        [a as u8, ((a + 1 + r.below(omen::COUNT - 1)) % omen::COUNT) as u8]
    }
    /// The hero as he comes to the next floor.
    pub fn next(&self, omen: u8) -> Hero {
        let mut h = self.hero;
        h.floor += 1;
        h.omen = omen;
        h.ember = (h.ember + 250).min(EMBER);
        if omen == omen::CALM {
            h.hp = (h.hp + self.stats.life * 3 / 10).min(self.stats.life);
        }
        h
    }
    pub fn stay(&mut self) {
        self.ask = Ask::Nothing;
    }
    /// The app looks at a thing for too long: what the bag burns feeds the ember.
    pub fn burn(&mut self, slot: usize) {
        if let Some(i) = self.hero.bag[slot].take() {
            self.hero.ember = (self.hero.ember + i.heat()).min(EMBER);
            self.heard |= sound::LIGHT;
        }
    }
    /// Wear what is in the bag, or put into the bag what is worn. False: it cannot be.
    pub fn change(&mut self, bag: usize) -> bool {
        let Some(i) = self.hero.bag[bag] else { return false };
        if !i.fits(self.hero.class) {
            return false;
        }
        self.hero.bag[bag] = self.hero.worn[i.slot as usize].replace(i);
        self.stats = self.hero.stats();
        self.hero.hp = self.hero.hp.min(self.stats.life);
        self.heard |= sound::ITEM;
        true
    }
    pub fn take_off(&mut self, slot: usize) -> bool {
        let Some(free) = self.hero.bag.iter().position(|b| b.is_none()) else { return false };
        if self.hero.worn[slot].is_none() {
            return false;
        }
        self.hero.bag[free] = self.hero.worn[slot].take();
        self.stats = self.hero.stats();
        self.hero.hp = self.hero.hp.min(self.stats.life);
        true
    }
}

#[cfg(test)]
#[path = "game_tests.rs"]
pub mod tests;
