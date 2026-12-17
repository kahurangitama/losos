//! Clock: a stopwatch with laps and a countdown timer, on the OS widget toolkit. (An alarm needs the OS to wake the
//! phone and a world-time view needs a wall-clock call in the app API; neither exists yet, see todo.md.)
#![cfg_attr(not(test), no_std)]

use sc_sdk::ui::{align, font, Obj, Ui};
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
    for (i, (name, t)) in [("Stopwatch", Tab::Stopwatch), ("Timer", Tab::Timer)].into_iter().enumerate() {
        let x = 10 + i as i32 * 110;
        let on = tab == t;
        page.label(x, 58, 100, font::S14, if on { ACCENT } else { SUB }, align::CENTER, name);
        page.rect(x + 20, 80, 60, 2).fill(if on { ACCENT } else { CARD }, 1);
    }
}

fn open(ui: Ui, tab: Tab, sw: &Stopwatch, tm: &Timer, now: u32) -> Screen {
    let (left, right) = match tab {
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
    let mut screen = open(ui, tab, &sw, &tm, sys.millis());
    loop {
        let running = sw.since.is_some() || tm.until.is_some();
        let ev = sys.poll_event(if running { 40 } else { u32::MAX });
        let now = sys.millis();
        let mut rebuild = false;
        match ev {
            Some(e) if e.kind == EV_QUIT => return 0,
            Some(e) if e.kind == EV_KEY_DOWN => match (e.key, tab) {
                (key::SOFT_R, _) => return 0,
                (key::LEFT | key::RIGHT, _) => {
                    tab = if tab == Tab::Stopwatch { Tab::Timer } else { Tab::Stopwatch };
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
        if rebuild {
            screen = open(ui, tab, &sw, &tm, now);
        } else {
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
}
