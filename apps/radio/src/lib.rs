//! FM radio. Left/Right: 0.1 MHz, Up/Down: volume, OK: sound on and off, 1 to 9: saved stations, 4 and 6 held: search,
//! 0: the other face, left soft key: options, *: raw receiver values.
#![cfg_attr(target_os = "none", no_std)]

mod entry;
mod paint;
mod stations;
mod view;

use entry::Entry;
use sc_sdk::*;
use stations::*;

const FILE: &str = "/RADIO.CFG";
const SEEK_DOWN: u16 = key::DIGIT0 + 4;
const SEEK_UP: u16 = key::DIGIT0 + 6;
const POLL_MS: u32 = 60;
const LEVEL_MS: u32 = 500;
const REPEAT_DELAY_MS: u32 = 400;
const REPEAT_MS: u32 = 70;
const SPLASH_MS: u32 = 700;
/// Volume steps; every start is at the quietest one.
/// Stations on one page of the list.
pub(crate) const ROWS: usize = 6;

pub(crate) const FIELD_NAME: u8 = 0;
pub(crate) const FIELD_KEY: u8 = 1;
pub(crate) const FIELD_ICON: u8 = 2;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Job {
    Idle,
    Tuning,
    /// For the next station; `left` kHz of the band are still to be seen.
    Seeking { from: u32, up: bool, left: u32 },
    /// The walk over the whole band.
    Scanning { from: u32 },
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Page {
    Splash,
    Tuner,
    List,
    Scan,
    Freq,
    Save,
    Menu(Menu),
    /// Nothing was found.
    Headphones,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Menu {
    Tuner,
    List,
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Save,
    List,
    Scan,
    Freq,
    Face,
    Listen,
    Edit,
    Remove,
}

impl Menu {
    pub(crate) fn items(self) -> &'static [Action] {
        match self {
            Menu::Tuner => &[Action::Save, Action::List, Action::Scan, Action::Freq, Action::Face],
            Menu::List => &[Action::Listen, Action::Edit, Action::Remove, Action::Scan],
        }
    }
    fn page(self) -> Page {
        match self {
            Menu::Tuner => Page::Tuner,
            Menu::List => Page::List,
        }
    }
}

pub(crate) struct App<'a> {
    sys: Sys<'a>,
    ui: ui::Ui,
    page: Page,
    khz: u32,
    job: Job,
    signal: RadioStatus,
    saved: Stations,
    /// The round face instead of the long scale.
    dial: bool,
    note: &'static str,
    /// The receiver works.
    on: bool,
    muted: bool,
    raw: bool,
    dirty: bool,
    /// Only the signal or the volume changed.
    meters: bool,
    minute: Option<i64>,
    /// The selected station of the list, the selected option.
    sel: usize,
    pick: usize,
    /// The latest stations of the walk (frequency, new), how many it found.
    found: [(u32, bool); 3],
    found_n: usize,
    typed: Typed,
    /// The station being saved, the selected field, and where to go afterwards.
    draft: Station,
    field: u8,
    after: Page,
    entry: Entry,
}

