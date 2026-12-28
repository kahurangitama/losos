//! 3D Benchmark: how much of each thing the `sc-3d` engine draws on this phone at 30 pictures a second.
//!
//! - **Speed** (`speed`): single things, one after the other: the clock, the memory, a pixel of each kind, a corner, a triangle, the screen.
//! - **Scenes** (`scene`): seven, each with a `load`. `Tuner` raises it until a picture takes 1/30 s, then the scene is measured with it.
//! - **Results**: on the screen and, after the full test, in `/3DBENCH.TXT` on the card.
//!
//! In a scene: left/right = another one, up/down = more or less by hand, OK = find the load again, `*` = size, `#` = letters on or off. A scene
//! that holds the target at full size only when it is almost empty goes on at a smaller one by itself, until `*` is pressed.
#![cfg_attr(not(test), no_std)]

mod art;
mod scene;
mod speed;

use core::fmt::Write;
use sc_3d::*;
use sc_sdk::*;
use scene::{Meter, Stage, ABOUT, PARTS, SCENES};
use speed::{Unit, NAMES, TESTS};

/// Pictures a second that the scenes are tuned to.
const TARGET: u32 = 30;
const REPORT: &str = "/3DBENCH.TXT";

/// What a scene did with the most load that holds the target.
#[derive(Clone, Copy, Default)]
struct Shot {
    /// 0 = not measured.
    load: i32,
    fps10: u32,
    /// The slowest picture, ms.
    worst: u32,
    triangles: u32,
    /// Tenths of a ms for each part of a picture.
    parts: [u32; PARTS],
}

/// Finds the most load that still gives the target: doubles it, then halves the gap.
#[derive(Clone, Copy)]
struct Tuner {
    load: i32,
    good: i32,
    bad: i32,
    least: i32,
    done: bool,
}
impl Tuner {
    fn new(scene: usize) -> Tuner {
        let a = &ABOUT[scene];
        Tuner { load: a.least, good: a.least, bad: a.most + 1, least: a.least, done: false }
    }
    /// `frames` pictures took `ms`.
    fn told(&mut self, frames: u32, ms: u32) {
        // a hundredth is forgiven
        if frames * 1010 >= ms * TARGET {
            self.good = self.load;
        } else {
            self.bad = self.load;
            if self.load == self.least {
                self.done = true;
                return;
            }
        }
        let gap = self.bad - self.good;
        if gap <= (self.good / 16).max(1) {
            self.load = self.good;
            self.done = true;
        } else {
            self.load = (self.good + gap / 2).min(self.good * 2);
        }
    }
}

struct Slot {
    engine: EngineSlot,
    stage: Stage,
    speeds: [u32; TESTS],
    /// At each of `SIZES`.
    shots: [[Shot; SCENES]; 3],
}
static mut SLOT: core::mem::MaybeUninit<Slot> = core::mem::MaybeUninit::zeroed();

/// Text into a buffer; what does not fit is lost.
const SIZES: [(Size, &str); 3] = [(Size::Full, "240X320"), (Size::Rows, "240X160"), (Size::Half, "120X160")];

struct Paper {
    b: [u8; 4500],
    n: usize,
}
impl Write for Paper {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.bytes() {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
        Ok(())
    }
}

const WHITE: u16 = 0xffff;
const SOFT: u16 = rgb(150, 164, 190);
const AMBER: u16 = rgb(255, 176, 60);
const GREEN: u16 = rgb(110, 230, 130);
const RED: u16 = rgb(255, 96, 80);
const NIGHT: u16 = rgb(10, 14, 30);
const BAND: u16 = rgb(28, 40, 76);
/// Clearing, ground, models, light, screen.
const PART_COLOURS: [u16; PARTS] = [rgb(120, 130, 150), rgb(214, 150, 70), rgb(90, 170, 250), rgb(255, 220, 90), rgb(190, 100, 220)];
const PART_NAMES: [&str; PARTS] = ["CLEAR", "GROUND", "MODELS", "LIGHT", "SCREEN"];

fn unit_name(u: Unit) -> &'static str {
    match u {
        Unit::Mhz => "MHZ",
        Unit::Bytes => "MB/S",
        Unit::Ns => "NS",
        Unit::Pixels => "MPIX/S",
        Unit::Kilo => "K/S",
        Unit::Ms => "MS",
    }
}

