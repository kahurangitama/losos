//! Film player: Motion-JPEG AVI files from the card, with PCM sound. The OS decodes the frames in hardware where it can.
#![cfg_attr(not(test), no_std)]

mod avi;

use avi::{Film, Head};
use core::fmt::Write;
use sc_image::{decode_to, Mode, Scratch, Src};
use sc_sdk::ui::{align, font, Obj, Ui};
use sc_sdk::*;

const BG: u32 = 0x0a1030;
const BG_BOTTOM: u32 = 0x050818;
const HDR_TOP: u32 = 0x211d5c;
const HDR_BOTTOM: u32 = 0x0c1233;
const CARD: u32 = 0x151c3d;
const CARD_SEL: u32 = 0x4a35b0;
const CARD_SEL_BOTTOM: u32 = 0x2b2078;
const ACCENT: u32 = 0x8b5cf6;
const ACCENT_L: u32 = 0xb9a4ff;
const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x9aa5cc;
const LINE: u32 = 0x262d5a;

mod sym {
    pub const FILM: &str = "\u{f008}";
    pub const BARS: &str = "\u{f0c9}";
    pub const PLAY: &str = "\u{f04b}";
    pub const PAUSE: &str = "\u{f04c}";
    pub const VOLUME: &str = "\u{f028}";
}

const MAX: usize = 100;
const PATH: usize = 160;
const MAX_DEPTH: usize = 4;
const ROWS: usize = 5;
const JUMP_MS: u32 = 10_000;
/// The loudspeaker steps of the music player. Starts at the first that is heard: the speaker is loud and easily damaged.
const FADE_MS: u32 = 120;
/// Smaller pieces of sound are not worth a call.
const WRITE_MIN: usize = 512;
/// How often the sound wants to be looked after, and how far the picture may be from it.
const FEED_MS: u32 = 20;
const APART_MS: i32 = 40;
/// Rows of the screen the film gets below the title.
const WINDOW: (u16, u16) = (52, 180);

struct Text<const N: usize> {
    b: [u8; N],
    n: usize,
}
impl<const N: usize> Text<N> {
    const EMPTY: Self = Text { b: [0; N], n: 0 };
    fn s(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}
impl<const N: usize> Write for Text<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let to = self.b.get_mut(self.n..self.n + s.len()).ok_or(core::fmt::Error)?;
        to.copy_from_slice(s.as_bytes());
        self.n += s.len();
        Ok(())
    }
}

fn clock(ms: u32) -> Text<12> {
    let (s, mut t) = (ms / 1000, Text::EMPTY);
    let _ = if s >= 3600 { write!(t, "{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { write!(t, "{}:{:02}", s / 60, s % 60) };
    t
}

struct Mem {
    paths: [Text<PATH>; MAX],
    n: usize,
    film: Film,
    scratch: Scratch,
    /// For the software decoder: the picture, and the same turned.
    frame: [u16; 240 * 320],
    turned: [u16; 240 * 320],
    bytes: [u8; 4096],
    pcm: [i16; 2048],
}
static mut MEM: Mem = Mem { paths: [const { Text::EMPTY }; MAX], n: 0, film: Film::EMPTY, scratch: Scratch::new(), frame: [0; 240 * 320], turned: [0; 240 * 320], bytes: [0; 4096], pcm: [0; 2048] };

impl Mem {
    fn scan(&mut self, sys: &Sys, dir: &str, depth: usize) {
        // Sub-folders are walked after this listing has finished: the file system has one read cursor.
        let mut subs = [const { Text::<40>::EMPTY }; 16];
        let mut nsubs = 0;
        let root = if dir == "/" { "" } else { dir };
        sys.dir_each(dir, |name, _, is_dir| {
            let Ok(name) = core::str::from_utf8(name) else { return };
            if name.is_empty() || name.starts_with('.') {
                return;
            }
            if is_dir {
                let skip = depth == 0 && ["apps", "roms", "System Volume Information", "saves"].iter().any(|s| name.eq_ignore_ascii_case(s));
                if !skip && nsubs < subs.len() && write!(subs[nsubs], "{name}").is_ok() {
                    nsubs += 1;
                }
            } else if self.n < MAX && name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("avi")) {
                self.paths[self.n].n = 0;
                if write!(self.paths[self.n], "{root}/{name}").is_ok() {
                    self.n += 1;
                }
            }
        });
        if depth < MAX_DEPTH {
            for s in &subs[..nsubs] {
                let mut child = Text::<PATH>::EMPTY;
                if write!(child, "{root}/{}", s.s()).is_ok() {
                    self.scan(sys, child.s(), depth + 1);
                }
            }
        }
    }
}

fn name(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or("");
    file.rsplit_once('.').map_or(file, |(n, _)| n)
}

/// A frame inside the film's file, for the software decoder.
struct Part<'a> {
    sys: &'a Sys<'a>,
    path: &'a str,
    at: u32,
    size: u32,
}
impl Src for Part<'_> {
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize {
        let n = buf.len().min(self.size.saturating_sub(off) as usize);
        self.sys.read_file(self.path, self.at + off, &mut buf[..n]).unwrap_or(0)
    }
}

