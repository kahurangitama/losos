//! Voice recorder.
#![cfg_attr(target_os = "none", no_std)]
mod codec;
mod file;
mod play;
mod rec;
mod sound;
mod view;

use app_paint::sin;
use core::cmp::Reverse;
use core::ptr::addr_of_mut;
use file::*;
use play::{Player, GAINS};
use rec::{Fault, Rec};
use sc_sdk::ui::{Ui, WallTime};
use sc_sdk::{bt_send, key, text_entry, Sys, SysApi, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};

const DIR: &str = "/Recordings";
const CONFIG: &str = "/RECORDER.CFG";
const CONFIG_MAGIC: &[u8; 4] = b"DKT1";
const SPLASH_MS: u32 = 1200;
/// A picture this often while something moves.
const FRAME_MS: u32 = 200;
const POLL_MS: u32 = 15;
const REPEAT_DELAY_MS: u32 = 450;
const REPEAT_MS: u32 = 120;
/// Below this much free space (KiB) a recording is not worth starting.
const ROOM_KIB: u32 = 1024;
const JUMP_MS: u32 = 10_000;
/// The peak stays on the level meter this long.
const HOLD_MS: u32 = 1500;
const FILES: usize = 300;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Page {
    Splash,
    Ready,
    Record,
    Cancel,
    Saved,
    List,
    Play,
    Marks,
    MarkMenu,
    Rename,
    RenameMark,
    Delete,
    Full,
    Settings,
    Quality,
    Options,
    About,
    Send,
}

#[derive(Clone, Copy)]
pub(crate) struct Settings {
    quality: Quality,
    /// 0: automatic, or 1..=8.
    gain: u8,
    cut: bool,
    skip: bool,
    dates: bool,
    limit: u8,
    signal: bool,
}
/// Minutes.
const LIMITS: [u32; 5] = [0, 15, 30, 60, 120];
const SETTINGS: usize = 7;
const OPTIONS: usize = 7;

