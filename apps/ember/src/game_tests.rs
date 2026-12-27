use super::*;
use std::alloc::{alloc_zeroed, Layout};

pub fn game() -> Box<Game> {
    // SAFETY: as in the app: a zeroed game of which nothing is read before `enter`.
    let mut g = unsafe { Box::from_raw(alloc_zeroed(Layout::new::<Game>()) as *mut Game) };
    g.trig();
    g
}

/// Plays as somebody does who has learnt the keys: fights what is near, takes what is seen, burns junk, goes down.
struct Bot {
    to: Option<usize>,
    path: [u16; CELLS],
}

impl Bot {
    fn way(&mut self, g: &Game, to: usize) -> (i32, i32) {
        if self.to != Some(to) {
            self.to = Some(to);
            self.path.fill(FAR);
            self.path[to] = 0;
            let mut q = std::collections::VecDeque::from([to]);
            while let Some(c) = q.pop_front() {
                for n in [c - 1, c + 1, c - crate::map::N, c + crate::map::N] {
                    if g.map.open[n] != 0 && self.path[n] == FAR {
                        self.path[n] = self.path[c] + 1;
                        q.push_back(n);
                    }
                }
            }
        }
        let c = g.cell();
        let n = if c == to { to } else { *[c - 1, c + 1, c - crate::map::N, c + crate::map::N].iter().min_by_key(|n| self.path[**n]).unwrap() };
        let (x, z) = middle(n);
        let s = |d: i32| if d.abs() < 9000 { 0 } else { d.signum() };
        (s(x - g.x), s(z - g.z))
    }

    fn play(&mut self, g: &mut Game) -> Input {
        let mut i = Input { drink: g.hero.hp * 100 < g.stats.life * 40, ..Input::default() };
        for b in 0..BAG {
            if let Some(it) = g.hero.bag[b] {
                let on = g.hero.worn[it.slot as usize];
                if it.fits(g.hero.class) && on.is_none_or(|o| o.worth() < it.worth()) {
                    g.change(b);
                } else if g.hero.ember < 800 {
                    g.burn(b);
                }
            }
        }
        let warrior = g.hero.class == WARRIOR;
        let near: Vec<_> = g.mobs.iter().filter(|m| m.act != Act::Sleep && m.hp > 0).map(|m| (away(m.x, m.z, g.x, g.z), *m)).filter(|(d, m)| *d < 7 * ONE && g.clear((g.x, g.z), (m.x, m.z))).collect();
        if let Some((d, m)) = near.iter().filter(|m| m.1.kind != mob::SHADE).min_by_key(|m| m.0) {
            let crowd = near.iter().filter(|m| m.0 < 2 * ONE).count();
            i.hit = !warrior || *d < 2 * ONE;
            i.skill[1] = g.hero.ember > 350 && crowd >= 3;
            i.skill[0] = g.hero.ember > 500 && if warrior { *d > 2 * ONE } else { *d < ONE && crowd > 1 };
            let s = |v: i32| if v.abs() < 9000 { 0 } else { v.signum() };
            let (dx, dz) = (s(m.x - g.x), s(m.z - g.z));
            if warrior {
                if *d > ONE {
                    let c = at(m.x >> 16, m.z >> 16);
                    (i.x, i.z) = if *d < 3 * ONE / 2 || g.map.open[c] == 0 { (dx, dz) } else { self.way(g, c) };
                }
            } else if *d < 5 * ONE / 2 {
                (i.x, i.z) = (-dx, -dz);
            }
            return i;
        }
        // loot, chests, braziers, then what is left alive, then the gate
        let here = g.cell();
        let full = g.hero.bag.iter().all(|b| b.is_some());
        let mut goal = g.drops.iter().filter(|d| match d.what { What::Item(_) => !full, What::Potion => g.hero.potions < g.hero.most_potions(), _ => true }).map(|d| at(d.x >> 16, d.z >> 16)).min_by_key(|c| g.map.flow[*c]);
        if goal.is_none() && g.time < 200_000 {
            goal = g.props.iter().filter(|p| !p.gone && match p.what { Thing::Chest { open, .. } => !open, Thing::Brazier { lit } => !lit && g.hero.ember < 700, _ => false }).map(|p| p.cell as usize).chain(g.mobs.iter().map(|m| at(m.x >> 16, m.z >> 16))).filter(|c| g.map.open[*c] != 0 && *c != here).min_by_key(|c| g.map.flow[*c]);
        }
        let goal = goal.unwrap_or(g.gate);
        (i.x, i.z) = self.way(g, goal);
        i
    }
}

