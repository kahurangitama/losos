//! Emberdeep: a dungeon crawler. Down with an ember that is light, clock and magic at once; the deeper, the better the loot, and at each gate
//! the question whether to carry it home.
//!
//! `map` makes the floors, `item` the loot, `game` has the rules, `view` shows them in 3D, `pen` and `pages` draw what is read.
#![cfg_attr(not(test), no_std)]

mod game;
mod item;
mod map;
mod pages;
mod pen;
mod save;
mod sound;
mod text;
mod view;

use game::{sound as heard, Ask, Game, Hero, Input, Mode, Note, TICK};
use item::{Item, BAG, SLOTS};
use map::Rng;
use pages::Page;
use save::Home;
use sc_3d::{engine_in, Engine, EngineSlot};
use sc_sdk::{key, synth::{Synth, MUSIC}, Sys, SysApi, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};
use sound::Tune;

/// The samples of the synthesizer have this rate.
const RATE: u32 = 16_000;
const MUSIC_VOLUME: u32 = 60;
const FRAME_MS: u32 = 25;

struct Slot {
    engine: EngineSlot,
    game: Game,
    models: view::Models,
}
static mut SLOT: core::mem::MaybeUninit<Slot> = core::mem::MaybeUninit::zeroed();

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    // SAFETY: the OS passes its table, which outlives the app.
    let Some(sys) = (unsafe { Sys::<'static>::from_raw(api) }) else { return -1 };
    // SAFETY: single thread, `app_main` runs once per load: the only references. The slot is zeroed; of the game nothing is read before
    // `enter` has written it, except lists of length 0.
    let (slot, e) = unsafe {
        let s = (&raw mut SLOT).cast::<Slot>();
        (&mut *s, engine_in(&raw mut (*s).engine))
    };
    text::set(&sys.language()[..2] == b"uk");
    e.init();
    slot.game.trig();
    slot.models.build(e);
    e.set_size(true);
    let mut app = App::new(sys);
    e.set_size(app.home.sound & pages::SHARP == 0);
    app.run(e, &mut slot.game, &slot.models);
    0
}

pub struct App {
    sys: Sys<'static>,
    synth: Option<Synth<'static>>,
    tune: Option<Tune>,
    pub home: Home,
    pub page: Page,
    pub sel: usize,
    /// First row on the screen of a list that is longer than that.
    pub class: u8,
    pub mode: Mode,
    pub code: u32,
    pub digits: u32,
    /// Taken along from the stash.
    pub taken: [Option<usize>; 2],
    pub map: bool,
    /// Of the last descent: how it ended and what it brought.
    pub end: pages::End,
    pub sheet: bool,
    held: u32,
    press: [bool; 3],
    cam: (i32, i32),
    pub time: i32,
    left: i32,
    /// When the page of a question came up: a key that was meant for a foe does not answer it.
    pub opened: i32,
    quit: bool,
    pub fps: i32,
}

impl App {
    fn new(sys: Sys<'static>) -> App {
        let home = Home::load(&sys);
        let class = home.class & 1;
        let page = if home.helped { Page::Title } else { Page::Help };
        App {
            synth: Synth::open(sys, RATE).ok(), sys, tune: None, home, page, sel: 0, class, mode: Mode::Free, code: 0, digits: 0, taken: [None; 2], map: false,
            end: pages::End::default(), sheet: false, held: 0, press: [false; 3], cam: (0, 0), time: 0, left: 0, opened: -1000, quit: false, fps: 0,
        }
    }

    fn run(&mut self, e: &mut Engine, g: &mut Game, m: &view::Models) {
        let mut last = self.sys.millis();
        let (mut frames, mut since) = (0, last);
        while !self.quit {
            // no more pictures than are of use: the battery thanks. The picture itself is sent in here too.
            let spare = FRAME_MS.saturating_sub(self.sys.millis().wrapping_sub(last));
            let mut wait = spare;
            while let Some(ev) = self.sys.poll_event(core::mem::take(&mut wait)) {
                match ev.kind {
                    EV_QUIT => return self.leave(),
                    EV_KEY_DOWN if ev.key == key::END => return self.leave(),
                    EV_KEY_DOWN => {
                        self.held |= 1 << (ev.key & 31);
                        self.key(ev.key, e, g);
                    }
                    EV_KEY_UP => self.held &= !(1 << (ev.key & 31)),
                    _ => {}
                }
            }
            let now = self.sys.millis();
            let dt = (now.wrapping_sub(last) as i32).clamp(0, 100);
            last = now;
            self.time = self.time.wrapping_add(dt) & 0x3fff_ffff;
            if self.page == Page::Run {
                self.play(g, dt);
            }
            self.music(g);
            self.show(e, g, m);
            frames += 1;
            if now.wrapping_sub(since) >= 1000 {
                (self.fps, frames, since) = (frames, 0, now);
            }
        }
        self.leave();
    }

    /// The descent goes on from the top of its floor next time.
    fn leave(&mut self) {
        self.home.store(&self.sys);
    }

    fn play(&mut self, g: &mut Game, dt: i32) {
        self.left += dt;
        let down = |k: u16| self.held >> k & 1;
        let digit = |n: u16| down(key::DIGIT0 + n);
        let x = (down(key::RIGHT) | digit(6) | digit(3) | digit(9)) as i32 - (down(key::LEFT) | digit(4) | digit(1) | digit(7)) as i32;
        let z = (down(key::UP) | digit(2) | digit(1) | digit(3)) as i32 - (down(key::DOWN) | digit(8) | digit(7) | digit(9)) as i32;
        let hit = down(key::OK) | digit(5) != 0;
        while self.left >= TICK {
            self.left -= TICK;
            let p = core::mem::take(&mut self.press);
            g.tick(Input { x, z, hit, skill: [p[0], p[1]], drink: p[2] });
            if g.ask != Ask::Nothing {
                self.left = 0;
                break;
            }
        }
        self.effects(g);
        self.sel = match g.ask {
            Ask::Nothing => return,
            _ => 0,
        };
        self.opened = self.time;
        self.page = match g.ask {
            Ask::Level => Page::Gift,
            Ask::Gate => Page::Gate,
            _ => {
                self.finish(g, false);
                Page::End
            }
        };
    }

    fn effects(&mut self, g: &mut Game) {
        let all = core::mem::take(&mut g.heard);
        if all & heard::DEATH != 0 {
            self.tune = None;
            if let Some(s) = &mut self.synth {
                s.stop(MUSIC);
            }
        }
        self.effect(all);
    }
    fn effect(&mut self, all: u32) {
        if self.home.sound & 3 == 2 {
            return;
        }
        if let (Some(s), Some(f)) = (&mut self.synth, sound::EFFECTS.iter().find(|e| all & e.0 != 0)) {
            let _ = s.effect(f.1);
        }
    }

    fn music(&mut self, g: &Game) {
        let want = match self.page {
            _ if self.home.sound & 3 != 0 => None,
            Page::Run | Page::Bag | Page::Gift | Page::Gate | Page::Pause => {
                Some(if g.boss.is_some_and(|b| g.mobs.iter().any(|m| m.kind == b && m.act != game::Act::Sleep)) { Tune::Guard } else { Tune::Deep })
            }
            Page::End => None,
            _ => Some(Tune::Camp),
        };
        let Some(s) = &mut self.synth else { return };
        if want != self.tune {
            self.tune = want;
            match want {
                // without its music the game goes on
                Some(t) => {
                    s.volume(MUSIC, MUSIC_VOLUME);
                    let _ = s.music(t.file(), true);
                }
                None => s.stop(MUSIC),
            }
        }
        if self.sys.system_volume(0) == Some(0) { s.quiet() } else { let _ = s.pump(); }
    }

    fn show(&mut self, e: &mut Engine, g: &mut Game, m: &view::Models) {
        let below = self.page.is_below();
        let mut numbers = [(0, 0, 0, 0); 14];
        let mut n = 0;
        if below {
            view::frame(e, m, g, &mut self.cam);
            for f in g.numbers.iter() {
                if let Some((x, y)) = e.to_screen([f.p[0], f.p[1] + f.age * 55, f.p[2]]) {
                    numbers[n] = (x, y, f.n, f.color);
                    n += 1;
                }
            }
        } else {
            let worn = self.dressed();
            view::camp(e, m, self.class, &worn, self.time);
        }
        let sys = self.sys;
        let me = &*self;
        e.present_with(&sys, &mut |y0, rows, stride| {
            let mut p = pen::Pen { y0: y0 as i32, rows, stride };
            if me.page == Page::Run {
                me.over_dungeon(&mut p, g, &numbers[..n]);
            }
            me.paint(&mut p, g);
        });
    }

    /// Who stands by the fire: in what was chosen from the stash.
    fn dressed(&self) -> [Option<Item>; SLOTS] {
        let mut worn = [None; SLOTS];
        for i in self.taken.iter().flatten().filter_map(|&t| self.home.stash[t]) {
            worn[i.slot as usize] = Some(i);
        }
        worn
    }

    // ---- a descent begins and ends

    fn begin(&mut self, g: &mut Game) {
        let wall = self.sys.ui().and_then(|u| u.wall_seconds()).unwrap_or(0);
        let day = (wall / 86_400) as u32;
        let seed = match self.mode {
            Mode::Free => Rng::new(self.sys.millis(), wall as u32).next() % 1_000_000,
            Mode::Daily => 1_000_000 + day,
            Mode::Code => self.code,
        };
        let mut h = Hero::new(self.class, self.mode, seed);
        h.day = day;
        if self.mode == Mode::Free {
            let u = self.home.upgrades;
            h.pool = self.home.pool();
            h.vow = self.home.vow;
            h.extra_life = u[0] as i32 * 8;
            h.extra_potions = u[1] as i32;
            h.potions += h.extra_potions;
            for t in core::mem::take(&mut self.taken).into_iter().flatten() {
                if let Some(i) = self.home.stash[t].take() {
                    h.worn[i.slot as usize] = Some(i);
                }
            }
            (h.level, h.due) = (1 + u[2] as i32, u[2] as i32);
            h.hp = h.stats().life;
        }
        self.home.runs += 1;
        self.home.class = self.class;
        self.enter(g, h);
    }

    fn enter(&mut self, g: &mut Game, h: Hero) {
        g.enter(h);
        if h.level > 1 && h.floor == 1 {
            g.hero.hp = g.stats.life;
        }
        (self.cam, self.page, self.left, self.press) = ((g.x, g.z), Page::Run, 0, [false; 3]);
        self.home.run = Some(g.hero);
        self.home.store(&self.sys);
    }

    /// Dead, or home with the treasure.
    fn finish(&mut self, g: &Game, alive: bool) {
        let h = &g.hero;
        let home = &mut self.home;
        let keep = if alive { 100 } else { 30 + home.upgrades[3] as i32 * 10 };
        let mut end = pages::End { alive, hero: *h, gold: h.gold * keep / 100, sold: 0, best: h.score() > home.best_score };
        home.gold += end.gold;
        home.kills += h.kills;
        home.best_score = home.best_score.max(h.score());
        let b = &mut home.best_floor[h.class as usize & 1];
        *b = (*b).max(h.floor);
        if h.won {
            home.wins += 1;
            if h.mode == Mode::Free && h.vow == home.best_vow {
                home.best_vow = (home.best_vow + 1).min(10);
            }
        }
        if h.mode == Mode::Daily {
            if home.day != h.day {
                (home.day, home.day_score) = (h.day, 0);
            }
            home.day_score = home.day_score.max(h.score());
        }
        if alive {
            for i in h.worn.iter().chain(&h.bag).flatten() {
                end.sold += put_away(&mut home.stash, *i);
            }
            home.gold += end.sold;
        }
        home.run = None;
        home.store(&self.sys);
        self.end = end;
    }

    pub fn may_take(&self) -> usize {
        1 + self.home.upgrades[4] as usize
    }
}

/// Into the stash; if there is no room the least worthy thing is sold. Returns the money for it.
fn put_away(stash: &mut [Option<Item>], i: Item) -> i32 {
    if let Some(p) = stash.iter_mut().find(|s| s.is_none()) {
        *p = Some(i);
        return 0;
    }
    let Some(p) = stash.iter_mut().min_by_key(|s| s.map_or(0, |i| i.worth())) else { return 0 };
    let old = p.map_or(0, |o| o.worth());
    if old >= i.worth() {
        return i.worth();
    }
    *p = Some(i);
    old
}

const _: () = assert!(BAG == 12 && SLOTS == 6);

/// What a note says, and its colour.
pub(crate) fn note(n: Note) -> Option<(text::Line, u16)> {
    use text::Line;
    let l = |t, c| Some((Line::new().t(t), c));
    match n {
        Note::None => None,
        Note::Item(i) => Some((text::item_name(&i), pages::rarity(i.rarity))),
        Note::BagFull => l(["The bag is full", "Рюкзак повний"], pen::RED),
        Note::Dark => l(["The ember is out. The Shade comes", "Жарина згасла. Іде Тінь"], pen::RED),
        Note::Guarded => l(["The gate is guarded", "Браму стережуть"], pen::RED),
        Note::GuardDead => l(["The way is free", "Шлях вільний"], pen::GOLD),
        Note::Mimic => l(["The chest has teeth!", "Скриня має зуби!"], pen::RED),
        Note::Phoenix => l(["You rise from the ashes", "Ви повстали з попелу"], pen::FLAME),
        Note::Heart => l(["The night is broken!", "Ніч переможено!"], pen::GOLD),
    }
}