/// "12 TREES", "LEVEL 3".
fn amount(scene: usize, load: i32) -> Txt {
    let name = ABOUT[scene].load;
    if name == "LEVEL" { Txt::new().s(name).s(" ").n(load as u32) } else { Txt::new().n(load as u32).s(" ").s(name) }
}

/// What is left of 1/30 s after clearing and sending, in full screens of pixels or things. All in tenths.
fn budget(v: &[u32; TESTS]) -> [(&'static str, u32, &'static str); 5] {
    let left = (10_000 / TARGET).saturating_sub(v[speed::CLEAR] + v[speed::SEND]); // tenths of a ms
    let screens = |t: usize| (left as u64 * v[t] as u64 * 100 / (SCREEN_W * SCREEN_H) as u64) as u32;
    [
        ("TIME LEFT TO DRAW", left, "MS"),
        ("SCREENS OF STONE", screens(speed::FLOOR), ""),
        ("SCREENS OF MODELS", screens(speed::MODEL), ""),
        ("SCREENS OF LIGHT", screens(speed::GLOW), ""),
        ("OR SMALL TRIANGLES", (left as u64 * v[speed::TRIANGLES] as u64 / 10) as u32, ""),
    ]
}

struct App<'a> {
    sys: Sys<'static>,
    e: &'a mut Engine,
    s: &'a mut Stage,
    speeds: &'a mut [u32; TESTS],
    shots: &'a mut [[Shot; SCENES]; 3],
    saved: bool,
}
/// The app is to end.
struct Quit;
type Go<T> = Result<T, Quit>;

