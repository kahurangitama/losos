//! What is written over the dungeon and over the camp, and what the keys do there.
use crate::game::{mob, omen, power, Game, Hero, Mode, Thing, KINDS as MOBS, LOCKED, MAGE, ONE, POWERS, SKILL_COOL, SKILL_COST};
use crate::item::{Item, BAG, SLOTS};
use crate::map::{xz, CELLS, N};
use crate::pen::*;
use crate::save::{Home, STASH};
use crate::text::{self, tr, Line, T};
use crate::{note, view, App};
use sc_3d::Engine;
use sc_sdk::{key, rgb};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Title,
    Class,
    Heirloom,
    Code,
    Home,
    Stash,
    Help,
    Run,
    Bag,
    Gift,
    Gate,
    Pause,
    End,
}
impl Page {
    pub fn is_below(self) -> bool {
        matches!(self, Page::Run | Page::Bag | Page::Gift | Page::Gate | Page::Pause | Page::End)
    }
}

#[derive(Clone, Copy)]
pub struct End {
    pub alive: bool,
    pub hero: Hero,
    pub gold: i32,
    pub sold: i32,
    pub best: bool,
}
impl Default for End {
    fn default() -> Self {
        End { alive: false, hero: Hero::new(0, Mode::Free, 0), gold: 0, sold: 0, best: false }
    }
}

/// In the byte of the sound setting: a picture of half the size. (4 was "sharp" in 1.0, when the small one was the usual.)
pub const QUICK: u8 = 8;

pub fn rarity(r: u8) -> u16 {
    let c = view::RARITY[r as usize & 3];
    rgb(c[0], c[1], c[2])
}

/// Name, what it does, how often, price of the first; each further one costs as much more.
const UPGRADES: [(T, T, u8, i32); 5] = [
    (["Hardy", "Загартування"], ["+8 life at the start", "+8 здоров'я на початку"], 5, 80),
    (["Belt", "Пояс"], ["One potion more, and room for it", "На одне зілля більше, і місце для нього"], 2, 150),
    (["Training", "Вишкіл"], ["Begin a level higher, with a gift", "Починати на рівень вище, з даром"], 2, 300),
    (["Will", "Заповіт"], ["+10% of the gold survives your death", "+10% золота переживе вашу смерть"], 3, 120),
    (["Family", "Родина"], ["Take two heirlooms along", "Брати із собою дві спадкові речі"], 1, 400),
];
const GIFT_PRICE: i32 = 250;
/// Vow, upgrades, bought gifts.
const HOME_ROWS: usize = 2 + UPGRADES.len() + 8;

fn locked(n: usize) -> u8 {
    (0..32u8).filter(|p| LOCKED >> p & 1 != 0).nth(n).unwrap_or(0)
}
fn price(h: &Home, k: usize) -> Option<i32> {
    let (_, _, most, first) = UPGRADES[k];
    (h.upgrades[k] < most).then_some(first * (h.upgrades[k] as i32 + 1))
}

/// Entries of the title.
#[derive(Clone, Copy, PartialEq)]
enum Go {
    On,
    New,
    Daily,
    Code,
    Home,
    Help,
}
const TITLE: [(Go, T); 6] = [
    (Go::On, ["Go on", "Продовжити"]),
    (Go::New, ["New descent", "Новий спуск"]),
    (Go::Daily, ["Descent of the day", "Спуск дня"]),
    (Go::Code, ["By a friend's code", "За кодом друга"]),
    (Go::Home, ["Home", "Домівка"]),
    (Go::Help, ["How to play", "Як грати"]),
];

fn step(sel: usize, k: u16, n: usize) -> usize {
    match k {
        key::UP => (sel + n - 1) % n,
        key::DOWN => (sel + 1) % n,
        _ => sel,
    }
}
fn is_ok(k: u16) -> bool {
    k == key::OK || k == key::DIGIT0 + 5
}

