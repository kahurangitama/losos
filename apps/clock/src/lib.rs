//! Clock: a stopwatch with laps and a countdown timer, on the OS widget toolkit. (An alarm needs the OS to wake the
//! phone and a world-time view needs a wall-clock call in the app API; neither exists yet, see todo.md.)
#![cfg_attr(not(test), no_std)]

use sc_sdk::ui::{align, font, Obj, Ui, WallTime};
use sc_sdk::*;

const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const CARD: u32 = 0x1a2938;

/// Text in a fixed buffer, so formatting needs no allocator.
struct Buf<const N: usize>([u8; N], usize);

impl<const N: usize> Buf<N> {
    fn new() -> Self {
        Buf([0; N], 0)
    }
    fn push(&mut self, s: &str) {
        let n = s.len().min(N - self.1);
        self.0[self.1..self.1 + n].copy_from_slice(&s.as_bytes()[..n]);
        self.1 += n;
    }
    fn two(&mut self, v: u32) {
        self.push(core::str::from_utf8(&[b'0' + (v / 10 % 10) as u8, b'0' + (v % 10) as u8]).unwrap());
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.0[..self.1]).unwrap_or("")
    }
}

/// "MM:SS" and ".CC" (hundredths) of a stopwatch reading. Minutes wrap at 100.
fn stopwatch_text(ms: u32) -> (Buf<5>, Buf<3>) {
    let (mut a, mut b) = (Buf::new(), Buf::new());
    a.two(ms / 60_000);
    a.push(":");
    a.two(ms / 1000 % 60);
    b.push(".");
    b.two(ms / 10 % 100);
    (a, b)
}

/// "MM:SS" of a countdown, rounded up to whole seconds so that it shows 00:01 until it is really over.
fn timer_text(ms: u32) -> Buf<5> {
    let s = ms.div_ceil(1000);
    let mut a = Buf::new();
    a.two(s / 60);
    a.push(":");
    a.two(s % 60);
    a
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Stopwatch,
    Timer,
    World,
}

impl Tab {
    fn next(self, back: bool) -> Tab {
        match (self, back) {
            (Tab::Stopwatch, false) | (Tab::World, true) => Tab::Timer,
            (Tab::Timer, false) | (Tab::Stopwatch, true) => Tab::World,
            _ => Tab::Stopwatch,
        }
    }
}

/// Cities for the world clock: name and offset from UTC in minutes (standard time; daylight saving is not applied).
const CITIES: [(&str, i32); 12] = [
    ("UTC", 0),
    ("London", 0),
    ("Berlin", 60),
    ("Kyiv", 120),
    ("Moscow", 180),
    ("Dubai", 240),
    ("Delhi", 330),
    ("Beijing", 480),
    ("Tokyo", 540),
    ("Sydney", 600),
    ("New York", -300),
    ("Los Angeles", -480),
];

/// `clock` (seconds since 2000-01-01, read as the home city's local time) as the time in `city`.
fn city_time(clock: i64, home: usize, city: usize) -> WallTime {
    WallTime::from_seconds(clock + (CITIES[city].1 - CITIES[home].1) as i64 * 60)
}

const LAPS: usize = 5;

struct Stopwatch {
    /// when it was last started, if it is running
    since: Option<u32>,
    before: u32,
    laps: [u32; LAPS],
    lap_count: usize,
    total_laps: usize,
}

impl Stopwatch {
    fn elapsed(&self, now: u32) -> u32 {
        self.before + self.since.map_or(0, |s| now.wrapping_sub(s))
    }
    fn toggle(&mut self, now: u32) {
        match self.since.take() {
            Some(s) => self.before += now.wrapping_sub(s),
            None => self.since = Some(now),
        }
    }
    fn lap(&mut self, now: u32) {
        let e = self.elapsed(now);
        self.laps.copy_within(0..LAPS - 1, 1);
        self.laps[0] = e;
        self.lap_count = (self.lap_count + 1).min(LAPS);
        self.total_laps += 1;
    }
    fn reset(&mut self) {
        *self = Stopwatch { since: None, before: 0, laps: [0; LAPS], lap_count: 0, total_laps: 0 };
    }
}

struct Timer {
    /// the countdown as typed: up to four digits, MMSS
    digits: u32,
    /// the end, if it is running
    until: Option<u32>,
    /// what is left while paused
    left: u32,
    done: bool,
}

