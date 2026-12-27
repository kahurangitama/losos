//! What stays when the phone is off: the home, and the descent as it was at the top of its floor.
use crate::game::{Hero, Mode, LOCKED, POWERS};
use crate::item::{self, Item, BAG, SLOTS};
use sc_sdk::Sys;

pub const STASH: usize = 18;
/// Written twice: a write cut short by a flat battery leaves the other one.
const FILES: [&str; 2] = ["/saves/EMBER.BAK", "/saves/EMBER.SAV"];
const MAGIC: u32 = 0x3142_4d45;
const SIZE: usize = 640;

pub const UPGRADES: usize = 5;

#[derive(Clone, Copy)]
pub struct Home {
    pub gold: i32,
    /// Of the powers that have to be bought.
    pub bought: u32,
    /// Life, ember, potions, luck, a gift at the start.
    pub upgrades: [u8; UPGRADES],
    pub vow: i32,
    pub best_vow: i32,
    pub best_score: i32,
    pub best_floor: [i32; 2],
    pub runs: i32,
    pub wins: i32,
    pub kills: i32,
    pub day: u32,
    pub day_score: i32,
    /// 0 all, 1 effects, 2 nothing
    pub sound: u8,
    pub class: u8,
    pub helped: bool,
    pub stash: [Option<Item>; STASH],
    pub run: Option<Hero>,
}

impl Home {
    pub const fn new() -> Home {
        Home {
            gold: 0, bought: 0, upgrades: [0; UPGRADES], vow: 0, best_vow: 0, best_score: 0, best_floor: [0; 2], runs: 0, wins: 0, kills: 0, day: 0, day_score: 0,
            sound: 0, class: 0, helped: false, stash: [None; STASH], run: None,
        }
    }
    pub fn pool(&self) -> u32 {
        (u32::MAX >> (32 - POWERS)) & (!LOCKED | self.bought)
    }

    fn pass(&mut self, io: &mut Pipe) {
        let mut magic = MAGIC as i32;
        io.i(&mut magic);
        io.good &= magic == MAGIC as i32;
        io.i(&mut self.gold);
        io.u(&mut self.bought);
        self.upgrades.iter_mut().for_each(|u| io.b(u));
        for v in [&mut self.vow, &mut self.best_vow, &mut self.best_score, &mut self.runs, &mut self.wins, &mut self.kills, &mut self.day_score] {
            io.i(v);
        }
        self.best_floor.iter_mut().for_each(|v| io.i(v));
        io.u(&mut self.day);
        io.b(&mut self.sound);
        io.b(&mut self.class);
        io.flag(&mut self.helped);
        self.stash.iter_mut().for_each(|s| io.item(s));
        let mut has = self.run.is_some();
        io.flag(&mut has);
        let mut h = self.run.unwrap_or(Hero::new(0, Mode::Free, 0));
        io.b(&mut h.class);
        let mut mode = h.mode as u8;
        io.b(&mut mode);
        h.mode = [Mode::Free, Mode::Daily, Mode::Code][mode as usize % 3];
        h.class &= 1;
        io.b(&mut h.omen);
        for v in [&mut h.seed, &mut h.day, &mut h.gifts, &mut h.pool] {
            io.u(v);
        }
        for v in [&mut h.floor, &mut h.hp, &mut h.ember, &mut h.gold, &mut h.level, &mut h.xp, &mut h.potions, &mut h.kills, &mut h.vow, &mut h.due, &mut h.seconds, &mut h.extra_life, &mut h.extra_potions] {
            io.i(v);
        }
        io.flag(&mut h.risen);
        io.flag(&mut h.won);
        h.worn.iter_mut().for_each(|s| io.item(s));
        h.bag.iter_mut().for_each(|s| io.item(s));
        self.run = has.then_some(h);
    }