impl App<'_> {
    /// A key pressed within `ms`.
    fn key(&self, ms: u32) -> Go<Option<u16>> {
        while let Some(ev) = self.sys.poll_event(ms) {
            match ev.kind {
                EV_QUIT => return Err(Quit),
                EV_KEY_DOWN if ev.key == key::END => return Err(Quit),
                EV_KEY_DOWN => return Ok(Some(ev.key)),
                _ => {}
            }
        }
        Ok(None)
    }

    // ---- pages

    fn page(&mut self, title: &str, left: &str, right: &str) {
        self.e.set_size(false);
        self.e.fb.fill(NIGHT);
        self.e.rect(0, 0, 240, 26, BAND);
        self.e.text(8, 6, title, 3, WHITE);
        self.e.rect(0, 302, 240, 18, BAND);
        self.e.text(8, 306, left, 2, WHITE);
        self.right(232, 306, right, WHITE);
    }
    fn right(&mut self, x: i32, y: i32, s: &str, c: u16) {
        self.e.text(x - font::width(s.len(), 2), y, s, 2, c);
    }
    fn show(&mut self) {
        let sys = self.sys;
        self.e.present(&sys);
    }

    fn menu(&mut self, at: usize) {
        self.page("3D BENCHMARK", "SELECT", "EXIT");
        for i in 0..SCENES + 3 {
            let y = 32 + i as i32 * 22;
            if i == at {
                self.e.rect(4, y, 232, 20, BAND);
                self.e.rect(4, y, 4, 20, AMBER);
            }
            let name = match i { 0 => "FULL TEST", 1 => "SPEED TESTS", 2 => "RESULTS", _ => ABOUT[i - 3].name };
            self.e.text(16, y + 5, name, 2, if i == at { WHITE } else { SOFT });
        }
        let y = 256;
        let lines: [&str; 3] = match at {
            0 => ["SPEED THEN SEVEN SCENES AT", "THREE SIZES - TWO MINUTES.", "RESULTS GO TO THE CARD."],
            1 => ["CLOCK - MEMORY - PIXELS", "TRIANGLES - SCREEN", ""],
            2 => ["WHAT WAS MEASURED AND WHAT", "FITS INTO A PICTURE AT 30 FPS", ""],
            n => [ABOUT[n - 3].what[0], ABOUT[n - 3].what[1], "GROWS UNTIL 30 FPS IS JUST HELD"],
        };
        for (k, l) in lines.iter().enumerate() {
            self.e.text(8, y + k as i32 * 14, l, if l.len() > 29 { 1 } else { 2 }, AMBER);
        }
        self.show();
    }

    fn speed_page(&mut self, running: Option<usize>) {
        self.page("SPEED", if running.is_some() { "" } else { "NEXT" }, if running.is_some() { "STOP" } else { "BACK" });
        for i in 0..TESTS {
            let y = 31 + i as i32 * 13;
            let v = self.speeds[i];
            self.e.text(6, y, NAMES[i].0, 2, if running == Some(i) { AMBER } else { SOFT });
            if v > 0 && running.is_none_or(|r| i < r) {
                let t = if v >= 10_000 { Txt::new().n(v / 10) } else { Txt::new().tenths(v) };
                self.right(200, y, t.as_str(), WHITE);
                self.e.text(204, y + 3, unit_name(NAMES[i].1), 1, SOFT);
            }
        }
        self.show();
    }

    fn cost_page(&mut self) {
        self.page("FRAME AT 30 FPS", "NEXT", "BACK");
        self.e.text(6, 34, "FULL SIZE 240X320", 2, AMBER);
        for (i, (name, v, unit)) in budget(self.speeds).into_iter().enumerate() {
            let y = 52 + i as i32 * 15;
            self.e.text(6, y, name, 2, SOFT);
            let t = if i == 4 { Txt::new().n(v / 10) } else { Txt::new().tenths(v).s(" ").s(unit) };
            self.right(234, y, t.as_str().trim_end(), WHITE);
        }
        self.e.text(6, 134, "CYCLES FOR ONE", 2, AMBER);
        let mut y = 152;
        for i in 0..TESTS {
            let c = speed::cycles_each(i, self.speeds);
            if c > 0 {
                self.e.text(6, y, NAMES[i].0, 2, SOFT);
                self.right(234, y, Txt::new().tenths(c).as_str(), WHITE);
                y += 12;
            }
        }
        self.show();
    }

    fn scene_page(&mut self, size: usize) {
        self.page(SIZES[size].1, "NEXT", "BACK");
        self.e.text(128, 8, "MOST AT 30 FPS", 2, AMBER);
        for i in 0..SCENES {
            let (y, s) = (34 + i as i32 * 33, self.shots[size as usize][i]);
            self.e.text(6, y, ABOUT[i].name, 2, WHITE);
            if s.load == 0 {
                self.right(234, y, "-", SOFT);
                continue;
            }
            let t = amount(i, s.load);
            self.right(234, y, t.as_str(), if s.fps10 >= 285 { GREEN } else { RED });
            let t = Txt::new().tenths(s.fps10).s(" FPS  ").n(s.triangles).s(" TRI  WORST ").n(s.worst).s(" MS");
            self.e.text(6, y + 13, t.as_str(), 1, SOFT);
            let mut x = 6;
            for (p, c) in s.parts.iter().zip(PART_COLOURS) {
                // 1/30 s = 160 pixels
                let w = (*p as i32 * 160 / 333).min(234 - x);
                self.e.rect(x, y + 22, w, 6, c);
                x += w;
            }
            self.e.rect(166, y + 20, 1, 10, WHITE);
        }
        let mut x = 6;
        for (n, c) in PART_NAMES.iter().zip(PART_COLOURS) {
            self.e.rect(x, 270, 6, 6, c);
            self.e.text(x + 9, 270, n, 1, SOFT);
            x += 47;
        }
        self.e.text(6, 284, "THE WHITE LINE IS 1/30 S", 1, SOFT);
        if self.saved {
            self.e.text(122, 284, "SAVED: 3DBENCH.TXT", 1, GREEN);
        }
        self.show();
    }

    fn results(&mut self) -> Go<()> {
        let mut at = 0;
        loop {
            match at {
                0..=2 => self.scene_page(at),
                3 => self.speed_page(None),
                _ => self.cost_page(),
            }
            loop {
                match self.key(200)? {
                    Some(key::SOFT_R) => return Ok(()),
                    Some(key::LEFT | key::UP) => at = (at + 4) % 5,
                    Some(key::OK | key::SOFT_L | key::RIGHT | key::DOWN) => at = (at + 1) % 5,
                    _ => continue,
                }
                break;
            }
        }
    }

    // ---- measuring

    /// False: stopped by a key.
    fn speed(&mut self) -> Go<bool> {
        for i in 0..TESTS {
            self.speed_page(Some(i));
            if self.key(0)? == Some(key::SOFT_R) {
                return Ok(false);
            }
            let sys = self.sys;
            let mut left = false;
            let v = speed::run(i, self.e, self.s, &|| sys.millis(), &mut |e| {
                e.present(&sys);
                // this sends it, and waits for the one before
                left |= matches!(sys.poll_event(0), Some(Event { kind: EV_QUIT, .. }));
            });
            if left {
                return Err(Quit);
            }
            self.speeds[i] = v.max(1);
        }
        Ok(true)
    }

    fn hud(&mut self, n: usize, t: &Tuner, by_hand: bool, now: &Shot) {
        let sys = self.sys;
        let size = SIZES.iter().find(|s| s.0 == self.e.scale()).unwrap().1;
        let state = if by_hand { "BY HAND" } else if !t.done { "SEARCHING" } else if now.fps10 < 285 && now.fps10 > 0 { "TOO MUCH" } else { "HOLDS 30" };
        let colour = if by_hand { WHITE } else if !t.done { AMBER } else if state == "TOO MUCH" { RED } else { GREEN };
        let fps = Txt::new().tenths(now.fps10).s(" FPS");
        let load = amount(n, t.load);
        let tri = Txt::new().n(now.triangles).s(" TRI ").s(size);
        self.e.present_with(&sys, &mut |y0, rows, stride| {
            let y0 = y0 as i32;
            let mut text = |x: i32, y: i32, s: &str, unit: i32, c: u16| {
                if y < y0 + 40 && y + 6 * unit > y0 {
                    font::draw(rows, stride, 40, x, y - y0, s, unit, c);
                }
            };
            text(4, 4, ABOUT[n].name, 2, WHITE);
            text(236 - font::width(fps.len(), 2), 4, fps.as_str(), 2, WHITE);
            text(4, 288, load.as_str(), 3, WHITE);
            text(236 - font::width(state.len(), 2), 292, state, 2, colour);
            text(236 - font::width(tri.len(), 1), 280, tri.as_str(), 1, SOFT);
            if y0 == 280 {
                let mut x = 4;
                for (p, c) in now.parts.iter().zip(PART_COLOURS) {
                    let w = (*p as i32 * 160 / 333).min(236 - x);
                    font::fill(rows, stride, 40, x, 30, w, 5, c);
                    x += w;
                }
                font::fill(rows, stride, 40, 164, 28, 1, 9, WHITE);
            }
        });
    }

    /// Show the scene `n`. `test`: find the load, measure and return; else until a key. Gives the key.
    fn scene(&mut self, n: usize, mut size: usize, test: bool) -> Go<u16> {
        self.e.set_scale(SIZES[size].0);
        let sys = self.sys;
        let clock = move || sys.millis();
        let (mut tuner, mut by_hand, mut letters) = (Tuner::new(n), false, true);
        let mut chosen = test;
        let begin = clock();
        let mut now = Shot::default();
        // a window: some pictures with the same load
        let mut meter = Meter::new(&clock);
        let (mut frames, mut from, mut before, mut worst, mut triangles) = (0u32, begin, begin, 0u32, 0u32);
        let mut skip = true;
        loop {
            let t = clock();
            self.s.draw(n, self.e, t.wrapping_sub(begin) as i32, tuner.load, &mut meter);
            triangles += self.e.drawn;
            if letters { self.hud(n, &tuner, by_hand, &now) } else { self.e.present(&sys) }
            let pressed = self.key(0)?;
            meter.mark(scene::SCREEN);
            let end = clock();
            frames += 1;
            worst = worst.max(end.wrapping_sub(before));
            before = end;
            let ms = end.wrapping_sub(from);
            let measuring = tuner.done && !by_hand;
            if skip || ms >= if measuring { 2000 } else { 300 } && frames >= 4 {
                if !skip {
                    let parts = meter.sum.map(|p| p * 10 / frames);
                    now = Shot { load: tuner.load, fps10: frames * 10_000 / ms, worst, triangles: triangles / frames, parts };
                    if measuring && test {
                        self.shots[size as usize][n] = now;
                        return Ok(0);
                    }
                    if !tuner.done && !by_hand {
                        tuner.told(frames, ms);
                        // at this size hardly anything is left of it
                        if tuner.done && tuner.load <= ABOUT[n].least + ABOUT[n].most / 40 && !chosen {
                            size += 1;
                            chosen = size == 2;
                            self.e.set_scale(SIZES[size].0);
                            tuner = Tuner::new(n);
                        }
                    }
                }
                // the first picture after a change still waits for the one before it
                skip = !skip && !measuring;
                (frames, worst, triangles) = (0, 0, 0);
                (meter.sum, meter.last, from) = ([0; PARTS], end, end);
            }
            let Some(k) = pressed else { continue };
            if test {
                if k == key::SOFT_R { return Ok(k) } else { continue }
            }
            match k {
                key::UP | key::DOWN => {
                    by_hand = true;
                    let step = (tuner.load / 10).max(1) * if k == key::UP { 1 } else { -1 };
                    tuner.load = (tuner.load + step).clamp(ABOUT[n].least, ABOUT[n].most);
                }
                key::OK => (tuner, by_hand) = (Tuner::new(n), false),
                key::STAR => {
                    size = (size + 1) % 3;
                    self.e.set_scale(SIZES[size].0);
                    chosen = true;
                    (tuner, by_hand) = (Tuner::new(n), false);
                }
                key::POUND => letters = !letters,
                key::SOFT_R | key::LEFT | key::RIGHT => return Ok(k),
                _ => continue,
            }
            skip = true;
        }
    }

    fn full(&mut self) -> Go<()> {
        self.saved = false;
        if !self.speed()? {
            return Ok(());
        }
        for size in 0..3 {
            for n in 0..SCENES {
                if self.scene(n, size, true)? == key::SOFT_R {
                    return Ok(());
                }
            }
        }
        self.saved = self.save();
        self.results()
    }

    fn save(&self) -> bool {
        let mut p = Paper { b: [0; 4500], n: 0 };
        report(&mut p, self.speeds, self.shots);
        self.sys.write_file(REPORT, &p.b[..p.n])
    }
}