impl App<'_> {
    fn show(&mut self, page: Page) {
        self.page = page;
        self.note = "";
        self.dirty = true;
    }

    fn tune(&mut self, khz: u32) {
        self.khz = khz;
        self.note = "";
        self.start(khz, 0, Job::Tuning);
    }

    fn start(&mut self, khz: u32, seek: i32, job: Job) {
        self.dirty = true;
        self.job = if self.on && self.sys.radio_start(khz, seek) { job } else { Job::Idle };
    }

    fn seek(&mut self, from: u32, up: bool, left: u32) {
        self.start(from, if up { 1 } else { -1 }, Job::Seeking { from, up, left });
    }

    fn scan(&mut self) {
        if self.on {
            self.found_n = 0;
            self.sys.radio_volume(0);
            self.show(Page::Scan);
            self.start(MIN_KHZ, 1, Job::Scanning { from: MIN_KHZ });
        }
    }

    /// The walk is over, or was stopped: what it found stays.
    fn scan_done(&mut self, stopped: bool) {
        self.show(match self.found_n {
            0 if stopped => Page::Tuner,
            0 => Page::Headphones,
            _ => Page::List,
        });
        self.sel = 0;
        if self.found_n > 0 && self.saved.get(self.khz).is_none() {
            self.khz = self.saved.list()[0].khz;
        }
        self.tune(self.khz);
        self.apply_volume();
        self.save();
    }

    /// The volume of the phone, 0 to `VOLUME_MAX`.
    pub(crate) fn heard(&self) -> u8 {
        if self.muted { 0 } else { self.sys.system_volume(0).unwrap_or(1) }
    }

    fn apply_volume(&mut self) {
        let level = match self.sys.system_volume(0) {
            _ if self.muted => 0,
            Some(_) => RADIO_VOLUME_MAX,
            None => 1, // nothing would hold it down
        };
        if self.on && !self.sys.radio_volume(level) {
            self.note = "Прошивка ще не вміє звуку";
        }
    }

    /// To the next station of the band.
    fn hunt(&mut self, up: bool) {
        if !self.on {
            return;
        }
        self.note = "";
        // the search starts one step further: keep that step inside the band
        let from = match (up, self.khz) {
            (true, MAX_KHZ) => MIN_KHZ,
            (false, MIN_KHZ) => MAX_KHZ,
            (_, k) => k,
        };
        self.seek(from, up, MAX_KHZ - MIN_KHZ);
    }

    /// The running tune or search ended.
    fn ended(&mut self, s: RadioStatus) {
        let job = core::mem::replace(&mut self.job, Job::Idle);
        self.dirty = true;
        self.signal = s;
        let station = s.flags & RadioStatus::STATION != 0 && on_grid(s.khz);
        match job {
            Job::Seeking { .. } if station => self.khz = s.khz,
            Job::Seeking { from, up, left } => match seek_next(from, resume(s.khz, up), up, left) {
                Some((at, left)) => self.seek(at, up, left),
                None => {
                    self.tune(self.khz);
                    self.note = "Станцій не знайдено";
                }
            },
            Job::Scanning { from } => {
                if station && s.khz > from {
                    let new = self.saved.position(s.khz).is_none();
                    if !new || self.saved.put(self.saved.draft(s.khz)) {
                        self.found.rotate_right(1);
                        self.found[0] = (s.khz, new);
                        self.found_n += 1;
                    }
                }
                match scan_next(from, if station { s.khz } else { resume(s.khz, true) }) {
                    Some(at) => self.start(at, 1, Job::Scanning { from: at }),
                    None => self.scan_done(false),
                }
            }
            _ => {}
        }
    }

    fn edit(&mut self, khz: u32, after: Page) {
        self.draft = self.saved.get(khz).copied().unwrap_or(self.saved.draft(khz));
        self.field = FIELD_NAME;
        self.entry = Entry::new();
        self.after = after;
        self.show(Page::Save);
    }

    pub(crate) fn action_name(&self, a: Action) -> &'static str {
        match a {
            Action::Save if self.saved.position(self.khz).is_some() => "Змінити станцію",
            Action::Save => "Зберегти станцію",
            Action::List => "Станції",
            Action::Scan => "Автопошук",
            Action::Freq => "Ввести частоту",
            Action::Face if self.dial => "Вигляд: довга шкала",
            Action::Face => "Вигляд: кругла шкала",
            Action::Listen => "Слухати",
            Action::Edit => "Змінити",
            Action::Remove => "Прибрати",
        }
    }

    fn act(&mut self, a: Action) {
        let chosen = self.saved.list().get(self.sel).map(|s| s.khz);
        match a {
            Action::Save => self.edit(self.khz, Page::Tuner),
            Action::List => self.show_list(),
            Action::Scan => self.scan(),
            Action::Freq => {
                self.typed = Typed::default();
                self.show(Page::Freq);
            }
            Action::Face => {
                self.dial = !self.dial;
                self.show(Page::Tuner);
            }
            Action::Listen => {
                self.show(Page::Tuner);
                chosen.into_iter().for_each(|k| self.tune(k));
            }
            Action::Edit => chosen.into_iter().for_each(|k| self.edit(k, Page::List)),
            Action::Remove => {
                chosen.into_iter().for_each(|k| self.saved.remove(k));
                self.sel = self.sel.min(self.saved.list().len().saturating_sub(1));
                self.save();
                self.show(Page::List);
            }
        }
    }

    fn show_list(&mut self) {
        self.sel = self.saved.position(self.khz).unwrap_or(0);
        self.show(Page::List);
    }

    /// False: leave the app.
    fn key(&mut self, k: u16) -> bool {
        self.dirty = true;
        let digit = (key::DIGIT0..key::DIGIT0 + 10).contains(&k).then(|| (k - key::DIGIT0) as u8);
        match self.page {
            Page::Splash => {}
            Page::Tuner => return self.tuner_key(k, digit),
            Page::List => self.list_key(k),
            Page::Scan => {
                if matches!(k, key::OK | key::SOFT_R) {
                    self.scan_done(true);
                }
            }
            Page::Freq => match (k, digit) {
                (_, Some(d)) => {
                    self.note = "";
                    self.typed.push(d);
                }
                (key::OK, _) => match self.typed.khz() {
                    Some(khz) => {
                        self.show(Page::Tuner);
                        self.tune(khz);
                    }
                    None => self.note = "Потрібно від 87,5 до 108",
                },
                (key::SOFT_R, _) => {
                    self.note = "";
                    if !self.typed.pop() {
                        self.show(Page::Tuner);
                    }
                }
                _ => {}
            },
            Page::Save => self.save_key(k, digit),
            Page::Menu(m) => {
                let items = m.items();
                let n = items.len();
                match (k, digit) {
                    (key::UP, _) => self.pick = (self.pick + n - 1) % n,
                    (key::DOWN, _) => self.pick = (self.pick + 1) % n,
                    (key::OK, _) => self.act(items[self.pick]),
                    (_, Some(d)) if (1..=n).contains(&(d as usize)) => self.act(items[d as usize - 1]),
                    (key::SOFT_R, _) => self.show(m.page()),
                    _ => {}
                }
            }
            Page::Headphones => match k {
                key::OK => self.scan(),
                key::SOFT_R => self.show(Page::Tuner),
                _ => {}
            },
        }
        true
    }

    fn menu(&mut self, m: Menu) {
        self.pick = 0;
        self.show(Page::Menu(m));
    }

    fn tuner_key(&mut self, k: u16, digit: Option<u8>) -> bool {
        match (k, digit) {
            (key::LEFT | key::RIGHT, _) => self.tune(step(self.khz, k == key::RIGHT)),
            (key::UP | key::DOWN | key::OK, _) => {
                let muted = self.muted;
                match k {
                    key::OK => self.muted = !self.muted,
                    // from silence the first step only brings the sound back
                    key::UP if self.muted => {}
                    _ => {
                        self.sys.system_volume(if k == key::UP { 1 } else { -1 });
                    }
                }
                self.muted &= k == key::OK;
                self.note = "";
                self.apply_volume();
                (self.dirty, self.meters) = (muted != self.muted, true);
            }
            (key::SOFT_L, _) => self.menu(Menu::Tuner),
            (key::STAR, _) => self.raw = !self.raw,
            (key::SOFT_R, _) => return false,
            (_, Some(0)) => self.dial = !self.dial,
            (_, Some(d)) => match self.saved.by_key(d).map(|s| s.khz) {
                Some(khz) => self.tune(khz),
                None => self.note = "Кнопка порожня",
            },
            _ => {}
        }
        true
    }

    fn list_key(&mut self, k: u16) {
        let n = self.saved.list().len();
        match k {
            key::SOFT_R => self.show(Page::Tuner),
            key::OK if n == 0 => self.scan(),
            _ if n == 0 => {}
            key::UP => self.sel = (self.sel + n - 1) % n,
            key::DOWN => self.sel = (self.sel + 1) % n,
            key::OK => self.act(Action::Listen),
            key::SOFT_L => self.menu(Menu::List),
            _ => {}
        }
    }

    fn save_key(&mut self, k: u16, digit: Option<u8>) {
        let d = &mut self.draft;
        let turn = |v: u8, n: u8| if k == key::RIGHT { (v + 1) % n } else { (v + n - 1) % n };
        match (k, digit) {
            (key::UP, _) => self.field = (self.field + 2) % 3,
            (key::DOWN, _) => self.field = (self.field + 1) % 3,
            (key::LEFT | key::RIGHT, _) if self.field == FIELD_KEY => d.key = turn(d.key, 10),
            (key::LEFT | key::RIGHT, _) if self.field == FIELD_ICON => d.icon = turn(d.icon, ICONS),
            (_, Some(n)) if self.field == FIELD_NAME => self.entry.press(&mut d.name, n, self.sys.millis()),
            (_, Some(n)) if self.field == FIELD_KEY => d.key = n,
            (key::SOFT_L, _) if self.field == FIELD_NAME => self.entry.next_mode(),
            (key::SOFT_R, _) if self.field == FIELD_NAME && !d.name.as_str().is_empty() => self.entry.erase(&mut d.name),
            (key::SOFT_R, _) => self.show(self.after),
            (key::OK, _) => {
                let done = self.saved.put(self.draft);
                self.save();
                self.show(self.after);
                self.note = if done { "Станцію збережено" } else { "Список повний" };
            }
            _ => {}
        }
    }

    fn save(&self) {
        let mut b = [0; FILE_MAX];
        let n = self.saved.encode(self.khz, self.dial, &mut b);
        self.sys.write_file(FILE, &b[..n]);
    }

    fn run(&mut self, screen: &mut view::Screen) {
        let mut held: Option<(u16, u32)> = None;
        let mut asked = self.sys.millis();
        loop {
            if self.dirty {
                self.meters = false;
                self.dirty = false;
                view::draw(self, screen);
            } else if self.meters {
                self.meters = false;
                self.dirty = !view::refresh(self, screen);
                continue;
            }
            let wait = match (held, self.job, self.on) {
                (None, Job::Idle, false) => u32::MAX,
                (None, Job::Idle, true) => LEVEL_MS,
                _ => POLL_MS,
            };
            if let Some(e) = self.sys.poll_event(wait) {
                match e.kind {
                    EV_QUIT => return,
                    EV_KEY_DOWN => {
                        let repeats = match self.page {
                            Page::Tuner => matches!(e.key, key::LEFT | key::RIGHT),
                            Page::List => matches!(e.key, key::UP | key::DOWN),
                            Page::Save => e.key == key::SOFT_R && !self.draft.name.as_str().is_empty(),
                            _ => false,
                        };
                        // these two mean something else when held: decide at the release
                        let two_ways = self.page == Page::Tuner && matches!(e.key, SEEK_DOWN | SEEK_UP);
                        held = (repeats || two_ways).then(|| (e.key, self.sys.millis().wrapping_add(REPEAT_DELAY_MS)));
                        if !two_ways && !self.key(e.key) {
                            return;
                        }
                    }
                    EV_KEY_UP => {
                        if let Some((k @ (SEEK_DOWN | SEEK_UP), _)) = held.take() {
                            self.key(k);
                        }
                    }
                    _ => {}
                }
            }
            let minute = view::minute(self);
            if minute != self.minute {
                self.minute = minute;
                self.meters |= self.page == Page::Tuner;
            }
            let now = self.sys.millis();
            if let Some((k, _)) = held.filter(|h| now.wrapping_sub(h.1) < u32::MAX / 2) {
                if matches!(k, SEEK_DOWN | SEEK_UP) {
                    held = None;
                    self.hunt(k == SEEK_UP);
                    continue;
                }
                // erasing stops at the empty name: the next press leaves the page
                held = (self.page != Page::Save || !self.draft.name.as_str().is_empty()).then_some((k, now.wrapping_add(REPEAT_MS)));
                if held.is_some() {
                    self.key(k);
                }
                continue;
            }
            if self.on && (self.job != Job::Idle || now.wrapping_sub(asked) >= LEVEL_MS) {
                if let Some(s) = self.sys.radio_status() {
                    asked = now;
                    if self.job != Job::Idle {
                        self.ended(s);
                    } else if s != self.signal {
                        self.signal = s;
                        self.meters |= self.page == Page::Tuner;
                    }
                }
            }
        }
    }
}