enum After {
    List,
    Quit,
}

struct App<'a> {
    sys: Sys<'a>,
    ui: Ui,
    m: &'static mut Mem,
    sel: usize,
    track: Track,
}

/// The film's sound while it plays.
#[derive(Default)]
struct Track {
    on: bool,
    rate: u32,
    /// Moment of the film where it was started, and the samples handed over since.
    from_ms: u32,
    sent: u32,
    /// Room in the output when it is empty.
    queue: usize,
    /// The part of `Mem::pcm` still to go.
    at: usize,
    n: usize,
}

struct Player {
    playing: bool,
    /// The whole screen is the film.
    full: bool,
    ended: bool,
    /// Moment of frame 0.
    base: u32,
    /// The frame shown last, or None.
    shown: Option<(u32, u32)>,
    second: u32,
    time: Option<Obj>,
    bar: Option<Obj>,
    volume: Option<Obj>,
}

impl App<'_> {
    fn page(&self, title: &str, left: &str, right: &str) -> Obj {
        let root = self.ui.screen();
        root.clear();
        root.fill(BG, 0).gradient(BG_BOTTOM);
        root.rect(0, 0, 240, 52).fill(HDR_TOP, 0).gradient(HDR_BOTTOM);
        root.rect(0, 51, 240, 1).fill(LINE, 0);
        root.status_bar();
        root.label(10, 29, 24, font::S16, ACCENT_L, align::CENTER, sym::FILM);
        root.label(40, 27, 190, font::S18, TEXT, align::LEFT, title).ellipsis(22);
        root.rect(0, 292, 240, 28).fill_opa(BG_BOTTOM, 235, 0);
        root.rect(0, 292, 240, 1).fill(LINE, 0);
        root.label(12, 298, 100, font::S14, TEXT, align::LEFT, left);
        root.label(128, 298, 100, font::S14, TEXT, align::RIGHT, right);
        root.label(104, 297, 32, font::S16, SUB, align::CENTER, sym::BARS);
        root
    }

    fn list(&mut self) {
        let root = self.page("Video", "", "Exit");
        if self.m.n == 0 {
            root.label(0, 140, 240, font::S16, SUB, align::CENTER, "No films");
            root.label(10, 166, 220, font::S12, SUB, align::CENTER, "Motion-JPEG films (.avi) on the card appear here").ellipsis(32);
            return;
        }
        let first = self.sel / ROWS * ROWS;
        for i in first..self.m.n.min(first + ROWS) {
            let (y, path) = (57 + (i - first) as i32 * 47, self.m.paths[i].s());
            let card = root.rect(6, y, 228, 43);
            if i == self.sel {
                card.fill(CARD_SEL, 8).gradient(CARD_SEL_BOTTOM).border(ACCENT_L, 1);
            } else {
                card.fill(CARD, 8);
            }
            card.label(10, 4, 208, font::S14, TEXT, align::LEFT, name(path)).ellipsis(17);
            match Head::read(&mut |at, b| self.sys.read_file(path, at, b).unwrap_or(0)) {
                Some(h) => {
                    let mut t = Text::<16>::EMPTY;
                    let _ = write!(t, "{} x {}", h.w, h.h);
                    card.label(10, 23, 110, font::S12, SUB, align::LEFT, t.s());
                    if h.count != 0 {
                        card.label(118, 23, 100, font::S12, SUB, align::RIGHT, clock(h.ms(h.count)).s());
                    }
                }
                None => {
                    card.label(10, 23, 208, font::S12, SUB, align::LEFT, "Not a Motion-JPEG film");
                }
            }
        }
        if self.m.n > ROWS {
            let (all, h) = (self.m.n as i32, 232);
            root.rect(236, 57 + first as i32 * h / all, 2, (ROWS as i32 * h / all).max(8)).fill(ACCENT, 1);
        }
    }

    fn run(&mut self) {
        self.list();
        while let Some(e) = self.sys.poll_event(u32::MAX) {
            let n = self.m.n;
            match (e.kind, e.key) {
                (EV_QUIT, _) | (EV_KEY_DOWN, key::SOFT_R) => return,
                (EV_KEY_DOWN, key::UP) if n > 0 => self.sel = (self.sel + n - 1) % n,
                (EV_KEY_DOWN, key::DOWN) if n > 0 => self.sel = (self.sel + 1) % n,
                (EV_KEY_DOWN, key::OK | key::CALL) if n > 0 => {
                    if let After::Quit = self.watch() {
                        return;
                    }
                }
                _ => continue,
            }
            self.list();
        }
    }

    /// Draw everything around the film.
    fn stage(&self, p: &mut Player) {
        let film = &self.m.film;
        (p.time, p.bar, p.volume) = (None, None, None);
        if p.full {
            let root = self.ui.screen();
            root.clear();
            root.fill(0, 0).gradient(0);
            return;
        }
        let root = self.page(name(self.m.paths[self.sel].s()), "Full screen", "Back");
        // seen only where no frame gets drawn over it
        root.rect(0, WINDOW.0 as i32, 240, WINDOW.1 as i32).fill(0, 0).label(0, 80, 240, font::S14, SUB, align::CENTER, "Can't show this film");
        root.label(8, 247, 28, font::S18, TEXT, align::CENTER, if p.playing { sym::PAUSE } else { sym::PLAY });
        root.rect(44, 244, 186, 4).fill(LINE, 2);
        p.bar = Some(root.rect(44, 244, 1, 4).fill(ACCENT_L, 2));
        p.time = Some(root.label(44, 256, 90, font::S14, TEXT, align::LEFT, ""));
        if film.head.count != 0 {
            root.label(140, 256, 90, font::S14, SUB, align::RIGHT, clock(film.head.ms(film.head.count)).s());
        }
        if film.head.sound.is_some() {
            let mut t = Text::<12>::EMPTY;
            let _ = write!(t, "{} {}", sym::VOLUME, self.sys.system_volume(0).unwrap_or(VOLUME_MAX));
            p.volume = Some(root.label(104, 256, 60, font::S14, SUB, align::CENTER, t.s()));
        }
        self.progress(p);
    }

    fn set_volume(&mut self, p: &Player, up: bool) {
        let volume = self.sys.system_volume(if up { 1 } else { -1 }).unwrap_or(VOLUME_MAX);
        if let Some(label) = p.volume {
            let mut t = Text::<12>::EMPTY;
            let _ = write!(t, "{} {}", sym::VOLUME, volume);
            label.set_text(t.s());
        }
    }

    fn stop_sound(&mut self) {
        if core::mem::take(&mut self.track).on {
            self.sys.audio_close();
        }
    }

    fn start_sound(&mut self, ms: u32) {
        self.stop_sound();
        let (sys, path, film) = (&self.sys, self.m.paths[self.sel].s(), &mut self.m.film);
        let Some(sound) = film.head.sound else { return };
        if !film.seek_sound(ms, &mut |at, b| sys.read_file(path, at, b).unwrap_or(0)) {
            return;
        }
        if sys.audio_open(sound.rate) {
            self.track = Track { on: true, rate: sound.rate, from_ms: ms, queue: sys.audio_space(), ..Track::default() };
            self.feed();
        }
    }

    /// Keep the output busy.
    fn feed(&mut self) {
        let (sys, m, t) = (&self.sys, &mut *self.m, &mut self.track);
        let (path, Some(sound)) = (m.paths[self.sel].s(), m.film.head.sound) else { return };
        while t.on {
            if t.at == t.n {
                let n = m.film.sound(&mut |at, b| sys.read_file(path, at, b).unwrap_or(0), &mut m.bytes[..m.pcm.len() * sound.block()]);
                (t.at, t.n) = (0, sound.samples(&m.bytes[..n], &mut m.pcm));
                let whole = t.rate * FADE_MS / 1000;
                for (i, x) in m.pcm[..t.n].iter_mut().enumerate().take(whole.saturating_sub(t.sent) as usize) {
                    *x = (*x as i64 * (t.sent + i as u32) as i64 / whole as i64) as i16;
                }
                if t.n == 0 {
                    return;
                }
            }
            if sys.audio_space() < (t.n - t.at).min(WRITE_MIN) {
                return;
            }
            let n = sys.audio_write(&m.pcm[t.at..t.n]);
            if n == 0 {
                return;
            }
            (t.at, t.sent) = (t.at + n, t.sent + n as u32);
        }
    }

    /// Moment of the film that is heard now. None: no sound, or it is over.
    fn heard(&self) -> Option<u32> {
        let t = &self.track;
        let queued = t.queue.saturating_sub(self.sys.audio_space()) as u32;
        (t.on && queued != 0).then(|| t.from_ms + (t.sent.saturating_sub(queued) as u64 * 1000 / t.rate as u64) as u32)
    }

    fn progress(&self, p: &Player) {
        let film = &self.m.film;
        let at = film.next.saturating_sub(1);
        if let (Some(time), Some(bar)) = (p.time, p.bar) {
            time.set_text(clock(film.head.ms(at)).s());
            let w = at as u64 * 186 / film.head.count.max(1) as u64;
            bar.resize(if film.head.count == 0 { 1 } else { w.clamp(1, 186) as i32 }, 4);
        }
    }

    /// Put a frame on the screen.
    fn show(&mut self, full: bool, at: u32, size: u32) -> bool {
        let m = &mut *self.m;
        let path = m.paths[self.sel].s();
        let sideways = full && m.film.head.w > m.film.head.h;
        let (y, h) = if full { (0, 320) } else { WINDOW };
        if self.sys.film_frame(path, (at, size), (y, h), sideways, m.scratch.bytes()) {
            return true;
        }
        let (tw, th) = if sideways { (320, 240) } else { (240, h as usize) };
        if !decode_to(&mut Part { sys: &self.sys, path, at, size }, Mode::Whole, tw, th, &mut m.frame, &mut m.scratch) {
            return false;
        }
        if sideways {
            for (i, px) in m.turned.iter_mut().enumerate() {
                *px = m.frame[(239 - i % 240) * 320 + i / 240];
            }
        }
        self.sys.blit(0, y, 240, h, if sideways { &m.turned } else { &m.frame });
        true
    }

    /// Show the next frame, leaving out the ones before `frame`.
    fn step(&mut self, p: &mut Player, frame: u32) {
        let (sys, path) = (&self.sys, self.m.paths[self.sel].s());
        let mut read = |at: u32, b: &mut [u8]| sys.read_file(path, at, b).unwrap_or(0);
        let mut last = None;
        loop {
            match self.m.film.next(&mut read) {
                // a frame of no size repeats the one before it
                Some((_, 0)) => {}
                Some(f) => last = Some(f),
                None => p.ended = true,
            }
            if p.ended || self.m.film.next > frame {
                break;
            }
        }
        if let Some((at, size)) = last {
            p.shown = last;
            self.show(p.full, at, size);
        }
    }

    fn jump(&mut self, p: &mut Player, to_ms: u32) {
        let (sys, path) = (&self.sys, self.m.paths[self.sel].s());
        let film = &mut self.m.film;
        let to = film.head.frame_at(to_ms).min(film.head.count.wrapping_sub(1));
        film.seek(to, &mut |at, b| sys.read_file(path, at, b).unwrap_or(0));
        p.ended = false;
        self.step(p, 0);
        self.sync(p);
    }

    /// The clock and the sound go on from the frame on the screen.
    fn sync(&mut self, p: &mut Player) {
        let at = self.m.film.head.ms(self.m.film.next.saturating_sub(1));
        if p.playing && !p.ended {
            self.start_sound(at);
        } else {
            self.stop_sound();
        }
        p.base = self.sys.millis().wrapping_sub(at);
        self.progress(p);
    }

    fn watch(&mut self) -> After {
        let after = self.play();
        self.stop_sound();
        after
    }

    fn play(&mut self) -> After {
        let (sys, path, m) = (&self.sys, self.m.paths[self.sel].s(), &mut self.m.film);
        if !m.open(&mut |at, b| sys.read_file(path, at, b).unwrap_or(0), self.m.scratch.bytes()) {
            return After::List;
        }
        let mut p = Player { playing: true, full: false, ended: false, base: 0, shown: None, second: 0, time: None, bar: None, volume: None };
        self.stage(&mut p);
        self.settle();
        self.jump(&mut p, 0);
        loop {
            self.feed();
            if let Some(heard) = self.heard() {
                // the picture follows the sound
                let now = self.sys.millis();
                if (now.wrapping_sub(p.base).wrapping_sub(heard) as i32).abs() > APART_MS {
                    p.base = now.wrapping_sub(heard);
                }
            }
            let now = self.sys.millis().wrapping_sub(p.base);
            let due = self.m.film.head.ms(self.m.film.next);
            let wait = if p.playing { due.saturating_sub(now).min(if self.track.on { FEED_MS } else { u32::MAX }) } else { u32::MAX };
            let Some(e) = self.sys.poll_event(wait) else {
                let now = self.sys.millis().wrapping_sub(p.base);
                if p.playing && now >= due {
                    self.step(&mut p, self.m.film.head.frame_at(now));
                    if p.second != now / 1000 {
                        p.second = now / 1000;
                        self.progress(&p);
                    }
                    if p.ended {
                        p.playing = false;
                        self.stop_sound();
                        self.redraw(&mut p);
                    }
                }
                continue;
            };
            if e.kind == EV_QUIT {
                return After::Quit;
            }
            if e.kind != EV_KEY_DOWN {
                continue;
            }
            let at = self.m.film.head.ms(self.m.film.next.saturating_sub(1));
            let (sound, sideways) = (self.m.film.head.sound.is_some(), p.full && self.m.film.head.w > self.m.film.head.h);
            match e.key {
                key::UP | key::DOWN if sound && !sideways => self.set_volume(&p, e.key == key::UP),
                // held on its side, the phone's Right points up
                key::LEFT | key::RIGHT if sound && sideways => self.set_volume(&p, e.key == key::RIGHT),
                key::OK | key::CALL => {
                    p.playing = !p.playing;
                    self.redraw(&mut p);
                    if p.playing && p.ended {
                        self.jump(&mut p, 0);
                    } else {
                        self.sync(&mut p);
                    }
                }
                // held on its side, the phone's Down points to the right
                key::RIGHT | key::DOWN => self.jump(&mut p, at + JUMP_MS),
                key::LEFT | key::UP => self.jump(&mut p, at.saturating_sub(JUMP_MS)),
                key::SOFT_R if !p.full => return After::List,
                key::SOFT_L | key::SOFT_R => {
                    p.full = !p.full;
                    self.redraw(&mut p);
                }
                _ => {}
            }
        }
    }

    /// Have the page drawn before the film goes into it: the OS draws changes at most every 16 ms.
    fn settle(&self) {
        let start = self.sys.millis();
        while self.sys.millis().wrapping_sub(start) < 20 {
            self.sys.poll_event(5);
        }
    }

    /// The page again, with the frame that was on it.
    fn redraw(&mut self, p: &mut Player) {
        self.stage(p);
        self.settle();
        if let Some((at, size)) = p.shown {
            self.show(p.full, at, size);
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let Some(ui) = sys.ui() else { return 1 };
    // SAFETY: single-threaded, and `app_main` is entered once per launch.
    let m = unsafe { &mut *core::ptr::addr_of_mut!(MEM) };
    m.n = 0;
    m.scan(&sys, "/", 0);
    let n = m.n;
    m.paths[..n].sort_unstable_by(|a, b| a.s().bytes().map(|c| c.to_ascii_lowercase()).cmp(b.s().bytes().map(|c| c.to_ascii_lowercase())));
    App { sys, ui, m, sel: 0, track: Track::default() }.run();
    0
}