impl App {
    fn title(&self) -> &'static [(Go, T)] {
        &TITLE[self.home.run.is_none() as usize..]
    }
    fn go(&mut self, p: Page) {
        (self.page, self.sel) = (p, 0);
    }
    /// Things in the stash this class can carry.
    fn heirlooms(&self) -> impl Iterator<Item = usize> + '_ {
        (0..STASH).filter(|&i| self.home.stash[i].is_some_and(|t| t.fits(self.class)))
    }

    pub fn key(&mut self, k: u16, e: &mut Engine, g: &mut Game) {
        // digits lead through the menus too
        let k = if self.page != Page::Code && self.page != Page::Run {
            match k.wrapping_sub(key::DIGIT0) { 2 => key::UP, 8 => key::DOWN, 4 => key::LEFT, 6 => key::RIGHT, _ => k }
        } else {
            k
        };
        let back = k == key::SOFT_R;
        if matches!(self.page, Page::Gift | Page::Gate | Page::End) && self.time - self.opened < 600 {
            return;
        }
        match self.page {
            Page::Title => {
                self.sel = step(self.sel, k, self.title().len());
                if back {
                    self.quit = true;
                }
                if !is_ok(k) {
                    return;
                }
                match self.title()[self.sel].0 {
                    Go::On => {
                        if let Some(h) = self.home.run {
                            self.class = h.class;
                            self.enter(g, h);
                        }
                    }
                    Go::New => (self.mode, self.page) = (crate::Mode::Free, Page::Class),
                    Go::Daily => (self.mode, self.page) = (crate::Mode::Daily, Page::Class),
                    Go::Code => {
                        (self.mode, self.code, self.digits) = (crate::Mode::Code, 0, 0);
                        self.go(Page::Code);
                    }
                    Go::Home => self.go(Page::Home),
                    Go::Help => self.go(Page::Help),
                }
                self.taken = [None; 2];
            }
            Page::Code => match k {
                key::SOFT_R if self.digits > 0 => (self.code, self.digits) = (self.code / 10, self.digits - 1),
                key::SOFT_R => self.go(Page::Title),
                key::OK if self.digits > 0 => self.page = Page::Class,
                k if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) && self.digits < 6 => (self.code, self.digits) = (self.code * 10 + (k - key::DIGIT0) as u32, self.digits + 1),
                _ => {}
            },
            Page::Class => {
                if matches!(k, key::LEFT | key::RIGHT | key::UP | key::DOWN) {
                    self.class ^= 1;
                }
                if back {
                    self.go(Page::Title);
                }
                if is_ok(k) {
                    self.taken = [None; 2];
                    if self.mode == Mode::Free && self.heirlooms().next().is_some() { self.go(Page::Heirloom) } else { self.begin(g) }
                }
            }
            Page::Heirloom => {
                let n = self.heirlooms().count() + 1;
                self.sel = step(self.sel, k, n);
                if back {
                    self.page = Page::Class;
                }
                if is_ok(k) {
                    if self.sel == 0 {
                        return self.begin(g);
                    }
                    let t = self.heirlooms().nth(self.sel - 1);
                    let slot = |t: Option<usize>| t.and_then(|t| self.home.stash[t]).map(|i| i.slot);
                    if let Some(p) = self.taken.iter().position(|o| *o == t) {
                        self.taken[p] = None;
                    } else if let Some(p) = self.taken.iter().position(|o| o.is_some() && slot(*o) == slot(t)) {
                        self.taken[p] = t; // one of a sort
                    } else {
                        let p = (0..self.may_take()).find(|p| self.taken[*p].is_none()).unwrap_or(0);
                        self.taken[p] = t;
                    }
                }
            }
            Page::Home => self.home_key(k),
            Page::Stash => {
                self.sel = grid(self.sel, k);
                if back {
                    (self.page, self.sel) = (Page::Home, 1);
                    self.home.store(&self.sys);
                }
                if k == key::POUND {
                    if let Some(i) = self.home.stash[self.sel].take() {
                        self.home.gold += i.worth();
                        self.effect(crate::heard::GOLD);
                    }
                }
            }
            Page::Help => {
                if is_ok(k) || k == key::RIGHT || k == key::DOWN {
                    self.sel += 1;
                }
                if (k == key::LEFT || k == key::UP) && self.sel > 0 {
                    self.sel -= 1;
                }
                if back || self.sel >= text::HELP.len() {
                    self.home.helped = true;
                    self.go(Page::Title);
                }
            }
            Page::Run => match k {
                key::STAR => self.press[0] = true,
                key::POUND => self.press[1] = true,
                key::DIGIT0 => self.press[2] = true,
                key::SOFT_L => {
                    self.sheet = false;
                    // to the first thing in the bag that is better than what is worn
                    self.page = Page::Bag;
                    self.sel = (0..BAG).find(|&b| g.hero.bag[b].is_some_and(|i| i.fits(g.hero.class) && g.hero.worn[i.slot as usize].is_none_or(|w| w.worth() < i.worth()))).map_or(SLOTS, |b| b + SLOTS);
                }
                key::SOFT_R => self.map = !self.map,
                key::CALL => self.go(Page::Pause),
                _ => {}
            },
            Page::Bag => {
                self.sel = grid(self.sel, k);
                match k {
                    key::STAR => self.sheet = !self.sheet,
                    key::SOFT_R | key::SOFT_L => self.page = Page::Run,
                    key::POUND if self.sel >= SLOTS => {
                        g.burn(self.sel - SLOTS);
                        self.effects(g);
                    }
                    k if is_ok(k) => {
                        if self.sel < SLOTS {
                            g.take_off(self.sel);
                        } else {
                            g.change(self.sel - SLOTS);
                        }
                        self.effects(g);
                    }
                    _ => {}
                }
            }
            Page::Gift => {
                let gifts = g.gifts();
                self.sel = step(self.sel, k, gifts.iter().flatten().count().max(1));
                if is_ok(k) {
                    g.accept(gifts[self.sel]);
                    self.page = Page::Run;
                    self.press = [false; 3];
                }
            }
            Page::Gate => {
                self.sel = step(self.sel, k, 3);
                if back {
                    g.stay();
                    self.page = Page::Run;
                }
                if is_ok(k) {
                    if self.sel < 2 {
                        let h = g.next(g.omens()[self.sel]);
                        self.enter(g, h);
                    } else {
                        self.finish(g, true);
                        self.go(Page::End);
                    }
                }
            }
            Page::Pause => {
                self.sel = step(self.sel, k, 4);
                if back {
                    self.page = Page::Run;
                }
                if is_ok(k) {
                    match self.sel {
                        0 => self.page = Page::Run,
                        1 => self.turn_sound(),
                        2 => {
                            self.home.sound ^= QUICK;
                            e.set_size(self.home.sound & QUICK != 0);
                        }
                        _ => {
                            self.home.store(&self.sys);
                            self.go(Page::Title);
                        }
                    }
                }
            }
            Page::End => {
                if is_ok(k) || back {
                    self.go(Page::Title);
                }
            }
        }
    }

    fn turn_sound(&mut self) {
        self.home.sound = self.home.sound & QUICK | ((self.home.sound & 3) + 1) % 3;
    }

    fn home_key(&mut self, k: u16) {
        self.sel = step(self.sel, k, HOME_ROWS);
        let ok = is_ok(k);
        if k == key::SOFT_R {
            self.home.store(&self.sys);
            return self.go(Page::Title);
        }
        let h = &mut self.home;
        let pay = |h: &mut Home, n: i32| {
            let can = h.gold >= n;
            if can {
                h.gold -= n;
            }
            can
        };
        let bought = match self.sel {
            0 => {
                match k {
                    key::LEFT => h.vow = (h.vow - 1).max(0),
                    key::RIGHT | key::OK => h.vow = if h.vow < h.best_vow { h.vow + 1 } else if k == key::OK { 0 } else { h.vow },
                    _ => {}
                }
                false
            }
            1 => {
                if ok {
                    self.go(Page::Stash);
                }
                return;
            }
            n if n < 2 + UPGRADES.len() => {
                let u = n - 2;
                let yes = ok && price(h, u).is_some_and(|c| pay(h, c));
                h.upgrades[u] += yes as u8;
                yes
            }
            n => {
                let p = locked(n - 2 - UPGRADES.len());
                let yes = ok && h.bought >> p & 1 == 0 && pay(h, GIFT_PRICE);
                h.bought |= (yes as u32) << p;
                yes
            }
        };
        if bought {
            self.effect(crate::heard::LEVEL);
        }
    }

    // ---- over the dungeon

    pub(crate) fn over_dungeon(&self, p: &mut Pen, g: &Game, numbers: &[(i32, i32, i32, u8)]) {
        for &(x, y, n, c) in numbers {
            let l = if c == 4 || c == 3 { Line::new().s("+").n(n) } else { Line::new().n(n) };
            let (f, c) = [(SMALL, INK), (MIDDLE, GOLD), (MIDDLE, RED), (SMALL, GREEN), (SMALL, GOLD)][c as usize % 5];
            p.centre(x, y - 8, f, c, l.as_str());
        }
        let h = &g.hero;
        // life and ember
        bar(p, 6, 6, 104, 13, h.hp, g.stats.life, RED);
        p.centre(58, 5, SMALL, INK, Line::new().n(h.hp).s("/").n(g.stats.life).as_str());
        let low = h.ember < 200 && g.time / 250 % 2 == 0;
        p.icon(5, 21, 1, &FIRE, FLAME);
        bar(p, 20, 23, 90, 7, h.ember, crate::game::EMBER, if low { INK } else { FLAME });
        // floor and gold
        p.icon(222, 5, 1, &COIN, GOLD);
        let gold = Line::new().n(h.gold);
        p.carved(219 - width(MIDDLE, gold.as_str()), 3, MIDDLE, GOLD, gold.as_str());
        let floor = Line::new().t(["Depth ", "Глибина "]).n(h.floor);
        p.carved(234 - width(SMALL, floor.as_str()), 20, SMALL, SOFT, floor.as_str());
        // skills and potions
        for k in 0..2 {
            let x = 172 + k as i32 * 32;
            let can = h.ember >= SKILL_COST[k];
            p.veil(x, 286, 28, 28, BOARD, 11);
            p.frame(x, 286, 28, 28, if g.cool[k] == 0 && can { GOLD } else { EDGE });
            p.centre(x + 14, 291, MIDDLE, if can { INK } else { SOFT }, ["*", "#"][k]);
            let part = 26 * g.cool[k] / SKILL_COOL[k];
            p.veil(x + 1, 313 - part, 26, part, 0, 10);
        }
        p.veil(132, 286, 34, 28, BOARD, 11);
        p.frame(132, 286, 34, 28, if h.potions > 0 { RED } else { EDGE });
        p.icon(135, 294, 1, &POTION, RED);
        p.text(150, 291, MIDDLE, INK, Line::new().n(h.potions).as_str());
        let l = Line::new().t(["Level ", "Рівень "]).n(h.level);
        p.carved(6, 300, SMALL, SOFT, l.as_str());
        let room = h.bag.iter().filter(|b| b.is_some()).count() as i32;
        p.carved(6, 285, SMALL, if room == BAG as i32 { RED } else { SOFT }, Line::new().t(["Bag ", "Рюкзак "]).n(room).s("/").n(BAG as i32).as_str());
        bar(p, 0, 317, 240, 3, h.xp, h.next_level(), BLUE);
        if let Some(b) = g.boss.and_then(|b| g.mobs.iter().find(|m| m.kind == b && m.act != crate::game::Act::Sleep)) {
            p.centre(120, 38, SMALL, INK, tr(text::BOSSES[(b.kind - mob::KING) as usize % 3]));
            bar(p, 40, 54, 160, 7, b.hp, b.max, rgb(190, 50, 200));
        }
        if self.map {
            self.plan(p, g);
        } else {
            if g.time < 2600 {
                let n = text::OMENS[h.omen as usize % 10].0;
                p.centre(120, 84, LARGE, INK, Line::new().t(["Depth ", "Глибина "]).n(h.floor).as_str());
                if h.floor > 1 {
                    p.centre(120, 110, MIDDLE, FLAME, tr(n));
                }
            } else if g.note_age < 2600 {
                if let Some((l, c)) = note(g.note) {
                    p.centre(120, 70, MIDDLE, c, l.as_str());
                }
            }
        }
    }

    fn plan(&self, p: &mut Pen, g: &Game) {
        const K: i32 = 4;
        let (x0, y0) = (48, 92);
        p.veil(x0 - 3, y0 - 3, N as i32 * K + 6, N as i32 * K + 6, 0, 7);
        let mut dot = |c: usize, color: u16, big: i32| {
            let (x, z) = xz(c);
            // far is up
            p.rect(x0 + x * K - big, y0 + (N as i32 - 1 - z) * K - big, K + 2 * big, K + 2 * big, color);
        };
        for c in 0..CELLS {
            match view::plan(g, c) {
                1 => dot(c, rgb(120, 100, 84), 0),
                2 => dot(c, rgb(52, 44, 50), 0),
                _ => {}
            }
        }
        let scent = g.hero.has(power::SCENT);
        for q in g.props.iter().filter(|q| !q.gone && (g.map.seen[q.cell as usize] > 0 || scent)) {
            match q.what {
                Thing::Gate => dot(q.cell as usize, GREEN, 1),
                Thing::Chest { open: false, .. } => dot(q.cell as usize, GOLD, 0),
                Thing::Brazier { lit: false } if g.map.seen[q.cell as usize] > 0 => dot(q.cell as usize, FLAME, 0),
                _ => {}
            }
        }
        for m in g.mobs.iter().filter(|m| g.map.is_open(m.x >> 16, m.z >> 16)) {
            let c = crate::map::at(m.x >> 16, m.z >> 16);
            if g.map.seen[c] & 2 != 0 {
                dot(c, RED, 0);
            }
        }
        dot(g.cell(), INK, 1);
    }

    // ---- pages

    pub(crate) fn paint(&self, p: &mut Pen, g: &Game) {
        match self.page {
            Page::Run => {}
            Page::Title => {
                p.centre(120, 12, LARGE, FLAME, tr(text::TITLE));
                let y = 292 - self.title().len() as i32 * 20;
                p.board(20, y, 200, 8 + self.title().len() as i32 * 20);
                for (i, (_, t)) in self.title().iter().enumerate() {
                    row(p, 24, y + 4 + i as i32 * 20, 192, i == self.sel, tr(*t), None);
                }
                foot(p, tr(["Choose", "Вибрати"]), tr(["Exit", "Вийти"]));
            }
            Page::Class => {
                p.centre(120, 12, LARGE, FLAME, tr(text::CLASSES[self.class as usize]));
                p.text(8, 90, LARGE, INK, "<");
                p.right(232, 90, LARGE, INK, ">");
                p.board(8, 206, 224, 86);
                p.lines(16, 212, 208, SMALL, INK, tr(text::CLASS_ABOUT[self.class as usize]));
                let l = match self.mode {
                    Mode::Free => Line::new().t(["Deepest: ", "Найглибше: "]).n(self.home.best_floor[self.class as usize]),
                    Mode::Daily => Line::new().t(["Same for all today. Best: ", "Сьогодні в усіх однакове. Рекорд: "]).n(self.home.day_score),
                    Mode::Code => Line::new().t(["Code ", "Код "]).n(self.code as i32),
                };
                p.text(16, 272, SMALL, GOLD, l.as_str());
                foot(p, tr(["Go", "Вирушити"]), tr(["Back", "Назад"]));
            }
            Page::Code => {
                p.board(20, 176, 200, 100);
                p.lines(30, 184, 180, SMALL, INK, tr(["The same dungeon as a friend's: type the code from his pause page.", "Те саме підземелля, що в друга: введіть код із його сторінки паузи."]));
                let l = if self.digits == 0 { Line::new().s("_") } else { Line::new().n(self.code as i32).s("_") };
                p.centre(120, 244, LARGE, GOLD, l.as_str());
                foot(p, "OK", tr(["Back", "Назад"]));
            }
            Page::Heirloom => {
                p.board(8, 156, 224, 142);
                p.text(16, 160, SMALL, SOFT, tr(["Take along. You may lose it!", "Взяти із собою. Може пропасти!"]));
                let n = self.heirlooms().count() + 1;
                let first = self.sel.saturating_sub(2).min(n.saturating_sub(4));
                for (k, i) in (first..n).take(4).enumerate() {
                    let y = 178 + k as i32 * 19;
                    if i == 0 {
                        row(p, 12, y, 216, self.sel == 0, tr(["Go down", "Вирушити"]), None);
                    } else if let Some((t, thing)) = self.heirlooms().nth(i - 1).and_then(|t| Some((t, self.home.stash[t]?))) {
                        row(p, 12, y, 216, i == self.sel, "", None);
                        let mark = self.taken.contains(&Some(t));
                        p.text(18, y + 1, SMALL, GOLD, if mark { "+" } else { "" });
                        p.text(30, y + 1, SMALL, rarity(thing.rarity), text::item_name(&thing).as_str());
                    }
                }
                if let Some(i) = self.sel.checked_sub(1).and_then(|k| self.heirlooms().nth(k)).and_then(|t| self.home.stash[t]) {
                    let mut l = text::main_line(&i).unwrap_or(Line::new());
                    if let Some(a) = i.affixes().next() {
                        l = if l.as_str().is_empty() { l } else { l.s(", ") }.s(text::affix_line(a).as_str());
                    }
                    p.lines(16, 258, 208, SMALL, INK, l.as_str());
                }
                foot(p, tr(["Choose", "Вибрати"]), tr(["Back", "Назад"]));
            }
            Page::Home => self.paint_home(p),
            Page::Stash => {
                p.board(4, 6, 232, 292);
                p.text(12, 10, MIDDLE, INK, tr(["Stash", "Скриня"]));
                p.icon(222 - 12, 13, 1, &COIN, GOLD);
                p.right(206, 10, MIDDLE, GOLD, Line::new().n(self.home.gold).as_str());
                for (i, t) in self.home.stash.iter().enumerate() {
                    slot(p, i, 34 + i as i32 / 6 * 37, t.as_ref(), i == self.sel, None);
                }
                if let Some(i) = &self.home.stash[self.sel] {
                    let y = describe(p, i, 150);
                    p.text(12, y + 4, SMALL, GOLD, Line::new().t(["#: sell for ", "#: продати за "]).n(i.worth()).as_str());
                } else {
                    p.lines(12, 152, 216, SMALL, SOFT, tr(["Here lies what you carried out alive. One thing you may take along on the next descent.", "Тут лежить те, що ви винесли живим. Одну річ можна взяти в наступний спуск."]));
                }
                foot(p, "", tr(["Back", "Назад"]));
            }
            Page::Help => {
                p.centre(120, 12, LARGE, FLAME, tr(text::TITLE));
                p.board(8, 168, 224, 128);
                p.lines(18, 176, 204, MIDDLE, INK, tr(text::HELP[self.sel.min(4)]));
                foot(p, Line::new().t(["Next ", "Далі "]).n(self.sel as i32 + 1).s("/").n(text::HELP.len() as i32).as_str(), tr(["Skip", "Пропустити"]));
            }
            Page::Bag => self.paint_bag(p, g),
            Page::Gift => {
                p.veil(0, 0, 240, 320, 0, 8);
                p.centre(120, 30, LARGE, GOLD, Line::new().t(["Level ", "Рівень "]).n(g.hero.level - g.hero.due + 1).as_str());
                p.centre(120, 56, SMALL, INK, tr(["Choose a gift", "Виберіть дар"]));
                for (i, o) in g.gifts().iter().enumerate() {
                    let y = 78 + i as i32 * 72;
                    match o {
                        Some(o) => gift(p, y, i == self.sel, *o, &g.hero),
                        None if i == 0 => {
                            p.board(8, y, 224, 66);
                            p.text(18, y + 8, MIDDLE, INK, tr(["+10 life", "+10 здоров'я"]));
                        }
                        None => {}
                    }
                }
                foot(p, tr(["Take", "Взяти"]), "");
            }
            Page::Gate => {
                p.veil(0, 0, 240, 320, 0, 8);
                p.centre(120, 34, LARGE, INK, tr(["The gate", "Брама"]));
                let omens = g.omens();
                for i in 0..3 {
                    let y = 68 + i * 74;
                    card(p, y, 68, i as usize == self.sel);
                    if i < 2 {
                        let (n, about) = text::OMENS[omens[i as usize] as usize];
                        p.text(18, y + 5, MIDDLE, FLAME, Line::new().t(["Deeper: ", "Глибше: "]).t(n).as_str());
                        p.lines(18, y + 26, 204, SMALL, INK, tr(about));
                    } else {
                        p.text(18, y + 5, MIDDLE, GREEN, tr(["Home with the treasure", "Додому зі скарбом"]));
                        let l = Line::new().t(["Keep all: gold ", "Зберегти все: золота "]).n(g.hero.gold).t([" and your things", " і всі речі"]);
                        p.lines(18, y + 26, 204, SMALL, INK, l.as_str());
                    }
                }
                if (g.hero.floor + 1) % crate::game::GUARD == 0 {
                    p.centre(120, 290, SMALL, RED, tr(["Somebody guards the next floor", "Наступну глибину хтось стереже"]));
                }
                foot(p, "OK", tr(["Stay", "Лишитися"]));
            }
            Page::Pause => {
                p.veil(0, 0, 240, 320, 0, 8);
                p.board(20, 90, 200, 142);
                p.centre(120, 96, MIDDLE, INK, tr(["Pause", "Пауза"]));
                let sound = [["Sound: all", "Звук: усе"], ["Sound: effects", "Звук: лише ефекти"], ["Sound: off", "Звук: вимкнено"]][(self.home.sound & 3) as usize % 3];
                let picture = if self.home.sound & QUICK == 0 { ["Picture: best", "Картинка: найкраща"] } else { ["Picture: fast", "Картинка: швидка"] };
                for (i, t) in [["Go on", "Продовжити"], sound, picture, ["To the title", "На початок"]].iter().enumerate() {
                    row(p, 24, 120 + i as i32 * 20, 192, i == self.sel, tr(*t), None);
                }
                let l = Line::new().t(["Code ", "Код "]).n(g.hero.seed as i32).s("   ").n(self.fps).s(" FPS");
                p.centre(120, 206, SMALL, SOFT, if g.hero.mode == Mode::Daily { tr(["Descent of the day", "Спуск дня"]) } else { l.as_str() });
                p.centre(120, 238, SMALL, SOFT, tr(["Leaving, you begin this floor anew", "Вихід почне глибину спочатку"]));
                foot(p, "OK", tr(["Back", "Назад"]));
            }
            Page::End => {
                let (e, h) = (&self.end, &self.end.hero);
                p.veil(0, 0, 240, 320, 0, 8);
                let (t, c) = if e.alive { (["Home alive!", "Живим додому!"], GREEN) } else { (["The ember is out", "Жарина згасла"], RED) };
                p.centre(120, 40, LARGE, c, tr(t));
                if h.won {
                    p.centre(120, 66, MIDDLE, GOLD, tr(["The night is broken!", "Ніч переможено!"]));
                }
                p.board(16, 90, 208, 178);
                let time = Line::new().n(h.seconds / 60).s(if h.seconds % 60 < 10 { ":0" } else { ":" }).n(h.seconds % 60);
                let rows: [(T, Line); 7] = [
                    (["Depth", "Глибина"], Line::new().n(h.floor)),
                    (["Level", "Рівень"], Line::new().n(h.level)),
                    (["Slain", "Вбито"], Line::new().n(h.kills)),
                    (["Time", "Час"], time),
                    (["Gold brought home", "Золота додому"], Line::new().n(e.gold)),
                    (["For things sold", "За продані речі"], Line::new().n(e.sold)),
                    (["Score", "Рахунок"], Line::new().n(h.score())),
                ];
                for (i, (t, l)) in rows.iter().enumerate() {
                    let y = 98 + i as i32 * 21;
                    p.text(26, y, MIDDLE, if i == 6 { GOLD } else { INK }, tr(*t));
                    p.right(214, y, MIDDLE, if i == 6 { GOLD } else { INK }, l.as_str());
                }
                if e.best {
                    p.centre(120, 248, SMALL, FLAME, tr(["A new record!", "Новий рекорд!"]));
                }
                foot(p, tr(["Go on", "Далі"]), "");
            }
        }
    }

    fn paint_home(&self, p: &mut Pen) {
        let h = &self.home;
        p.board(4, 6, 232, 292);
        p.text(12, 10, MIDDLE, INK, tr(["Home", "Домівка"]));
        p.icon(210, 13, 1, &COIN, GOLD);
        p.right(206, 10, MIDDLE, GOLD, Line::new().n(h.gold).as_str());
        let l = Line::new().t(["Descents ", "Спусків "]).n(h.runs).t([", wins ", ", перемог "]).n(h.wins).t([", record ", ", рекорд "]).n(h.best_score);
        p.text(12, 30, SMALL, SOFT, l.as_str());
        let first = self.sel.saturating_sub(5).min(HOME_ROWS - 10);
        for (k, n) in (first..HOME_ROWS).take(10).enumerate() {
            let y = 48 + k as i32 * 19;
            let (name, right) = match n {
                0 => (Line::new().t(["Vow of night", "Обітниця ночі"]), Line::new().s("< ").n(h.vow).s(" >")),
                1 => (Line::new().t(["Stash", "Скриня"]), Line::new().n(h.stash.iter().flatten().count() as i32).s("/").n(STASH as i32)),
                n if n < 2 + UPGRADES.len() => {
                    let u = &UPGRADES[n - 2];
                    let has = h.upgrades[n - 2];
                    (Line::new().t(u.0).s(" ").n(has as i32).s("/").n(u.2 as i32), price(h, n - 2).map_or(Line::new().s("+"), |c| Line::new().n(c)))
                }
                n => {
                    let g = locked(n - 2 - UPGRADES.len());
                    (Line::new().t(["Gift: ", "Дар: "]).t(text::POWERS[g as usize].0), if h.bought >> g & 1 != 0 { Line::new().s("+") } else { Line::new().n(GIFT_PRICE) })
                }
            };
            row(p, 8, y, 224, n == self.sel, name.as_str(), Some(right.as_str()));
        }
        let about = match self.sel {
            0 => ["Each vow: foes 10% stronger, gold +10%, better loot. A victory opens the next one.", "Кожна обітниця: вороги на 10% сильніші, +10% золота, кращий лут. Перемога відкриває наступну."],
            1 => ["What you carried out alive", "Те, що ви винесли живим"],
            n if n < 2 + UPGRADES.len() => UPGRADES[n - 2].1,
            n => text::POWERS[locked(n - 2 - UPGRADES.len()) as usize].1,
        };
        p.lines(12, 246, 216, SMALL, INK, tr(about));
        foot(p, if self.sel > 1 { tr(["Buy", "Купити"]) } else { "OK" }, tr(["Back", "Назад"]));
    }

    fn paint_bag(&self, p: &mut Pen, g: &Game) {
        let h = &g.hero;
        p.board(4, 4, 232, 294);
        if self.sheet {
            return sheet(p, g);
        }
        for i in 0..SLOTS {
            slot(p, i, 10, h.worn[i].as_ref(), self.sel == i, Some(i));
        }
        p.rect(12, 50, 216, 1, EDGE);
        for i in 0..BAG {
            slot(p, i, 54 + i as i32 / 6 * 37, h.bag[i].as_ref(), self.sel == i + SLOTS, None);
            // cannot be used
            if h.bag[i].is_some_and(|t| !t.fits(h.class)) {
                p.veil(12 + i as i32 % 6 * 37, 54 + i as i32 / 6 * 37, 34, 34, 0, 9);
            }
        }
        let bag = self.sel.checked_sub(SLOTS);
        let it = bag.map_or(h.worn[self.sel.min(SLOTS - 1)], |b| h.bag[b]);
        let Some(i) = it else {
            p.lines(12, 134, 216, SMALL, SOFT, tr(["Above is what you wear, below what you carry. OK: put on or take off. *: hero.", "Угорі те, що на вас, нижче рюкзак. OK: одягти або зняти. *: герой."]));
            return foot(p, "", tr(["Back", "Назад"]));
        };
        let mut y = describe(p, &i, 130);
        if bag.is_some() {
            if i.fits(h.class) {
                // what would change
                let mut other = *h;
                other.worn[i.slot as usize] = Some(i);
                let (a, b) = (h.stats(), other.stats());
                let mut x = 12;
                let rate = |s: &crate::game::Stats| s.hit * 10 / s.swing.max(1);
                for (t, d) in [(["damage/s", "шкоди/с"], rate(&b) - rate(&a)), (["life", "здоров'я"], b.life - a.life), (["armour", "броні"], b.armour - a.armour)] {
                    if d != 0 {
                        let l = Line::new().s(if d > 0 { "+" } else { "" }).n(d).s(" ").t(t);
                        x = p.text(x, y + 2, SMALL, if d > 0 { GREEN } else { RED }, l.as_str()) + 8;
                    }
                }
                y += 16;
            } else {
                p.text(12, y + 2, SMALL, RED, tr(["Not for your class", "Не для вашого класу"]));
                y += 16;
            }
            let l = Line::new().t(["#: burn, ember +", "#: спалити, жарина +"]).n(i.heat() / 10).s("%");
            p.text(12, y + 2, SMALL, FLAME, l.as_str());
        }
        foot(p, if bag.is_none() { tr(["Take off", "Зняти"]) } else if i.fits(h.class) { tr(["Put on", "Одягти"]) } else { "" }, tr(["Back", "Назад"]));
    }
}