impl Timer {
    fn set_ms(&self) -> u32 {
        (self.digits / 100 * 60 + self.digits % 100) * 1000
    }
    fn left_ms(&self, now: u32) -> u32 {
        match self.until {
            Some(u) => (u.wrapping_sub(now) as i32).max(0) as u32,
            None => self.left,
        }
    }
    fn type_digit(&mut self, d: u32) {
        if self.until.is_none() {
            self.digits = (self.digits * 10 + d) % 10_000;
            self.left = self.set_ms();
            self.done = false;
        }
    }
    fn toggle(&mut self, now: u32) {
        match self.until.take() {
            Some(u) => self.left = (u.wrapping_sub(now) as i32).max(0) as u32,
            None => {
                if self.left == 0 {
                    self.left = self.set_ms();
                }
                if self.left > 0 {
                    self.until = Some(now.wrapping_add(self.left));
                    self.done = false;
                }
            }
        }
    }
    /// True once, when the countdown has just run out.
    fn expired(&mut self, now: u32) -> bool {
        if self.until.is_some() && self.left_ms(now) == 0 {
            self.until = None;
            self.left = 0;
            self.done = true;
            return true;
        }
        false
    }
}

struct Screen {
    page: Obj,
    big: Obj,
    small: Obj,
    laps: [Obj; LAPS],
}

fn tabs(page: Obj, tab: Tab) {
    for (i, (name, t)) in [("Stopwatch", Tab::Stopwatch), ("Timer", Tab::Timer), ("World", Tab::World)].into_iter().enumerate() {
        let x = 6 + i as i32 * 76;
        let on = tab == t;
        page.label(x, 58, 76, font::S14, if on { ACCENT } else { SUB }, align::CENTER, name);
        page.rect(x + 12, 80, 52, 2).fill(if on { ACCENT } else { CARD }, 1);
    }
}

struct World {
    sel: usize,
    /// the city the phone's clock is set to
    home: usize,
}

const WORLD_ROWS: usize = 5;

fn world(ui: Ui, w: &World) -> Obj {
    let page = ui.page("Clock", "Home", "Back");
    tabs(page, Tab::World);
    let Some(clock) = ui.wall_seconds() else {
        page.label(10, 130, 220, font::S14, SUB, align::CENTER, "Set the clock first");
        page.label(10, 152, 220, font::S12, SUB, align::CENTER, "Settings > Phone settings");
        return page;
    };
    let first = w.sel.saturating_sub(WORLD_ROWS - 1).min(CITIES.len() - WORLD_ROWS);
    for (k, i) in (first..first + WORLD_ROWS).enumerate() {
        let y = 92 + k as i32 * 38;
        let r = page.rect(10, y, 220, 34).fill(if i == w.sel { 0x109590 } else { CARD }, 8);
        let t = city_time(clock, w.home, i);
        r.label(10, 9, 110, font::S14, TEXT, align::LEFT, CITIES[i].0);
        let mut b = Buf::<8>::new();
        b.two(t.hour as u32);
        b.push(":");
        b.two(t.minute as u32);
        r.label(110, 6, 100, font::S18, TEXT, align::RIGHT, b.as_str());
        if i == w.home {
            r.label(64, 11, 50, font::S12, ACCENT, align::LEFT, "home");
        }
    }
    page
}

fn open(ui: Ui, tab: Tab, sw: &Stopwatch, tm: &Timer, now: u32) -> Screen {
    let (left, right) = match tab {
        Tab::World => ("Home", "Back"),
        Tab::Stopwatch if sw.since.is_some() => ("Lap", "Back"),
        Tab::Stopwatch => ("Reset", "Back"),
        Tab::Timer => ("Reset", "Back"),
    };
    let page = ui.page("Clock", left, right);
    tabs(page, tab);
    let card = page.rect(10, 92, 220, 120).fill(CARD, 12);
    let big = card.label(0, 16, 220, font::S48, TEXT, align::CENTER, "");
    let small = card.label(0, 76, 220, font::S28, SUB, align::CENTER, "");
    let laps = core::array::from_fn(|i| page.label(24, 222 + i as i32 * 16, 192, font::S12, SUB, align::LEFT, ""));
    let s = Screen { page, big, small, laps };
    update(&s, tab, sw, tm, now);
    s
}