/// How deep, how long in seconds, how many things of each rarity were found.
fn descend(g: &mut Game, hero: Hero, most: i32) -> (Hero, bool) {
    g.enter(hero);
    let mut bot = Bot { to: None, path: [FAR; CELLS] };
    let mut idle = 0;
    loop {
        match g.ask {
            Ask::Nothing => {
                let i = bot.play(g);
                let was = (g.x, g.z);
                g.tick(i);
                idle = if was == (g.x, g.z) { idle + 1 } else { 0 };
                assert!(g.map.is_open(g.x >> 16, g.z >> 16), "in the wall");
                if idle > 400 { g.declined = false; idle = 0 }
                assert!(g.time < 900_000, "floor {} of {:x} does not end: {:?} at {:?} to {:?} gate {:?} mobs {:?} drops {:?}", g.hero.floor, g.hero.seed, g.boss, (g.x * 10 / ONE, g.z * 10 / ONE), bot.to.map(xz), xz(g.gate), g.mobs.iter().map(|m| (m.kind, m.act, m.x * 10 / ONE, m.z * 10 / ONE)).collect::<Vec<_>>(), g.drops.iter().map(|d| (d.x * 10 / ONE, d.z * 10 / ONE, d.what)).collect::<Vec<_>>());
            }
            Ask::Level => {
                let k = g.gifts()[g.hero.level as usize % 3];
                g.accept(k);
            }
            Ask::Dead => return (g.hero, false),
            Ask::Gate => {
                if g.hero.floor >= most {
                    return (g.hero, true);
                }
                let o = g.omens()[0];
                let h = g.next(o);
                g.enter(h);
                bot.to = None;
            }
        }
    }
}

#[test]
fn headings_are_right_to_a_degree() {
    for d in 0..360 {
        let a = (d as f64).to_radians();
        let h = heading((a.sin() * 99999.0) as i32, (a.cos() * 99999.0) as i32);
        assert!(turn(h, d * 4096 / 360).abs() <= 12, "{d}: {h}");
    }
}

#[test]
fn many_descents_end_and_get_harder() {
    let jobs: Vec<_> = (0..2).map(|class| std::thread::spawn(move || {
        let mut g = game();
        let mut depth = vec![];
        for seed in 0..40 {
            let (h, home) = descend(&mut g, Hero::new(class, Mode::Code, seed * 77 + 5), 16);
            let worn: Vec<_> = h.worn.iter().flatten().map(|i| i.rarity).collect();
            if seed < 6 {
                println!("class {class} floor {} level {} {} s, kills {} gold {} worn {worn:?} home {home} score {}", h.floor, h.level, h.seconds, h.kills, h.gold, h.score());
            }
            depth.push(h.floor);
        }
        depth.sort();
        println!("class {class}: {depth:?}");
        depth
    })).collect();
    for j in jobs {
        let depth = j.join().unwrap();
        let middle = depth[depth.len() / 2];
        assert!((3..=11).contains(&middle), "half of the descents reach floor {middle}");
        assert!(depth[0] <= 6 && *depth.last().unwrap() >= 7);
    }
}

#[test]
fn a_seed_gives_the_same_floor_and_the_same_gifts() {
    let (mut a, mut b) = (game(), game());
    let h = Hero::new(MAGE, Mode::Daily, 1234);
    a.enter(h);
    b.enter(Hero { floor: 9, ..h });
    b.enter(h);
    assert!(a.map.open == b.map.open && a.gate == b.gate && a.gifts() == b.gifts() && a.omens() == b.omens());
    assert!(a.mobs.iter().map(|m| (m.kind, m.x, m.z, m.elite)).eq(b.mobs.iter().map(|m| (m.kind, m.x, m.z, m.elite))));
    assert!(a.gifts().iter().flatten().all(|p| h.open_powers() >> p & 1 != 0));
}

#[test]
fn without_ember_the_shade_comes_and_a_brazier_sends_it_away() {
    let mut g = game();
    g.enter(Hero { ember: 1, extra_life: 100_000, hp: 100_000, ..Hero::new(WARRIOR, Mode::Free, 5) });
    g.mobs.clear();
    for _ in 0..6000 / TICK * 2 {
        g.tick(Input::default());
    }
    assert!(g.mobs.iter().any(|m| m.kind == mob::SHADE));
    assert!(g.light() == 2 * ONE);
    g.hero.ember = 500;
    g.tick(Input::default());
    g.tick(Input::default());
    assert!(g.mobs.iter().all(|m| m.kind != mob::SHADE));
}

#[test]
fn things_can_be_worn_changed_and_burnt() {
    let mut g = game();
    g.enter(Hero { ember: 100, ..Hero::new(WARRIOR, Mode::Free, 5) });
    let sword = Item { slot: 0, base: 0, rarity: 1, level: 3, power: 0, affix: [(1, 20), (0, 0), (0, 0), (0, 0)] };
    let axe = Item { base: 1, rarity: 3, power: power::CHAIN + 1, ..sword };
    let staff = Item { base: 3, ..sword };
    let bare = g.stats.hit;
    assert!(g.pocket(sword) && g.pocket(axe) && g.pocket(staff));
    assert_eq!((g.hero.worn[0], g.hero.bag[0], g.hero.bag[1]), (Some(sword), Some(axe), Some(staff)));
    assert!(g.hero.stats().hit > bare && !g.hero.has(power::CHAIN));
    assert!(g.change(0) && g.hero.has(power::CHAIN) && g.hero.bag[0] == Some(sword));
    assert!(!g.change(1), "a staff is not for a warrior");
    g.burn(1);
    assert_eq!((g.hero.ember, g.hero.bag[1]), (100 + staff.heat(), None));
    let mut b = [0; crate::item::BYTES];
    Item::store(Some(axe), &mut b);
    assert_eq!(Item::load(&b), Some(axe));
    Item::store(None, &mut b);
    assert_eq!(Item::load(&b), None);
}