/// Six in a row.
fn grid(sel: usize, k: u16) -> usize {
    match k {
        key::LEFT => (sel + 17) % 18,
        key::RIGHT => (sel + 1) % 18,
        key::UP => (sel + 12) % 18,
        key::DOWN => (sel + 6) % 18,
        _ => sel,
    }
}

fn bar(p: &mut Pen, x: i32, y: i32, w: i32, h: i32, n: i32, of: i32, c: u16) {
    p.veil(x, y, w, h, 0, 10);
    let l = (w as i64 * n.clamp(0, of.max(1)) as i64 / of.max(1) as i64) as i32;
    p.rect(x, y, l, h, c);
    if h > 4 {
        p.veil(x, y, l, 2, 0xffff, 5);
        p.frame(x - 1, y - 1, w + 2, h + 2, EDGE);
    }
}
fn row(p: &mut Pen, x: i32, y: i32, w: i32, on: bool, s: &str, right: Option<&str>) {
    if on {
        p.rect(x, y, w, 18, PICK);
        p.frame(x, y, w, 18, GOLD);
    }
    p.text(x + 8, y, MIDDLE, if on { GOLD } else { INK }, s);
    if let Some(r) = right {
        p.right(x + w - 8, y, MIDDLE, if on { GOLD } else { SOFT }, r);
    }
}
fn card(p: &mut Pen, y: i32, h: i32, on: bool) {
    p.board(8, y, 224, h);
    if on {
        p.veil(11, y + 3, 218, h - 6, PICK, 9);
        p.frame(8, y, 224, h, GOLD);
    }
}
fn foot(p: &mut Pen, ok: &str, right: &str) {
    p.veil(0, 302, 240, 18, 0, 14);
    p.text(6, 303, SMALL, GOLD, ok);
    p.right(234, 303, SMALL, INK, right);
}
fn gift(p: &mut Pen, y: i32, on: bool, o: u8, h: &Hero) {
    card(p, y, 68, on);
    let (n, about) = text::POWERS[o as usize % POWERS];
    p.text(18, y + 5, MIDDLE, GOLD, tr(n));
    if let Some(k) = text::KINDS.get(o as usize / 4) {
        let l = Line::new().t(k.0).s(" ").n(h.of_kind(o as u32 / 4) as i32).s("/3");
        p.right(222, y + 7, SMALL, [FLAME, BLUE, RED, INK, GOLD][o as usize / 4 % 5], l.as_str());
    }
    p.lines(18, y + 26, 204, SMALL, INK, tr(about));
}
/// A place for a thing; `kind`: what belongs there, if nothing is in it.
fn slot(p: &mut Pen, i: usize, y: i32, t: Option<&Item>, on: bool, kind: Option<usize>) {
    let x = 12 + i as i32 % 6 * 37;
    p.rect(x, y, 34, 34, rgb(22, 16, 22));
    match t {
        Some(t) => {
            p.veil(x, y, 34, 34, rarity(t.rarity), 3);
            p.icon(x + 5, y + 5, 2, thing(t), rarity(t.rarity));
        }
        None => if let Some(k) = kind {
            p.icon(x + 5, y + 5, 2, &THINGS[if k == 0 { 0 } else { 5 + k }], rgb(56, 46, 50));
        },
    }
    p.frame(x, y, 34, 34, if on { INK } else { EDGE });
    if on {
        p.frame(x - 1, y - 1, 36, 36, GOLD);
    }
}
/// Name, kind and qualities; returns where it ended.
fn describe(p: &mut Pen, i: &Item, y: i32) -> i32 {
    let mut y = p.lines(12, y, 216, MIDDLE, rarity(i.rarity), text::item_name(i).as_str());
    let l = Line::new().t(text::RARITIES[i.rarity as usize & 3]).t([", level ", ", рівень "]).n(i.level as i32);
    p.text(12, y, SMALL, SOFT, l.as_str());
    y += 15;
    if let Some(l) = text::main_line(i) {
        p.text(12, y, SMALL, INK, l.as_str());
        y += 14;
    }
    for a in i.affixes() {
        p.text(12, y, SMALL, BLUE, text::affix_line(a).as_str());
        y += 14;
    }
    if i.power > 0 {
        y = p.lines(12, y, 216, SMALL, rarity(3), tr(text::POWERS[i.power as usize - 1].1));
    }
    y
}
/// The hero in numbers, and his powers.
fn sheet(p: &mut Pen, g: &Game) {
    let (h, s) = (&g.hero, &g.stats);
    p.text(12, 8, MIDDLE, INK, Line::new().t(text::CLASSES[h.class as usize & 1]).t([", level ", ", рівень "]).n(h.level).as_str());
    let every = Line::new().n(s.swing / 1000).s(".").n(s.swing / 100 % 10).t([" s", " с"]);
    let rows: [(T, Line); 7] = [
        (["Blow", "Удар"], Line::new().n(s.hit / 100).t([" every ", " кожні "]).s(every.as_str())),
        (["Hard blow", "Влучний удар"], Line::new().n(s.crit).s("% x").n(s.crit_hit / 100).s(".").n(s.crit_hit / 10 % 10)),
        (["Armour", "Броня"], Line::new().n(s.armour).t([", stops ", ", гасить "]).n(100 - 7000 / (70 + s.armour)).s("%")),
        (["Skills", "Уміння"], Line::new().n(s.skill).s("%")),
        (["Gold", "Золото"], Line::new().n(s.gold).s("%")),
        (["Luck", "Удача"], Line::new().s("+").n(s.find).s("%")),
        (["Potions", "Зілля"], Line::new().n(h.potions).s("/").n(h.most_potions())),
    ];
    for (i, (t, l)) in rows.iter().enumerate() {
        p.text(12, 28 + i as i32 * 15, SMALL, SOFT, tr(*t));
        p.right(228, 28 + i as i32 * 15, SMALL, INK, l.as_str());
    }
    p.rect(12, 136, 216, 1, EDGE);
    let all = h.powers();
    let mut n = 0;
    for o in (0..POWERS).filter(|o| all >> o & 1 != 0).take(20) {
        let c = [FLAME, BLUE, RED, INK, GOLD, SOFT][(o / 4).min(5)];
        p.text(12 + n % 2 * 110, 140 + n / 2 * 14, SMALL, c, tr(text::POWERS[o].0));
        n += 1;
    }
    if n == 0 {
        p.text(12, 140, SMALL, SOFT, tr(["No gifts yet", "Дарів ще немає"]));
    }
    // kinds that are awake
    let mut y = 284;
    for k in (0..5).filter(|k| h.awake(*k)) {
        p.text(12, y, SMALL, GREEN, Line::new().t(text::KINDS[k as usize].0).s(": ").t(text::KINDS[k as usize].1).as_str());
        y -= 14;
    }
    foot(p, tr(["*: things", "*: речі"]), tr(["Back", "Назад"]));
}