// Not on the app's stack. The app runs once at a time, on one thread.
static mut SCREEN: view::Screen = view::Screen::new();

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let Some(ui) = sys.ui() else { return 1 };
    // SAFETY: see `SCREEN`.
    let screen = unsafe { &mut *core::ptr::addr_of_mut!(SCREEN) };
    let mut b = [0; FILE_MAX];
    let file = sys.read_file(FILE, 0, &mut b).and_then(|n| Stations::decode(&b[..n]));
    let (saved, khz, dial) = file.unwrap_or((Stations::new(), 100_000, false));
    let mut app = App {
        sys,
        ui,
        page: Page::Splash,
        khz,
        job: Job::Idle,
        signal: RadioStatus::default(),
        saved,
        dial,
        note: "",
        on: false,
        muted: false,
        raw: false,
        dirty: false,
        meters: false,
        minute: None,
        sel: 0,
        pick: 0,
        found: [(0, false); 3],
        found_n: 0,
        typed: Typed::default(),
        draft: saved.draft(khz),
        field: FIELD_NAME,
        after: Page::Tuner,
        entry: Entry::new(),
    };
    view::draw(&app, screen);
    let shown = app.sys.millis();
    app.sys.poll_event(0); // present it: the first start calibrates the receiver
    app.on = app.sys.radio_open();
    while app.sys.millis().wrapping_sub(shown) < SPLASH_MS {
        if app.sys.poll_event(POLL_MS).is_some_and(|e| e.kind == EV_QUIT) {
            app.sys.radio_close();
            return 0;
        }
    }
    app.show(Page::Tuner);
    if app.on {
        app.tune(khz);
        app.apply_volume();
    } else {
        app.note = "Приймач не відповідає";
    }
    app.run(screen);
    app.save();
    app.sys.radio_close();
    0
}