fn report(p: &mut Paper, speeds: &[u32; TESTS], shots: &[[Shot; SCENES]; 3]) {
    let _ = writeln!(p, "3D BENCHMARK {}\r", 3);
    for (i, (name, unit)) in NAMES.iter().enumerate() {
        let _ = write!(p, "{name}: {}.{} {}", speeds[i] / 10, speeds[i] % 10, unit_name(*unit));
        let c = speed::cycles_each(i, speeds);
        let _ = if c > 0 { writeln!(p, ", {}.{} cycles\r", c / 10, c % 10) } else { writeln!(p, "\r") };
    }
    for (all, size) in shots.iter().zip(SIZES.map(|s| s.1)) {
        let _ = writeln!(p, "\r\n{size}, most at {TARGET} FPS; ms: clear ground models light screen\r");
        for (s, a) in all.iter().zip(&ABOUT) {
            let _ = write!(p, "{}: {} {}, {}.{} FPS, worst {} ms, {} tri, ms", a.name, s.load, a.load, s.fps10 / 10, s.fps10 % 10, s.worst, s.triangles);
            s.parts.iter().for_each(|t| { let _ = write!(p, " {}.{}", t / 10, t % 10); });
            let _ = writeln!(p, "\r");
        }
    }
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::<'static>::from_raw(api) }) else { return -1 };
    // SAFETY: single thread, the only reference; an all-zero Slot is valid (numbers only).
    let slot = unsafe { &mut *(&raw mut SLOT).cast::<Slot>() };
    // SAFETY: the only reference to the engine; the other fields are borrowed apart from it.
    let e = unsafe { engine_in(&raw mut slot.engine) };
    e.init();
    slot.stage.build(e);
    let mut app = App { sys, e, s: &mut slot.stage, speeds: &mut slot.speeds, shots: &mut slot.shots, saved: false };
    let _ = run(&mut app);
    0
}