const _: () = assert!(MOBS.len() == 13 && omen::COUNT == 10 && MAGE == 1 && ONE == 65536);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_is_in_the_font() {
        let mut all = text::everything();
        all.extend(UPGRADES.iter().flat_map(|u| u.0.into_iter().chain(u.1)));
        all.extend(TITLE.iter().flat_map(|t| t.1));
        // and those written in the code of the pages
        for f in [include_str!("pages.rs"), include_str!("lib.rs")] {
            let f = f.split("#[cfg(test)]").next().unwrap();
            all.extend(f.split('"').skip(1).step_by(2).filter(|s| s.chars().any(|c| ('а'..='я').contains(&c))));
        }
        for s in all {
            assert!(s.chars().all(|c| has(c)), "{s}");
        }
    }

    #[test]
    fn texts_fit_their_places() {
        for i in 0..2 {
            for (n, about) in text::POWERS.iter().chain(&text::OMENS) {
                assert!(width(MIDDLE, n[i]) < if about == &text::POWERS[0].1 { 130 } else { 140 }, "{}", n[i]);
                assert!(width(SMALL, about[i]) < 204 * 2 - 40, "{}", about[i]);
            }
            for h in &text::HELP {
                assert!(width(MIDDLE, h[i]) < 204 * 6 + 60, "{}: {}", width(MIDDLE, h[i]), h[i]);
            }
            for u in &UPGRADES {
                assert!(width(SMALL, u.1[i]) < 420);
            }
        }
    }
}