impl Settings {
    fn encode(&self) -> [u8; 11] {
        let mut b = [0; 11];
        b[..4].copy_from_slice(CONFIG_MAGIC);
        b[4..].copy_from_slice(&[self.quality as u8, self.gain, self.cut as u8, self.skip as u8, self.dates as u8, self.limit, self.signal as u8]);
        b
    }
    fn decode(b: &[u8]) -> Option<Self> {
        let &[quality, gain, cut, skip, dates, limit, signal] = b.strip_prefix(CONFIG_MAGIC)? else { return None };
        Some(Settings {
            quality: *Quality::ALL.get(quality as usize)?,
            gain: gain.min(8),
            cut: cut != 0,
            skip: skip != 0,
            dates: dates != 0,
            limit: limit.min(LIMITS.len() as u8 - 1),
            signal: signal != 0,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Entry {
    name: Txt,
    size: u32,
    quality: Quality,
    start: i64,
    ms: u32,
    marks: u8,
}
impl Entry {
    const NONE: Self = Entry { name: Txt::EMPTY, size: 0, quality: Quality::High, start: -1, ms: 0, marks: 0 };
    fn path(&self) -> Txt {
        txt!("{DIR}/{}", self.name.s())
    }
}

/// Our recordings on the card, the newest first.
pub(crate) struct List {
    all: [Entry; FILES],
    n: usize,
}
impl List {
    const fn new() -> Self {
        List { all: [Entry::NONE; FILES], n: 0 }
    }
    fn files(&self) -> &[Entry] {
        &self.all[..self.n]
    }
    fn load(&mut self, sys: &Sys) {
        let (all, mut n) = (&mut self.all, 0);
        sys.dir_each(DIR, |name, size, is_dir| {
            let Ok(s) = core::str::from_utf8(name) else { return };
            let sound = s.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("mp3") || e.eq_ignore_ascii_case("wav"));
            if n < FILES && !is_dir && sound && s.len() <= 80 + 4 && size >= HEAD as u32 {
                all[n] = Entry { name: txt!("{s}"), size, ..Entry::NONE };
                n += 1;
            }
        });
        self.n = 0;
        for i in 0..n {
            let (mut e, mut h) = (self.all[i], [0; PEEK]);
            let got = sys.read_file(e.path().s(), 0, &mut h).unwrap_or(0);
            if let Some((quality, start, ms, marks)) = Info::peek(&h[..got], e.size) {
                (e.quality, e.start, e.ms, e.marks) = (quality, start, ms, marks);
                self.all[self.n] = e;
                self.n += 1;
            }
        }
        self.all[..self.n].sort_unstable_by_key(|e| Reverse((e.start, number(e.name.s()))));
    }
    fn add(&mut self, e: Entry) {
        self.n = (self.n + 1).min(FILES);
        self.all[..self.n].rotate_right(1);
        self.all[0] = e;
    }
    fn remove(&mut self, i: usize) {
        self.all[i..self.n].rotate_left(1);
        self.n -= 1;
    }
    fn next_number(&self) -> u32 {
        self.files().iter().filter_map(|e| number(e.name.s())).max().unwrap_or(0) + 1
    }
}

pub(crate) struct App<'a> {
    sys: Sys<'a>,
    ui: Ui,
    rec: &'static mut Rec,
    play: &'static mut Player,
    list: &'static mut List,
    set: Settings,
    page: Page,
    /// The pages to go back to, with their selected rows.
    behind: [(Page, usize); 8],
    depth: usize,
    /// Selected recording, and row of the other pages.
    sel: usize,
    pick: usize,
    listening: bool,
    /// Level on the meter and its recent peak (in dB), and since when that is shown.
    level: i32,
    top: (i32, u32),
    /// Size and free space of the card, KiB.
    card: Option<(u32, Option<u32>)>,
    fault: Fault,
    note: &'static str,
    text: [u8; 160],
    text_n: usize,
    sent: i32,
    dirty: bool,
}

impl App<'_> {
    fn open(&mut self, page: Page) {
        if self.depth < self.behind.len() {
            self.behind[self.depth] = (self.page, self.pick);
            self.depth += 1;
        }
        self.swap(page);
    }
    /// Show a page in place of this one.
    fn swap(&mut self, page: Page) {
        (self.page, self.pick, self.note, self.dirty) = (page, 0, "", true);
    }
    fn back(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        let (page, pick) = if self.depth == 0 { (Page::Ready, 0) } else { self.behind[self.depth] };
        self.swap(page);
        self.pick = pick;
    }
    /// Start over from the first page.
    fn home(&mut self, page: Page) {
        self.depth = 0;
        if page != Page::Ready {
            self.behind[0] = (Page::Ready, 0);
            self.depth = 1;
        }
        self.swap(page);
    }
    /// The page under a dialog.
    fn under(&self) -> Page {
        if self.depth == 0 { Page::Ready } else { self.behind[self.depth - 1].0 }
    }
    fn entry(&self) -> Option<&Entry> {
        self.list.files().get(self.sel)
    }
    /// Recording time left, if the free space is known.
    fn left(&self, q: Quality) -> Option<u32> {
        self.card.and_then(|c| c.1).map(|kib| q.seconds(kib))
    }

    fn begin(&mut self) {
        self.quiet();
        self.card = self.sys.card_space();
        match self.create() {
            Ok(()) => self.home(Page::Record),
            Err(Fault::Mic) => {
                self.rec.discard(&self.sys);
                self.note = "Мікрофон недоступний";
            }
            Err(f) => {
                self.fault = f;
                self.rec.info = Info::new(self.set.quality, -1);
                self.home(Page::Full);
            }
        }
        self.dirty = true;
    }
    fn create(&mut self) -> Result<(), Fault> {
        match self.card {
            None => return Err(Fault::Card),
            Some((_, Some(free))) if free < ROOM_KIB => return Err(Fault::Full),
            _ => {}
        }
        // New names must be short; the long one is given afterwards. The folder keeps its place if it exists.
        let sys = &self.sys;
        if sys.make_dir("/RECS") && !sys.rename_file("/RECS", &DIR[1..]) {
            sys.remove_file("/RECS");
        }
        let (q, n) = (self.set.quality, self.list.next_number());
        // a renamed recording keeps its short name too: never write over one
        let short = (n..n + 1000).map(|k| txt!("REC{:05}.{}", k % 100_000, if q.wav() { "WAV" } else { "MP3" }));
        let short = short.map(|s| (s, txt!("{DIR}/{}", s.s()))).find(|s| sys.read_file(s.1.s(), 0, &mut [0; 1]).is_none());
        let (short, path) = short.ok_or(Fault::Card)?;
        let start = self.ui.wall_seconds();
        let info = Info::new(q, start.unwrap_or(-1));
        if !sys.write_file(path.s(), &info.head(0)) {
            return Err(Fault::Card);
        }
        let base = match start.filter(|_| self.set.dates).map(WallTime::from_seconds) {
            Some(t) => txt!("{:02}.{:02} {:02}-{:02}", t.day, t.month, t.hour, t.minute),
            None => txt!("Запис {n:03}"),
        };
        let mut name = short;
        for k in 1..20 {
            let s = if k == 1 { txt!("{}.{}", base.s(), q.ext()) } else { txt!("{} ({k}).{}", base.s(), q.ext()) };
            if sys.rename_file(path.s(), s.s()) {
                name = s;
                break;
            }
        }
        if self.set.signal {
            self.beep();
        }
        self.rec.set(&self.sys, self.set.gain, self.set.cut, self.set.skip);
        self.rec.start(&self.sys, DIR, name.s(), info)
    }
    /// A short, very quiet tone.
    fn beep(&self) {
        const RATE: u32 = 16_000;
        const LEN: i32 = 2400;
        self.sys.audio_volume(GAINS[play::FIRST_VOLUME]);
        if !self.sys.audio_open(RATE) {
            return;
        }
        let (space, mut pcm) = (self.sys.audio_space(), [0i16; LEN as usize]);
        for (i, x) in (0..).zip(pcm.iter_mut()) {
            let fade = i.min(LEN - i).min(400);
            *x = (sin(i * 198 % 3600) * 2 * fade / 400) as i16;
        }
        self.sys.audio_write(&pcm);
        for _ in 0..30 {
            if self.sys.audio_space() >= space {
                break;
            }
            self.sys.poll_event(10);
        }
        self.sys.audio_close();
    }

    /// End the recording; `None`: as the user wished.
    fn end(&mut self, fault: Option<Fault>) {
        let ok = self.rec.finish(&self.sys);
        let i = &self.rec.info;
        self.list.add(Entry { name: self.rec.name, size: self.rec.size, quality: i.quality, start: i.start, ms: i.ms, marks: i.marks().len() as u8 });
        self.sel = 0;
        self.card = self.sys.card_space();
        match fault.or((!ok).then_some(Fault::Card)) {
            None => self.home(Page::Saved),
            Some(f) => {
                self.fault = f;
                self.home(Page::Full);
            }
        }
    }

    /// Stop everything that uses the sound hardware.
    fn quiet(&mut self) {
        self.play.stop(&self.sys);
        if self.listening {
            self.sys.mic_close();
            self.listening = false;
        }
    }

    /// Load the selected recording unless it is loaded.
    fn load(&mut self) -> bool {
        let Some(e) = self.entry().copied() else { return false };
        let ok = self.play.path == e.path() || self.play.load(&self.sys, e.path(), e.size);
        if !ok {
            self.play.path = Txt::EMPTY;
            self.note = "Файл не читається";
            self.dirty = true;
        }
        ok
    }
    fn listen(&mut self, replace: bool) {
        if self.load() {
            match replace {
                true if self.under() == Page::Play => self.back(),
                true => self.swap(Page::Play),
                false => self.open(Page::Play),
            }
            if !self.play.playing && !self.play.start(&self.sys) {
                self.note = "Звук недоступний";
            }
        }
    }
    fn marks_changed(&mut self) {
        let n = self.play.info.marks().len();
        if !self.play.save_marks(&self.sys) {
            self.note = "Не вдалося зберегти мітку";
        }
        let sel = self.sel;
        self.list.all[sel].marks = n as u8;
        self.dirty = true;
    }
    fn mark_here(&mut self) {
        let at = self.play.position(&self.sys);
        if self.play.info.add_mark(at).is_some() {
            self.marks_changed();
        }
    }
    /// To the mark before or after this moment.
    fn mark_jump(&mut self, forward: bool) {
        let at = self.play.position(&self.sys);
        let marks = self.play.info.marks().iter().map(|m| m.ms);
        let to = if forward { marks.clone().find(|m| *m > at + 300) } else { marks.rev().find(|m| *m + 1500 < at).or(Some(0)) };
        if let Some(to) = to {
            self.play.seek(&self.sys, to);
        }
    }

    fn rename(&mut self, mark: bool) {
        let old = if mark {
            txt!("{}", self.play.info.marks()[self.pick].name.s())
        } else {
            self.entry().map_or(Txt::EMPTY, |e| txt!("{}", stem(e.name.s())))
        };
        self.text[..old.s().len()].copy_from_slice(old.s().as_bytes());
        self.text_n = old.s().len();
        self.sys.input_open(false);
        let pick = self.pick;
        self.swap(if mark { Page::RenameMark } else { Page::Rename });
        self.pick = pick;
    }
    fn text(&self) -> &str {
        core::str::from_utf8(&self.text[..self.text_n]).unwrap_or("")
    }
    fn store_name(&mut self) {
        self.sys.input_open(false);
        let t = txt!("{}", self.text().trim());
        if self.page == Page::RenameMark {
            self.play.info.name_mark(self.pick, t.s());
            self.marks_changed();
            return self.back();
        }
        let Some(e) = self.entry().copied() else { return self.back() };
        let new = txt!("{}.{}", t.s(), e.quality.ext());
        if new == e.name {
            return self.back();
        }
        if t.s().is_empty() || !self.sys.rename_file(e.path().s(), new.s()) {
            self.note = if t.s().is_empty() { "Назва порожня" } else { "Зайнята або має знаки \\ / : * ? < > |" };
            self.dirty = true;
            return;
        }
        let sel = self.sel;
        self.list.all[sel].name = new;
        if self.play.path == e.path() {
            self.play.path = self.list.all[sel].path();
        }
        self.back();
    }
    fn type_key(&mut self, k: u16) {
        let (old, n) = (self.text, self.text_n);
        let used = match k {
            key::SOFT_L => self.sys.input_key(key::LEFT, &mut self.text, &mut self.text_n),
            key::OK => return self.store_name(),
            _ => self.sys.input_key(k, &mut self.text, &mut self.text_n),
        };
        if used == text_entry::UNUSED && k == key::SOFT_R {
            return self.back();
        }
        if self.text().chars().count() > NAME_CHARS {
            (self.text, self.text_n) = (old, n);
            self.sys.input_open(false);
        }
        self.note = "";
        self.dirty = true;
    }

    fn send(&mut self) {
        self.quiet();
        let Some(e) = self.entry().copied() else { return };
        self.sent = self.sys.bt_send(e.path().s(), e.size).err().unwrap_or(0);
        if self.page == Page::Options { self.swap(Page::Send) } else { self.open(Page::Send) }
    }
    fn delete(&mut self) {
        let Some(e) = self.entry().copied() else { return };
        self.quiet();
        self.play.path = Txt::EMPTY;
        if !self.sys.remove_file(e.path().s()) {
            self.note = "Не вдалося видалити";
            self.dirty = true;
            return;
        }
        let sel = self.sel;
        self.list.remove(sel);
        self.sel = sel.min(self.list.n.saturating_sub(1));
        self.card = self.sys.card_space();
        self.home(Page::List);
    }

    fn change(&mut self, forward: bool) {
        let s = &mut self.set;
        let turn = |v: u8, n: u8| if forward { (v + 1) % n } else { (v + n - 1) % n };
        match self.pick {
            0 => {
                self.open(Page::Quality);
                self.pick = self.set.quality as usize;
                return;
            }
            1 => s.gain = turn(s.gain, 9),
            2 => s.cut = !s.cut,
            3 => s.skip = !s.skip,
            4 => s.dates = !s.dates,
            5 => s.limit = turn(s.limit, LIMITS.len() as u8),
            _ => s.signal = !s.signal,
        }
        self.store_settings();
    }
    fn store_settings(&mut self) {
        if !self.sys.write_file(CONFIG, &self.set.encode()) {
            self.note = "Не збережено на картку";
        }
        self.dirty = true;
    }

    fn option(&mut self, i: usize) {
        self.pick = 0;
        match i {
            0 => self.listen(true),
            1 => self.rename(false),
            2 => self.send(),
            3 if self.load() => self.swap(Page::Marks),
            4 => self.swap(Page::About),
            5 => self.swap(Page::Delete),
            6 => self.swap(Page::Settings),
            _ => {}
        }
    }

    /// Rows of the page that `pick` moves over.
    fn rows(&self) -> usize {
        match self.page {
            Page::Saved => 3,
            Page::Marks => self.play.info.marks().len(),
            Page::MarkMenu | Page::Full => 2,
            Page::Settings => SETTINGS,
            Page::Quality => Quality::ALL.len(),
            Page::Options => OPTIONS,
            _ => 0,
        }
    }

    fn key(&mut self, k: u16) {
        let digit = (key::DIGIT0..=key::DIGIT0 + 9).contains(&k).then(|| (k - key::DIGIT0) as usize);
        self.dirty = true;
        if matches!(self.page, Page::Rename | Page::RenameMark) {
            return self.type_key(k);
        }
        let rows = self.rows();
        let chosen = digit.filter(|d| (1..=rows).contains(d)).map(|d| d - 1).or((k == key::OK).then_some(self.pick));
        if rows > 0 && matches!(k, key::UP | key::DOWN) {
            self.pick = if k == key::DOWN { (self.pick + 1) % rows } else { (self.pick + rows - 1) % rows };
            return;
        }
        match (self.page, k) {
            (Page::Ready, key::OK) => self.begin(),
            (Page::Ready, key::SOFT_L) => self.open(Page::Settings),
            (Page::Ready, key::SOFT_R | key::DOWN) => self.open(Page::List),

            (Page::Record, key::OK) => {
                let paused = !self.rec.paused;
                if self.rec.pause(&self.sys, paused).is_err() {
                    self.end(Some(Fault::Mic));
                }
            }
            (Page::Record, key::SOFT_R) => self.end(None),
            (Page::Record, key::SOFT_L) if self.rec.paused => self.open(Page::Cancel),
            (Page::Record, key::SOFT_L | key::POUND) if !self.rec.paused => {
                let at = self.rec.ms();
                self.rec.info.add_mark(at);
            }
            (Page::Record, key::UP | key::DOWN) => {
                let now = self.rec.step() + 1;
                self.set.gain = if k == key::UP { (now + 1).min(8) } else { (now - 1).max(1) };
                self.rec.set(&self.sys, self.set.gain, self.set.cut, self.set.skip);
            }
            (Page::Cancel, key::SOFT_L) => {
                self.rec.discard(&self.sys);
                self.home(Page::Ready);
            }

            (Page::Saved, key::SOFT_L) => self.home(Page::List),
            (Page::Saved, key::SOFT_R) => self.home(Page::Ready),
            (Page::Saved, _) => match chosen {
                Some(0) => self.listen(false),
                Some(1) => {
                    self.open(Page::Rename);
                    self.rename(false);
                }
                Some(_) => self.send(),
                None => {}
            },

            (Page::List, key::UP | key::DOWN) if self.list.n > 0 => {
                let n = self.list.n;
                self.sel = if k == key::DOWN { (self.sel + 1) % n } else { (self.sel + n - 1) % n };
            }
            (Page::List, key::OK) => self.listen(false),
            (Page::List, key::SOFT_L) if self.list.n > 0 => self.open(Page::Options),
            (Page::Options, key::SOFT_L) => self.option(self.pick),
            (Page::Options, _) if chosen.is_some() => self.option(chosen.unwrap_or(0)),

            (Page::Play, key::OK) => {
                if self.play.playing {
                    self.play.stop(&self.sys);
                } else if !self.play.start(&self.sys) {
                    self.note = "Звук недоступний";
                }
            }
            (Page::Play, key::SOFT_L) => self.open(Page::Options),
            (Page::Play, key::SOFT_R) => {
                self.play.stop(&self.sys);
                self.play.path = Txt::EMPTY;
                self.back();
            }
            (Page::Play, key::UP | key::DOWN) => self.play.set_volume(&self.sys, k == key::UP),
            (Page::Play, key::STAR) => self.play.next_speed(),
            (Page::Play | Page::Marks, key::POUND) => self.mark_here(),
            (Page::Play, key::LEFT | key::RIGHT) => self.jump(k == key::RIGHT),
            (Page::Play, _) => match digit {
                Some(4 | 6) => self.jump(digit == Some(6)),
                Some(1 | 3) => self.mark_jump(digit == Some(3)),
                _ => {}
            },

            (Page::Marks, key::SOFT_L) if rows > 0 => {
                let pick = self.pick;
                self.open(Page::MarkMenu);
                self.behind[self.depth - 1].1 = pick;
            }
            (Page::Marks, _) if chosen.is_some_and(|i| i < rows) => {
                let at = self.play.info.marks()[chosen.unwrap_or(0)].ms;
                self.play.seek(&self.sys, at);
                if self.under() == Page::Play { self.back() } else { self.swap(Page::Play) }
                if !self.play.playing {
                    self.play.start(&self.sys);
                }
            }
            (Page::MarkMenu, _) if chosen.is_some() || k == key::SOFT_L => {
                let mark = self.behind[self.depth - 1].1;
                if chosen.unwrap_or(self.pick) == 0 {
                    self.pick = mark;
                    self.rename(true);
                } else {
                    self.play.info.remove_mark(mark);
                    self.back();
                    self.pick = mark.min(self.play.info.marks().len().saturating_sub(1));
                    self.marks_changed();
                }
            }

            (Page::Delete, key::SOFT_L) => self.delete(),
            (Page::Full, _) if chosen.is_some() => {
                if chosen == Some(0) {
                    self.home(Page::List);
                } else {
                    self.set.quality = Quality::Speech;
                    self.home(Page::Ready);
                    self.store_settings();
                }
            }
            (Page::Settings, key::LEFT | key::RIGHT) if self.pick > 0 => self.change(k == key::RIGHT),
            (Page::Settings, _) if chosen.is_some() => {
                self.pick = chosen.unwrap_or(0);
                self.change(true);
            }
            (Page::Quality, _) if chosen.is_some() => {
                self.set.quality = Quality::ALL[chosen.unwrap_or(0)];
                self.back();
                self.store_settings();
            }
            (Page::Send, key::SOFT_R | key::OK) => {
                let sending = (0..=100).contains(&self.sent);
                if sending {
                    self.sys.bt_send_cancel();
                }
                self.back();
            }
            (Page::About, key::OK) | (_, key::SOFT_R) if !matches!(self.page, Page::Ready | Page::Record) => self.back(),
            _ => {}
        }
    }
    fn jump(&mut self, forward: bool) {
        let at = self.play.position(&self.sys);
        self.play.seek(&self.sys, if forward { at + JUMP_MS } else { at.saturating_sub(JUMP_MS) });
    }

    /// The work between two keys. True while there is some.
    fn work(&mut self) -> bool {
        if self.rec.on {
            if !self.rec.paused {
                if let Err(f) = self.rec.run(&self.sys) {
                    self.end(Some(f));
                } else if self.set.limit > 0 && self.rec.ms() >= LIMITS[self.set.limit as usize] * 60_000 {
                    self.end(None);
                }
            }
            return self.rec.on && !self.rec.paused;
        }
        if self.listening != (self.page == Page::Ready) {
            if self.listening {
                self.sys.mic_close();
                self.listening = false;
            } else if self.note.is_empty() {
                self.rec.set(&self.sys, self.set.gain, false, false);
                self.listening = self.rec.listen(&self.sys, 16_000);
                if !self.listening {
                    self.note = "Мікрофон недоступний";
                    self.dirty = true;
                }
            }
        }
        if self.listening && self.rec.run(&self.sys).is_err() {
            self.listening = false;
        }
        if self.play.playing && self.play.run(&self.sys) {
            self.dirty = true;
        }
        if self.page == Page::Send && (0..=100).contains(&self.sent) {
            let now = self.sys.bt_send_status();
            self.dirty |= now != self.sent;
            self.sent = now;
            return true;
        }
        self.listening || self.play.playing
    }

    /// Let the meter follow the sound: up at once, down slowly.
    fn meter(&mut self) {
        let (now, db) = (self.sys.millis(), sound::db(self.rec.take_level()));
        self.level = db.max(self.level - 5);
        if db >= self.top.0 || now.wrapping_sub(self.top.1) > HOLD_MS {
            self.top = (db, now);
        }
    }

    fn run(&mut self, screen: &mut view::Screen) {
        let mut held: Option<(u16, u32)> = None;
        let mut drawn = self.sys.millis();
        loop {
            let t0 = self.sys.millis();
            let left = self.sys.audio_space() as u32;
            let busy = self.work();
            let now = self.sys.millis();
            unsafe {
                if self.page == Page::Play || self.page == Page::Record {
                    let b = &mut *core::ptr::addr_of_mut!(BENCH);
                    b[0] = b[0].max(now - t0);
                    b[3] = b[3].max(left);
                    b[4] = b[4].max(t0 - b[5]);
                    b[5] = t0;
                } else { BENCH = [0, 0, 0, 0, 0, now]; }
            }
            // a page with moving parts
            let moving = busy && matches!(self.page, Page::Ready | Page::Record | Page::Play);
            if self.dirty || moving && now.wrapping_sub(drawn) >= FRAME_MS {
                (self.dirty, drawn) = (false, now);
                self.meter();
                view::draw(self, screen);
                unsafe { BENCH[1] = self.sys.millis() - now }
            }
            let t1 = self.sys.millis();
            let wait = if busy || held.is_some() { POLL_MS } else { u32::MAX };
            let e = self.sys.poll_event(wait);
            unsafe { BENCH[2] = BENCH[2].max(self.sys.millis() - t1) }
            if let Some(e) = e {
                match e.kind {
                    EV_QUIT => return,
                    EV_KEY_DOWN => {
                        let typing = matches!(self.page, Page::Rename | Page::RenameMark);
                        let repeats = if typing { e.key == key::SOFT_R } else { matches!(e.key, key::UP | key::DOWN) && self.page != Page::Play };
                        held = repeats.then(|| (e.key, self.sys.millis().wrapping_add(REPEAT_DELAY_MS)));
                        self.key(e.key);
                    }
                    EV_KEY_UP => held = None,
                    _ => {}
                }
            }
            let now = self.sys.millis();
            if let Some((k, _)) = held.filter(|h| now.wrapping_sub(h.1) < u32::MAX / 2) {
                // erasing stops at the empty name: the next press leaves the page
                held = (k != key::SOFT_R || self.text_n > 0).then_some((k, now.wrapping_add(REPEAT_MS)));
                if held.is_some() {
                    self.key(k);
                }
            }
        }
    }
}

// Not on the app's stack. The app runs once at a time, on one thread.
pub(crate) static mut BENCH: [u32; 6] = [0; 6];
static mut SCREEN: view::Screen = view::Screen::new();
static mut REC: Rec = Rec::new();
static mut PLAY: Player = Player::new();
static mut LIST: List = List::new();

fn error_text(code: i32) -> &'static str {
    match code {
        bt_send::DENIED => "Диктофону не дозволено Bluetooth",
        bt_send::UNSUPPORTED => "Телефон не вміє надсилати файли",
        bt_send::OFF => "Bluetooth вимкнено",
        bt_send::NOT_PAIRED => "Немає спареного пристрою",
        bt_send::BUSY => "Bluetooth зайнятий",
        bt_send::BAD_FILE => "Файл не читається",
        bt_send::NO_SERVICE => "Пристрій не приймає файли",
        bt_send::REFUSED => "Пристрій відмовився",
        _ => "Не вдалося надіслати",
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let Some(ui) = sys.ui() else { return 1 };
    // SAFETY: see `SCREEN`.
    let (screen, rec, play, list) = unsafe { (&mut *addr_of_mut!(SCREEN), &mut *addr_of_mut!(REC), &mut *addr_of_mut!(PLAY), &mut *addr_of_mut!(LIST)) };
    (rec.on, play.playing, play.path, play.volume) = (false, false, Txt::EMPTY, play::FIRST_VOLUME);
    let mut b = [0; 11];
    let set = sys.read_file(CONFIG, 0, &mut b).and_then(|n| Settings::decode(&b[..n]));
    let mut app = App {
        sys,
        ui,
        rec,
        play,
        list,
        set: set.unwrap_or(Settings { quality: Quality::High, gain: 0, cut: true, skip: false, dates: false, limit: 0, signal: false }),
        page: Page::Splash,
        behind: [(Page::Ready, 0); 8],
        depth: 0,
        sel: 0,
        pick: 0,
        listening: false,
        level: -60,
        top: (-60, 0),
        card: None,
        fault: Fault::Card,
        note: "",
        text: [0; 160],
        text_n: 0,
        sent: 0,
        dirty: false,
    };
    view::draw(&app, screen);
    let shown = app.sys.millis();
    app.sys.poll_event(0); // present it: reading the card takes a while
    app.list.load(&app.sys);
    app.card = app.sys.card_space();
    while app.sys.millis().wrapping_sub(shown) < SPLASH_MS {
        if app.sys.poll_event(POLL_MS).is_some_and(|e| e.kind == EV_QUIT) {
            return 0;
        }
    }
    app.home(Page::Ready);
    app.run(screen);
    if app.rec.on {
        app.end(None);
    }
    app.quiet();
    app.sys.audio_volume(255);
    0
}