fn run(app: &mut App) -> Go<()> {
    let mut at = 0;
    loop {
        app.menu(at);
        let k = loop {
            if let Some(k) = app.key(200)? {
                break k;
            }
        };
        match k {
            key::UP => at = (at + SCENES + 2) % (SCENES + 3),
            key::DOWN => at = (at + 1) % (SCENES + 3),
            key::SOFT_R => return Ok(()),
            key::OK | key::SOFT_L => match at {
                0 => app.full()?,
                1 => {
                    if app.speed()? {
                        app.results()?;
                    }
                }
                2 => app.results()?,
                _ => loop {
                    match app.scene(at - 3, 0, false)? {
                        key::LEFT => at = (at - 3 + SCENES - 1) % SCENES + 3,
                        key::RIGHT => at = (at - 3 + 1) % SCENES + 3,
                        _ => break,
                    }
                },
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    fn zeroed<T>() -> Box<T> {
        // SAFETY: used for `Engine` and `Stage` only, which are numbers: all-zero is valid.
        unsafe { Box::from_raw(std::alloc::alloc_zeroed(std::alloc::Layout::new::<T>()) as *mut T) }
    }
    fn rig() -> (Box<Engine>, Box<Stage>) {
        let (mut e, mut s) = (zeroed::<Engine>(), zeroed::<Stage>());
        e.init();
        s.build(&mut e);
        (e, s)
    }

    /// `BENCH_SHOTS=dir` also writes the pictures.
    #[test]
    fn scenes_grow_with_their_load() {
        let (mut e, mut s) = rig();
        let dir = std::env::var("BENCH_SHOTS").ok();
        let clock = || 0;
        for (i, (size, _)) in SIZES.into_iter().enumerate() {
            e.set_scale(size);
            for n in 0..SCENES {
                let mut drawn = vec![];
                for load in [ABOUT[n].least, ABOUT[n].most / 6, ABOUT[n].most] {
                    let mut sum = 0;
                    for t in [0, 2300, 7100, 13900] {
                        s.draw(n, &mut e, t, load, &mut Meter::new(&clock));
                        sum += e.drawn;
                        let lit = e.fb[..e.w * e.h].iter().filter(|c| **c != 0).count();
                        assert!(lit > e.w * e.h / 12, "{n} {load} {t}: {lit}");
                        if let Some(d) = &dir {
                            let mut out = format!("P6\n{} {}\n255\n", e.w, e.h).into_bytes();
                            e.fb[..e.w * e.h].iter().for_each(|&p| out.extend([((p >> 11) << 3) as u8, (((p >> 5) & 63) << 2) as u8, ((p & 31) << 3) as u8]));
                            std::fs::write(format!("{d}/{i}{n}-{load:03}-{t:05}.ppm"), out).unwrap();
                        }
                    }
                    drawn.push(sum);
                }
                // lamps and lights are no triangles
                assert!([1, 5].contains(&n) || drawn[0] < drawn[1] && drawn[1] < drawn[2], "{n}: {drawn:?}");
            }
        }
    }

    #[test]
    fn a_picture_of_each_kind_covers_the_screen() {
        let (mut e, mut s) = rig();
        let flat = s.board;
        for kind in 6..=13 {
            let n = speed::covered(kind, &mut e, &mut s, &flat);
            assert!(n >= 240 * 320 * 90 / 100, "{kind}: {n}");
            // and the last in a row is as whole as the first
            e.begin_frame(&speed::camera_of(kind));
            (0..16).for_each(|k| speed::fill(kind, &mut e, &mut s, k, &flat));
            if ![9, 10, 11].contains(&kind) {
                assert!(e.z[..240 * 320].iter().filter(|z| **z != 0).count() as u64 >= n * 99 / 100, "{kind}");
            }
        }
    }

    #[test]
    fn every_speed_has_a_number() {
        let (mut e, mut s) = rig();
        let t = Cell::new(0u32);
        let now = || { t.set(t.get() + 7); t.get() };
        let mut all = [0; TESTS];
        for i in 0..TESTS {
            all[i] = speed::run(i, &mut e, &mut s, &now, &mut |_| {});
            assert!(all[i] > 0, "{}", NAMES[i].0);
        }
        let mut p = Paper { b: [0; 4500], n: 0 };
        report(&mut p, &all, &[[Shot { load: 400, fps10: 300, worst: 999, triangles: 99_999, parts: [333; 5] }; SCENES]; 3]);
        assert!(p.n < 4400, "{}", p.n);
    }

    #[test]
    fn the_tuner_finds_the_most_that_holds() {
        for scene in 0..SCENES {
            let a = &ABOUT[scene];
            for most in [0, 1, 3, 17, 60, 399, 5000] {
                let (mut t, mut n) = (Tuner::new(scene), 0);
                while !t.done {
                    // 30 pictures in a second up to `most`, 25 above it
                    let ok = t.load <= most;
                    t.told(if ok { 30 } else { 25 }, 1000);
                    n += 1;
                    assert!(n < 20);
                }
                let best = most.clamp(a.least, a.most);
                assert!(t.load <= best && best - t.load <= (best / 14).max(1), "{scene} {most}: {}", t.load);
            }
        }
    }

    #[test]
    fn words_fit_and_have_letters() {
        for a in &ABOUT {
            assert!(a.name.len() <= 16 && a.what.iter().all(|w| w.len() <= 58));
        }
        let all = ABOUT.iter().flat_map(|a| [a.name, a.what[0], a.what[1], a.load]).chain(NAMES.iter().map(|n| n.0)).chain(PART_NAMES);
        for c in all.flat_map(|s| s.bytes()).filter(|c| *c != b' ') {
            assert!(font::glyph(c).is_some(), "{}", c as char);
        }
    }
}