fn update(s: &Screen, tab: Tab, sw: &Stopwatch, tm: &Timer, now: u32) {
    match tab {
        Tab::Stopwatch => {
            let (a, b) = stopwatch_text(sw.elapsed(now));
            s.big.set_text(a.as_str());
            s.small.set_text(b.as_str());
            for (i, l) in s.laps.iter().enumerate() {
                let mut t = Buf::<24>::new();
                if i < sw.lap_count {
                    let (a, b) = stopwatch_text(sw.laps[i]);
                    t.push("Lap ");
                    t.two((sw.total_laps - i) as u32);
                    t.push("   ");
                    t.push(a.as_str());
                    t.push(b.as_str());
                }
                l.set_text(t.as_str());
            }
        }
        Tab::World => {}
        Tab::Timer => {
            s.big.set_text(timer_text(tm.left_ms(now)).as_str());
            s.small.set_text(if tm.done {
                "Time's up"
            } else if tm.until.is_some() {
                "Running"
            } else {
                "Type minutes and seconds"
            });
            for l in &s.laps {
                l.set_text("");
            }
        }
    }
    let _ = s.page;
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    // On firmware without the widget toolkit there is nothing to draw with.
    let Some(ui) = sys.ui() else { return -1 };
    let mut sw = Stopwatch { since: None, before: 0, laps: [0; LAPS], lap_count: 0, total_laps: 0 };
    let mut tm = Timer { digits: 0, until: None, left: 0, done: false };
    let mut tab = Tab::Stopwatch;
    let mut w = World { sel: 0, home: 0 };
    let mut screen = open(ui, tab, &sw, &tm, sys.millis());
    let mut minute = ui.wall_seconds().map(|s| s / 60);
    loop {
        let running = sw.since.is_some() || tm.until.is_some();
        let ev = sys.poll_event(if running { 40 } else if tab == Tab::World { 1000 } else { u32::MAX });
        let now = sys.millis();
        let mut rebuild = false;
        match ev {
            Some(e) if e.kind == EV_QUIT => return 0,
            Some(e) if e.kind == EV_KEY_DOWN => match (e.key, tab) {
                (key::SOFT_R, _) => return 0,
                (key::LEFT | key::RIGHT, _) => {
                    tab = tab.next(e.key == key::LEFT);
                    rebuild = true;
                }
                (key::UP, Tab::World) => {
                    w.sel = (w.sel + CITIES.len() - 1) % CITIES.len();
                    rebuild = true;
                }
                (key::DOWN, Tab::World) => {
                    w.sel = (w.sel + 1) % CITIES.len();
                    rebuild = true;
                }
                (key::OK | key::SOFT_L, Tab::World) => {
                    w.home = w.sel;
                    rebuild = true;
                }
                (key::OK, Tab::Stopwatch) => {
                    sw.toggle(now);
                    rebuild = true;
                }
                (key::SOFT_L, Tab::Stopwatch) => {
                    if sw.since.is_some() {
                        sw.lap(now);
                    } else {
                        sw.reset();
                        rebuild = true;
                    }
                }
                (key::OK, Tab::Timer) => {
                    tm.toggle(now);
                    rebuild = true;
                }
                (key::SOFT_L, Tab::Timer) => {
                    tm = Timer { digits: 0, until: None, left: 0, done: false };
                }
                (d, Tab::Timer) if (key::DIGIT0..key::DIGIT0 + 10).contains(&d) => tm.type_digit((d - key::DIGIT0) as u32),
                _ => {}
            },
            _ => {}
        }
        if tm.expired(now) {
            rebuild = true;
        }
        let now_minute = ui.wall_seconds().map(|s| s / 60);
        if tab == Tab::World && now_minute != minute {
            rebuild = true;
        }
        minute = now_minute;
        if rebuild && tab == Tab::World {
            world(ui, &w);
        } else if rebuild {
            screen = open(ui, tab, &sw, &tm, now);
        } else if tab != Tab::World {
            update(&screen, tab, &sw, &tm, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopwatch_formats() {
        let (a, b) = stopwatch_text(61_230);
        assert_eq!((a.as_str(), b.as_str()), ("01:01", ".23"));
        assert_eq!(stopwatch_text(0).0.as_str(), "00:00");
    }

    #[test]
    fn timer_rounds_up() {
        assert_eq!(timer_text(1).as_str(), "00:01");
        assert_eq!(timer_text(61_000).as_str(), "01:01");
        assert_eq!(timer_text(0).as_str(), "00:00");
    }

    #[test]
    fn timer_counts_down_and_expires() {
        let mut t = Timer { digits: 0, until: None, left: 0, done: false };
        for d in [0, 0, 3, 0] {
            t.type_digit(d);
        }
        assert_eq!(t.set_ms(), 30_000);
        t.toggle(1000);
        assert_eq!(t.left_ms(11_000), 20_000);
        assert!(!t.expired(30_999));
        assert!(t.expired(31_000));
        assert!(t.done && t.until.is_none());
        // pausing keeps what is left
        t.toggle(0);
        t.toggle(10_000);
        assert_eq!(t.left, 20_000);
    }

    #[test]
    fn stopwatch_pauses_and_laps() {
        let mut s = Stopwatch { since: None, before: 0, laps: [0; LAPS], lap_count: 0, total_laps: 0 };
        s.toggle(100);
        s.lap(600);
        s.toggle(1100);
        assert_eq!(s.elapsed(9999), 1000);
        assert_eq!((s.laps[0], s.lap_count), (500, 1));
    }

    #[test]
    fn world_time_shifts_by_offsets() {
        // 2026-01-01 12:00 at home in Berlin is 20:00 in Tokyo and 06:00 in New York
        let clock = 26 * 365 * 86_400 + 6 * 86_400 + 12 * 3600; // 26 years with 7 leap days (2000..=2024) up to 2026-01-01
        let home = 2;
        let at = |c| city_time(clock, home, c);
        assert_eq!(at(2).hour, 12);
        assert_eq!(at(8).hour, 20);
        assert_eq!(at(10).hour, 6);
    }
}