    pub fn to_bytes(&self) -> [u8; SIZE] {
        let mut io = Pipe { b: [0; SIZE], at: 0, write: true, good: true };
        let mut me = *self;
        me.pass(&mut io);
        let sum = check(&io.b[..SIZE - 4]);
        io.b[SIZE - 4..].copy_from_slice(&sum.to_le_bytes());
        io.b
    }
    pub fn from_bytes(b: &[u8; SIZE]) -> Option<Home> {
        if check(&b[..SIZE - 4]).to_le_bytes() != b[SIZE - 4..] {
            return None;
        }
        let mut io = Pipe { b: *b, at: 0, write: false, good: true };
        let mut h = Home::new();
        h.pass(&mut io);
        let sound = h.run.is_none_or(|r| r.floor > 0 && r.level > 0 && r.omen < 10);
        (io.good && sound).then_some(h)
    }

    pub fn load(sys: &Sys) -> Home {
        FILES.iter().rev().find_map(|f| {
            let mut b = [0; SIZE];
            (sys.read_file(f, 0, &mut b)? == SIZE).then(|| Home::from_bytes(&b))?
        }).unwrap_or(Home::new())
    }
    pub fn store(&self, sys: &Sys) -> bool {
        sys.make_dir("/saves"); // fails if it is there; the write tells the rest
        let b = self.to_bytes();
        let first = sys.write_file(FILES[0], &b);
        sys.write_file(FILES[1], &b) && first
    }
}

fn check(b: &[u8]) -> u32 {
    b.iter().fold(0x811c_9dc5, |a, &c| (a ^ c as u32).wrapping_mul(0x0100_0193))
}

/// The same way through all fields for writing and for reading.
struct Pipe {
    b: [u8; SIZE],
    at: usize,
    write: bool,
    good: bool,
}
impl Pipe {
    fn raw(&mut self, v: &mut [u8]) {
        let to = &mut self.b[self.at..self.at + v.len()];
        if self.write { to.copy_from_slice(v) } else { v.copy_from_slice(to) }
        self.at += v.len();
    }
    fn i(&mut self, v: &mut i32) {
        let mut b = v.to_le_bytes();
        self.raw(&mut b);
        *v = i32::from_le_bytes(b);
    }
    fn u(&mut self, v: &mut u32) {
        let mut b = v.to_le_bytes();
        self.raw(&mut b);
        *v = u32::from_le_bytes(b);
    }
    fn b(&mut self, v: &mut u8) {
        let mut b = [*v];
        self.raw(&mut b);
        *v = b[0];
    }
    fn flag(&mut self, v: &mut bool) {
        let mut b = *v as u8;
        self.b(&mut b);
        *v = b != 0;
    }
    fn item(&mut self, v: &mut Option<Item>) {
        let mut b = [0; item::BYTES];
        Item::store(*v, &mut b);
        self.raw(&mut b);
        *v = Item::load(&b);
    }
}
const _: () = assert!(SIZE > 180 + (STASH + BAG + SLOTS) * item::BYTES - 40);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_with_a_descent_comes_back_as_it_was() {
        let i = Item { slot: 5, base: 0, rarity: 3, level: 9, power: 4, affix: [(1, 2), (3, 4), (5, 6), (0, 0)] };
        let mut h = Home { gold: 777, best_floor: [3, 12], sound: 2, ..Home::new() };
        h.stash[17] = Some(i);
        let mut r = Hero::new(1, Mode::Code, 99);
        (r.bag[11], r.floor, r.gifts, r.won) = (Some(i), 13, 5, true);
        h.run = Some(r);
        let mut b = h.to_bytes();
        let o = Home::from_bytes(&b).unwrap();
        assert_eq!(o.to_bytes(), b);
        assert_eq!((o.gold, o.stash[17], o.stash[0], o.best_floor), (777, Some(i), None, [3, 12]));
        let r = o.run.unwrap();
        assert_eq!((r.bag[11], r.floor, r.seed, r.won, r.mode), (Some(i), 13, 99, true, Mode::Code));
        b[60] ^= 1;
        assert!(Home::from_bytes(&b).is_none());
    }
}
