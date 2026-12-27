//! What monsters leave behind: things to wear, with qualities by chance.
use crate::map::Rng;

pub const WEAPON: u8 = 0;
pub const SLOTS: usize = 6;
pub const BAG: usize = 12;

/// What a thing does for its bearer. The numbers are in the save.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Affix {
    Damage,
    Haste,
    Life,
    Armour,
    Crit,
    CritDamage,
    LifeOnKill,
    Speed,
    Gold,
    Thrift,
    Skill,
    Burn,
    Cold,
    Shock,
    Thorns,
    Find,
}
/// Least and most at level 1, and what ten levels add.
const RANGE: [(i32, i32, i32); 16] = [
    (6, 14, 10), (4, 9, 5), (8, 18, 16), (4, 9, 10), (3, 7, 3), (12, 30, 14), (1, 2, 2), (3, 8, 2),
    (10, 25, 10), (5, 12, 4), (8, 18, 12), (10, 25, 15), (8, 18, 6), (6, 14, 6), (4, 10, 12), (8, 20, 8),
];
pub const AFFIXES: usize = RANGE.len();

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Item {
    /// Weapon, helmet, armour, boots, ring, amulet.
    pub slot: u8,
    /// Weapons: sword, axe, hammer; staff, wand, orb.
    pub base: u8,
    /// Common, magic, rare, legendary.
    pub rarity: u8,
    pub level: u8,
    /// Of a legendary one: a power + 1.
    pub power: u8,
    /// Affix + 1 and its strength.
    pub affix: [(u8, u8); 4],
}

pub const BYTES: usize = 13;

impl Item {
    /// `luck`: percent more often of a better kind. `least`: at least this rarity.
    pub fn roll(r: &mut Rng, class: u8, level: i32, luck: i32, least: u8, powers: u32) -> Item {
        let dice = r.below(1000) * 100 / (100 + luck);
        let rarity = (if dice < 14 { 3 } else if dice < 120 { 2 } else if dice < 480 { 1 } else { 0 }).max(least);
        let slot = [0, 0, 1, 2, 3, 4, 5][r.below(7) as usize];
        // mostly something the hero can hold
        let of = if r.chance(85) { class } else { 1 - class };
        let base = if slot == WEAPON { of * 3 + r.below(3) as u8 } else { 0 };
        let mut i = Item { slot, base, rarity, level: level.clamp(1, 60) as u8, power: 0, affix: [(0, 0); 4] };
        let n = match rarity { 0 => (slot >= 4) as i32, 1 => r.range(1, 2), 2 => r.range(3, 4), _ => 3 };
        for k in 0..n as usize {
            let a = loop {
                let a = r.below(AFFIXES as i32) as u8 + 1;
                if i.affix.iter().all(|o| o.0 != a) {
                    break a;
                }
            };
            let (lo, hi, more) = RANGE[a as usize - 1];
            let v = r.range(lo, hi) + more * (level - 1) / 10;
            i.affix[k] = (a, v.clamp(1, 250) as u8);
        }
        if rarity == 3 {
            let mut p = r.below(32) as u32;
            while powers >> p & 1 == 0 {
                p = (p + 1) % 32;
            }
            i.power = p as u8 + 1;
        }
        i
    }

    pub fn fits(&self, class: u8) -> bool {
        self.slot != WEAPON || self.base / 3 == class
    }

    /// What it is by itself: strength of a weapon, or armour.
    pub fn main(&self) -> i32 {
        let l = self.level as i32;
        let better = 100 + self.rarity as i32 * 8;
        (match self.slot {
            WEAPON => [4, 5, 7, 5, 4, 6][self.base as usize % 6] + l * 13 / 10,
            1 => 3 + l * 6 / 10,
            2 => 6 + l,
            3 => 2 + l * 5 / 10,
            _ => 0,
        }) * better / 100
    }

    pub fn affixes(&self) -> impl Iterator<Item = (usize, i32)> + '_ {
        self.affix.iter().filter(|a| a.0 > 0).map(|a| (a.0 as usize - 1, a.1 as i32))
    }

    /// Rough worth, for selling and for a first glance.
    pub fn worth(&self) -> i32 {
        let a: i32 = self.affixes().map(|(k, v)| v * 10 / RANGE[k].1).sum();
        (4 + self.level as i32 * 2 + self.main() + a) * [1, 2, 4, 9][self.rarity as usize & 3]
    }

    /// Ember it gives when burned, of 1000.
    pub fn heat(&self) -> i32 {
        [60, 110, 200, 420][self.rarity as usize & 3]
    }

    pub fn store(this: Option<Item>, to: &mut [u8]) {
        to[..BYTES].fill(255);
        if let Some(i) = this {
            to[..5].copy_from_slice(&[i.slot, i.base, i.rarity, i.level, i.power]);
            for (k, a) in i.affix.iter().enumerate() {
                (to[5 + 2 * k], to[6 + 2 * k]) = *a;
            }
        }
    }
    pub fn load(b: &[u8]) -> Option<Item> {
        let mut i = Item { slot: b[0], base: b[1], rarity: b[2], level: b[3], power: b[4], affix: [(0, 0); 4] };
        for (k, a) in i.affix.iter_mut().enumerate() {
            *a = (b[5 + 2 * k], b[6 + 2 * k]);
        }
        let good = i.slot < SLOTS as u8 && i.base < 6 && i.rarity < 4 && i.power as usize <= crate::game::POWERS && i.affix.iter().all(|a| a.0 as usize <= AFFIXES);
        good.then_some(i)
    }
}
