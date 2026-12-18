//! LVGL home screen and launcher. [`Shell`] holds the screens and reacts to keys; [`run`] connects it to a [`System`].
#![no_std]

mod appui;
mod clock;
mod contacts;
mod draw;
mod editor;
mod home;
mod launcher;
mod personal;
mod powerbank;
pub use powerbank::{may_start as power_bank_may_start, must_stop as power_bank_must_stop};
mod pictures;
mod runner;
mod settings;
mod wallpaper;

pub use contacts::Contacts;

pub use runner::{run, Hooks};

use core::fmt::Write;
use draw::*;
use sc_abi::key;
use sc_lvgl::{sym, Align, Font, Obj, Ui};

/// What the shell needs from the outside world.
pub trait Host {
    fn app_count(&self) -> usize;
    fn app_name(&self, index: usize) -> &str;
    /// The app's unique id, shown on its info page.
    fn app_id(&self, _index: usize) -> &str {
        ""
    }
    fn contacts(&self) -> &Contacts;
    /// Pictures that can be used as a wallpaper.
    fn picture_count(&self) -> usize {
        0
    }
    fn picture_name(&self, _index: usize) -> &str {
        ""
    }
}

/// What About phone shows about storage, as `(total, free)` in KiB.
#[derive(Clone, Copy, Default)]
pub struct Info {
    pub card: Option<(u32, Option<u32>)>,
    pub phone: Option<(u32, Option<u32>)>,
}

const BACKLIGHT_TIMES: [(u32, &str); 5] = [(15, "15 seconds"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes"), (0, "Never")];
const LOCK_TIMES: [(u32, &str); 4] = [(0, "Off"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes")];
/// Bars on the volume screen -> gain.
const VOLUMES: [u8; 9] = [0, 12, 24, 40, 64, 96, 140, 190, 255];
/// Name and initial number of volume bars.
const PROFILES: [(&str, usize); 3] = [("General", 8), ("Quiet", 3), ("Silent", 0)];
const FONT_SIZES: [&str; 2] = ["Normal", "Large"];
const MENU_LAYOUTS: [&str; 3] = ["Grid", "List", "Large icon"];

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    None,
    Launch(usize),
    Benchmark,
    DisplayTest,
    /// Load wallpaper choice `n` and show it with [`Shell::preview_wallpaper`].
    PreviewWallpaper(usize),
    /// Keep the previewed wallpaper, which is choice `n`.
    SetWallpaper(usize),
    /// Store what [`Shell::edited_contact`] returns.
    SaveContact,
    DeleteContact(usize),
    /// Add the contacts from the vCard files that are not in the book yet.
    ImportContacts,
    /// Give the SD card to a computer over USB until the user stops it; the host shows progress with
    /// [`Shell::set_usb_line`].
    UsbStorage,
    /// Play a test signal and tune the output chain live; the host runs it (see `Shell::set_tune_rows`).
    AudioTest,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Screen {
    Home,
    Menu,
    Widgets,
    Control,
    Recents,
    Contacts,
    Contact,
    EditContact,
    DeleteContact,
    Hardware,
    Tools,
    Settings,
    Display,
    Brightness,
    Volume,
    Dial,
    Lock,
    Wallpapers,
    WallpaperPreview,
    Theme,
    FontSize,
    Profiles,
    PhoneSettings,
    DateTime,
    Reset,
    About,
    Results,
    /// Hold OK on a launcher entry: Move / Info.
    MenuOptions,
    AppInfo,
    Usb,
    AudioTune,
}

/// Outcome of the last attempt to load or save settings and contacts.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Saving {
    #[default]
    Ready,
    /// The platform has nowhere to save to.
    Unavailable,
    Damaged,
    Failed,
}

/// What the Hardware page shows.
#[derive(Clone, Copy, Default)]
pub struct Hardware {
    pub battery: Option<sc_hal::Battery>,
    /// Shown in place of the ADC reading when there is none.
    pub battery_registers: Option<[u16; 4]>,
    pub rtc: Option<u32>,
    /// Speaker amplifier selector reading (shown on the Hardware page).
    pub pa_reading: Option<u16>,
    pub saving: Saving,
    pub flash: Option<sc_hal::FlashProbe>,
}

pub const BENCH_ROWS: usize = 6;
pub const BENCH_CONFIGS: usize = 3;

#[derive(Clone, Copy, Default)]
pub struct Bench {
    /// (what was timed, average milliseconds under each configuration)
    pub rows: [(&'static str, [u32; BENCH_CONFIGS]); BENCH_ROWS],
    /// clock select register, CP15 control, CP15 cache type
    pub cpu: [u32; 3],
    /// the firmware is executing from RAM
    pub ram_ok: bool,
}

const MAX_ROWS: usize = 48;
/// Entry of `Shell::found` that stands for the "New contact" row.
const NEW_CONTACT: u16 = u16::MAX;
/// Row widgets kept for a long list. They are recycled as the selection moves: enough for the visible rows plus the
/// distance a scroll animation covers.
const POOL: usize = 12;

pub struct Shell {
    screen: Screen,
    sel: usize,
    /// Selection to restore when going back to a parent screen.
    menu_sel: usize,
    contact: usize,
    /// Digits typed into the contact search.
    query: [u8; 16],
    query_len: usize,
    /// Contacts matching the query: list position -> index in [`Contacts`].
    found: [u16; contacts::MAX + 1],
    editor: editor::Editor,
    pub hardware: Hardware,
    /// Where the wallpaper came from: `#2` for a built-in one, a path for a picture, empty if none was chosen.
    wallpaper_source: settings::Source,
    /// Wall-clock seconds minus RTC seconds, and the RTC reading when that was established.
    clock_offset: Option<(i64, u32)>,
    number: [u8; 32],
    number_len: usize,
    dial_from_home: bool,
    /// The first key of the unlock sequence has been pressed.
    unlocking: bool,
    settings_sel: usize,
    brightness: u32,
    /// Volume bars of each profile.
    volumes: [usize; PROFILES.len()],
    profile: usize,
    backlight_time: usize,
    lock_time: usize,
    font_size: usize,
    /// 0 = grid, 1 = list (see `MENU_LAYOUTS`)
    menu_layout: usize,
    /// Launcher order: position -> entry of `MENU`.
    menu_order: [u8; 9],
    /// Arrow keys move the selected launcher entry.
    moving: bool,
    usb_line: &'static str,
    tune_rows: [(&'static str, u8, u8); 10],
    tune_len: usize,
    /// The power bank output is on (the runner switches the pin and turns this off again when the battery is low).
    power_bank: bool,
    /// A switch request for the runner: Some(on).
    power_bank_request: Option<bool>,
    power_bank_supported: bool,
    /// The Date & time editor is editing the alarm (hour and minute only).
    alarm_edit: bool,
    alarm_on: bool,
    alarm_h: u8,
    alarm_m: u8,
    /// Minute (since 2000) the alarm last rang in, so that it rings once.
    alarm_last: Option<u32>,
    /// Set when the alarm goes off; the runner lights the screen and clears it.
    alarm_ring: bool,
    /// What Info shows: a `MENU` entry, or an app (index into the host's list).
    info_entry: Option<usize>,
    info_app: Option<usize>,
    wallpaper: &'static [u8],
    wallpaper_name: Text,
    wallpaper_sel: usize,
    preview: &'static [u8],
    /// The date and time being edited, and whether the next digit starts the selected field over.
    edit: clock::DateTime,
    field_fresh: bool,
    shown_minute: Option<u8>,
    pub info: Info,
    rows: [Option<Obj>; MAX_ROWS],
    count: usize,
    /// Item `i` is drawn by `rows[i % pool]`, when `shown[i % pool] == i`.
    pool: usize,
    shown: [usize; MAX_ROWS],
    row_text: [Option<Obj>; POOL],
    /// Create only `POOL` rows for long lists (off only to benchmark the difference).
    pub recycle: bool,
    list: Option<Obj>,
    /// Menu title, which shows the name of the selected tile.
    menu_title: Option<Obj>,
    row_h: i32,
    list_h: i32,
    scroll: i32,
    toast: Option<Obj>,
    toast_until: u32,
    /// Where the next screen slides in from (pixels, sign = side), set by a key press; 0 = no transition.
    slide: i32,
    /// the next transition is vertical (the control panel dropping down)
    slide_vertical: bool,
    notices: [Option<home::Notice>; home::NOTICES],
    notice_sel: Option<usize>,
    /// launched apps, most recent first
    recent: [usize; home::RECENT],
    recent_len: usize,
    /// the low-battery notice was posted and the battery has not recovered since
    low_battery_posted: bool,
    clock_notice_posted: bool,
    now: u32,
    /// Smooth list scrolling. The benchmark turns it off to time complete frames.
    pub animate: bool,
    pub bench: Bench,
}

/// Screen transition and selection highlight animations.
const SLIDE_PX: i32 = 28;
const SLIDE_MS: u32 = 150;
const FADE_MS: u32 = 110;
const MENU: [&str; 9] = ["Phone", "Contacts", "Messages", "Music", "Camera", "Gallery", "Files", "Settings", "Tools"];
const SETTINGS: [(Icon, &str); 11] = [
    (Icon::Sun, "Display"),
    (Icon::Sym(sym::AUDIO), "Alarm"),
    (Icon::Sym(sym::VOLUME), "Sound"),
    (Icon::Person, "Profiles"),
    (Icon::Sym(sym::WIFI), "Connectivity"),
    (Icon::Sym(sym::SD_CARD), "USB storage"),
    (Icon::Sym(sym::VOLUME), "Audio test"),
    (Icon::Sym(sym::SETTINGS), "Phone settings"),
    (Icon::Info, "About phone"),
    (Icon::Sym(sym::LOOP), "UI benchmark"),
    (Icon::Sym(sym::EYE), "Display test"),
];
/// The character a keypad key types, if it is one that can be dialled.
fn dial_char(k: u16) -> Option<u8> {
    match k {
        key::STAR => Some(b'*'),
        key::POUND => Some(b'#'),
        _ if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) => Some(b'0' + (k - key::DIGIT0) as u8),
        _ => None,
    }
}

impl Shell {
    pub fn new() -> Self {
        Shell {
            screen: Screen::Home,
            sel: 0,
            menu_sel: 0,
            contact: 0,
            query: [0; 16],
            query_len: 0,
            found: [0; contacts::MAX + 1],
            editor: editor::Editor::new(),
            hardware: Hardware::default(),
            wallpaper_source: settings::Source::NONE,
            clock_offset: None,
            number: [0; 32],
            number_len: 0,
            dial_from_home: false,
            unlocking: false,
            settings_sel: 0,
            brightness: 8,
            volumes: PROFILES.map(|p| p.1),
            profile: 0,
            backlight_time: 1,
            lock_time: 2,
            font_size: 0,
            menu_layout: 0,
            menu_order: [0, 1, 2, 3, 4, 5, 6, 7, 8],
            moving: false,
            usb_line: "",
            tune_rows: [("", 0, 0); 10],
            tune_len: 0,
            power_bank: false,
            power_bank_request: None,
            power_bank_supported: false,
            alarm_edit: false,
            alarm_on: false,
            alarm_h: 7,
            alarm_m: 0,
            alarm_last: None,
            alarm_ring: false,
            info_entry: None,
            info_app: None,
            wallpaper: wallpaper::MOUNTAINS,
            wallpaper_name: {
                let mut t = Text::new();
                let _ = t.write_str(wallpaper::BUILT_IN[0]);
                t
            },
            wallpaper_sel: 0,
            preview: wallpaper::MOUNTAINS,
            edit: clock::DEFAULT,
            field_fresh: true,
            shown_minute: None,
            info: Info::default(),
            rows: [None; MAX_ROWS],
            count: 0,
            pool: MAX_ROWS,
            shown: [0; MAX_ROWS],
            row_text: [None; POOL],
            recycle: true,
            list: None,
            menu_title: None,
            row_h: 0,
            list_h: 0,
            scroll: 0,
            toast: None,
            toast_until: 0,
            slide: 0,
            slide_vertical: false,
            notices: [None; home::NOTICES],
            notice_sel: None,
            recent: [0; home::RECENT],
            recent_len: 0,
            low_battery_posted: false,
            clock_notice_posted: false,
            now: 0,
            animate: true,
            bench: Bench::default(),
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn backlight_percent(&self) -> u32 {
        self.brightness * 100 / 8
    }

    /// 0 = never.
    pub fn backlight_timeout_ms(&self) -> u32 {
        BACKLIGHT_TIMES[self.backlight_time].0 * 1000
    }

    /// 0 = never.
    pub fn lock_after_ms(&self) -> u32 {
        LOCK_TIMES[self.lock_time].0 * 1000
    }

    pub fn volume(&self) -> u8 {
        VOLUMES[self.volumes[self.profile]]
    }

    pub fn show<H: Host>(&mut self, ui: &mut Ui, host: &H, screen: Screen, sel: usize) {
        let slide = core::mem::take(&mut self.slide);
        let vertical = core::mem::take(&mut self.slide_vertical);
        let changed = screen != self.screen;
        self.screen = screen;
        self.sel = sel;
        self.rows = [None; MAX_ROWS];
        self.count = 0;
        self.pool = MAX_ROWS;
        self.shown = core::array::from_fn(|i| i);
        self.row_text = [None; POOL];
        self.list = None;
        self.menu_title = None;
        self.scroll = 0;
        self.toast = None;
        let root = ui.clear();
        root.fill(bg(), 0).gradient(bg_bottom());
        match screen {
            Screen::Home => self.home(root),
            Screen::Menu => self.menu(root),
            Screen::Widgets => self.widgets_screen(root),
            Screen::Control => self.control_screen(root),
            Screen::Recents => self.recents_screen(root, host),
            Screen::Contacts => self.contacts(root, host),
            Screen::Contact => self.contact_screen(root, host),
            Screen::EditContact => self.edit_contact_screen(root),
            Screen::DeleteContact => self.delete_contact_screen(root, host),
            Screen::Hardware => self.hardware_screen(root),
            Screen::Volume => self.volume_screen(root),
            Screen::Dial => self.dial(root, host),
            Screen::Lock => self.lock(root),
            Screen::Wallpapers => self.wallpapers(root, host),
            Screen::WallpaperPreview => self.wallpaper_preview(root, host),
            Screen::Theme => self.theme_screen(root),
            Screen::FontSize => self.font_screen(root),
            Screen::Profiles => self.profiles_screen(root),
            Screen::PhoneSettings => self.phone_settings(root),
            Screen::DateTime => self.date_time(root),
            Screen::Reset => self.reset_screen(root),
            Screen::Tools => self.tools(root, host),
            Screen::Settings => self.settings(root),
            Screen::Display => self.display(root),
            Screen::Brightness => self.brightness_screen(root),
            Screen::About => self.about(root, host),
            Screen::Results => self.results(root),
            Screen::MenuOptions => self.menu_options_screen(root),
            Screen::AppInfo => self.app_info_screen(root, host),
            Screen::Usb => self.usb_screen(root),
            Screen::AudioTune => self.tune_screen(root),
        }
        let content = root.child_count();
        status_bar(root);
        for i in 0..self.count.min(MAX_ROWS) {
            self.style_row(i);
        }
        self.reveal(false);
        if self.animate && changed && slide != 0 {
            if vertical {
                root.slide_children_in_y(content, slide, SLIDE_MS);
            } else {
                root.slide_children_in(content, slide, SLIDE_MS);
            }
        }
    }

    /// The widget showing item `i`, if it is on screen.
    fn row_obj(&self, i: usize) -> Option<Obj> {
        let slot = i % self.pool;
        if self.shown[slot] == i { self.rows[slot] } else { None }
    }

    fn style_row(&self, i: usize) {
        let slot = i % self.pool;
        if self.shown[slot] != i {
            return;
        }
        let Some(r) = self.rows[slot] else { return };
        let on = i == self.sel;
        if self.screen == Screen::Menu && self.menu_layout == 0 {
            r.fill_opa(sel(), if on { 70 } else { 0 }, 16).border(accent(), if on { 2 } else { 0 });
        } else {
            r.fill_opa(sel(), if on { 255 } else { 0 }, 8).gradient(sel_bottom()).border(accent(), if on { 1 } else { 0 });
        }
    }

    /// Scroll the list so that the selected row is fully visible.
    fn reveal(&mut self, animated: bool) {
        let Some(list) = self.list else { return };
        let top = self.sel as i32 * self.row_h;
        let mut y = self.scroll;
        if top < y {
            y = top;
        } else if top + self.row_h > y + self.list_h {
            y = top + self.row_h - self.list_h;
        }
        if y != self.scroll {
            self.scroll = y;
            list.scroll_to(y, animated);
        }
    }

    fn select<H: Host>(&mut self, host: &H, i: usize) {
        let old = core::mem::replace(&mut self.sel, i);
        self.style_row(old);
        self.populate(host);
        self.style_row(i);
        if self.animate && old != i {
            // the highlight fades from the old row to the new one
            let full = if self.screen == Screen::Menu && self.menu_layout == 0 { 70 } else { 255 };
            if let Some(r) = self.row_obj(old) {
                r.fade_fill(full, 0, FADE_MS);
            }
            if let Some(r) = self.row_obj(i) {
                r.fade_fill(0, full, FADE_MS);
            }
        }
        if let Some(t) = self.menu_title {
            t.set_text(MENU[self.menu_order[i.min(8)] as usize]);
        }
        self.reveal(self.animate);
    }

    /// Point the recycled rows of a long list at the items around the selection.
    fn populate<H: Host>(&mut self, host: &H) {
        if self.pool >= self.count {
            return;
        }
        let first = self.sel.saturating_sub(self.pool / 2).min(self.count - self.pool);
        for i in first..first + self.pool {
            let slot = i % self.pool;
            if self.shown[slot] == i {
                continue;
            }
            self.shown[slot] = i;
            if let (Some(r), Some(t)) = (self.rows[slot], self.row_text[slot]) {
                r.set_y(i as i32 * self.row_h + 1);
                t.set_text(contact_label(host, self.found[i]));
            }
            self.style_row(i);
        }
    }

    fn step<H: Host>(&mut self, host: &H, delta: i32) {
        if self.count > 0 {
            self.select(host, (self.sel as i32 + delta).rem_euclid(self.count as i32) as usize);
        }
    }

    fn toast(&mut self, ui: &Ui, text: &str) {
        let t = match self.toast {
            Some(t) => t,
            None => {
                let b = ui.screen().rect(20, 246, 200, 36).fill(0x22313f, 10).border(accent(), 1);
                let l = b.label(0, 10, 198, Font::S12, TEXT, Align::Center, "");
                self.toast = Some(l);
                if self.animate {
                    b.slide_in_y(36, 160);
                }
                l
            }
        };
        t.set_text(text);
        self.toast_until = self.now.wrapping_add(1800);
    }

    /// Call regularly: expires the toast and keeps the clock current.
    pub fn tick<H: Host>(&mut self, ui: &mut Ui, host: &H, now_ms: u32) {
        self.now = now_ms;
        self.update_notices(ui, host);
        self.check_alarm(ui, host);
        self.editor.tick(now_ms);
        let minute = clock::get(now_ms).map(|t| t.minute);
        if minute != self.shown_minute {
            self.shown_minute = minute;
            if matches!(self.screen, Screen::Home | Screen::Lock) && self.toast.is_none() {
                self.show(ui, host, self.screen, self.sel);
            }
        }
        if self.toast.is_some() && now_ms.wrapping_sub(self.toast_until) < u32::MAX / 2 {
            let (s, sel, scroll) = (self.screen, self.sel, self.scroll);
            self.show(ui, host, s, sel);
            if let Some(l) = self.list {
                self.scroll = scroll;
                l.scroll_to(scroll, false);
            }
        }
    }

    pub fn key<H: Host>(&mut self, ui: &mut Ui, host: &mut H, k: u16) -> Action {
        let action = self.key_inner(ui, host, k);
        if let Action::Launch(i) = action {
            self.push_recent(i);
        }
        action
    }

    /// Open the control panel: it drops down from the top.
    pub fn open_control<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        if self.animate {
            self.slide = -40;
            self.slide_vertical = true;
        }
        self.show(ui, host, Screen::Control, 0);
    }

    /// Open the recent apps.
    pub fn open_recents<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.slide = if self.animate { SLIDE_PX } else { 0 };
        self.show(ui, host, Screen::Recents, 0);
    }

    fn key_inner<H: Host>(&mut self, ui: &mut Ui, host: &mut H, k: u16) -> Action {
        use Screen::*;
        let ok = k == key::OK || k == key::SOFT_L || k == key::CALL;
        let back = k == key::SOFT_R;
        // Any screen this key opens slides in: from the right going deeper, from the left going back.
        self.slide = if matches!(k, key::UP | key::DOWN | key::LEFT | key::RIGHT) {
            0
        } else if back && !matches!(self.screen, Home | Lock) {
            -SLIDE_PX
        } else {
            SLIDE_PX
        };
        match self.screen {
            Home => match k {
                key::LEFT => {
                    self.slide = -SLIDE_PX;
                    self.show(ui, host, Widgets, 0)
                }
                key::RIGHT => {
                    self.slide = SLIDE_PX;
                    self.show(ui, host, Menu, 0)
                }
                key::UP => {
                    self.move_notice(-1);
                    self.show(ui, host, Home, 0)
                }
                key::DOWN => {
                    self.move_notice(1);
                    self.show(ui, host, Home, 0)
                }
                key::OK if self.notice_target().is_some() => match self.notice_target() {
                    Some(home::NoticeKind::LowBattery) => self.show(ui, host, Hardware, 0),
                    Some(home::NoticeKind::Alarm) => {
                        self.drop_notice(home::NoticeKind::Alarm);
                        self.show(ui, host, Home, 0)
                    }
                    _ => {
                        self.edit = clock::get(self.now).unwrap_or(clock::DEFAULT);
                        self.field_fresh = true;
                        self.show(ui, host, DateTime, 0)
                    }
                },
                key::SOFT_L | key::OK => self.show(ui, host, Menu, 0),
                key::SOFT_R => self.open_contacts(ui, host),
                _ if k == key::CALL || dial_char(k).is_some() => {
                    self.number_len = 0;
                    if let Some(c) = dial_char(k) {
                        self.number[0] = c;
                        self.number_len = 1;
                    }
                    self.dial_from_home = true;
                    self.show(ui, host, Dial, 0)
                }
                _ => {}
            },
            Widgets => match k {
                key::RIGHT | key::SOFT_R | key::OK => {
                    self.slide = SLIDE_PX;
                    self.show(ui, host, Home, 0)
                }
                _ => {}
            },
            Control => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                key::LEFT | key::RIGHT => {
                    self.control_adjust(if k == key::LEFT { -1 } else { 1 });
                    self.show(ui, host, Control, self.sel)
                }
                _ if back => {
                    self.slide = 0;
                    self.show(ui, host, Home, 0)
                }
                _ => {}
            },
            Recents => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => {
                    self.slide = -SLIDE_PX;
                    self.show(ui, host, Home, 0)
                }
                _ if ok && self.count > 0 => return Action::Launch(self.recent[self.sel]),
                _ => {}
            },
            Lock => match k {
                key::SOFT_L => {
                    self.unlocking = true;
                    self.show(ui, host, Lock, 0)
                }
                key::STAR if self.unlocking => self.show(ui, host, Home, 0),
                _ => {
                    self.unlocking = false;
                    self.show(ui, host, Lock, 0)
                }
            },
            Dial => match dial_char(k) {
                Some(c) if self.number_len < self.number.len() => {
                    self.number[self.number_len] = c;
                    self.number_len += 1;
                    self.show(ui, host, Dial, 0)
                }
                Some(_) => {}
                None if back && self.number_len > 0 => {
                    self.number_len -= 1;
                    self.show(ui, host, Dial, 0)
                }
                None if back && self.dial_from_home => self.show(ui, host, Home, 0),
                None if back => self.show(ui, host, Menu, self.menu_sel),
                None if ok => self.toast(ui, "Calls are not available yet"),
                None => {}
            },
            Menu if self.moving => {
                let grid = self.menu_layout == 0; // list and large icon move one place at a time
                let to = match k {
                    key::LEFT => self.sel.checked_sub(1),
                    key::RIGHT => Some(self.sel + 1),
                    key::UP => self.sel.checked_sub(if grid { 3 } else { 1 }),
                    key::DOWN => Some(self.sel + if grid { 3 } else { 1 }),
                    _ => None,
                };
                match to {
                    Some(t) if t < 9 => {
                        self.menu_order.swap(self.sel, t);
                        self.menu_sel = t;
                        self.show(ui, host, Menu, t);
                    }
                    Some(_) => {}
                    None if ok || back => {
                        self.moving = false;
                        self.show(ui, host, Menu, self.sel);
                        self.toast(ui, "Order saved");
                    }
                    None => {}
                }
            }
            Menu if self.menu_layout == 2 && matches!(k, key::LEFT | key::RIGHT | key::UP | key::DOWN) => {
                let next = if matches!(k, key::LEFT | key::UP) { (self.sel + 8) % 9 } else { (self.sel + 1) % 9 };
                self.show(ui, host, Menu, next);
            }
            Menu => match k {
                key::LEFT => self.step(host, -1),
                key::RIGHT => self.step(host, 1),
                key::UP => self.step(host, if self.menu_layout == 0 { -3 } else { -1 }),
                key::DOWN => self.step(host, if self.menu_layout == 0 { 3 } else { 1 }),
                _ if back => self.show(ui, host, Home, 0),
                _ if ok => {
                    self.menu_sel = self.sel;
                    match MENU[self.menu_order[self.sel] as usize] {
                        "Phone" => {
                            self.number_len = 0;
                            self.dial_from_home = false;
                            self.show(ui, host, Dial, 0)
                        }
                        "Contacts" => self.open_contacts(ui, host),
                        "Settings" => self.show(ui, host, Settings, 0),
                        "Tools" => self.show(ui, host, Tools, 0),
                        name @ ("Music" | "Gallery" | "Files") => match find_app(host, name) {
                            Some(i) => return Action::Launch(i),
                            None => self.toast(ui, "App is not on the SD card"),
                        },
                        _ => self.toast(ui, "Not available yet"),
                    }
                }
                _ => {}
            },
            Contacts => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back && self.query_len > 0 => {
                    self.query_len -= 1;
                    self.show(ui, host, Contacts, 0)
                }
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok && self.count > 0 && self.found[self.sel] == NEW_CONTACT => {
                    self.editor.open(None, "", "");
                    self.show(ui, host, EditContact, 0)
                }
                _ if ok && self.count > 0 => {
                    self.contact = self.sel;
                    self.show(ui, host, Contact, 0)
                }
                _ => {
                    if let Some(c @ b'0'..=b'9') = dial_char(k) {
                        if self.query_len < self.query.len() {
                            self.query[self.query_len] = c;
                            self.query_len += 1;
                            self.show(ui, host, Contacts, 0)
                        }
                    }
                }
            },
            Contact => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => {
                    self.show(ui, host, Contacts, self.contact);
                }
                _ if ok => match self.sel {
                    0 => self.toast(ui, "Calls are not available yet"),
                    1 => self.toast(ui, "Messages are not available yet"),
                    2 => {
                        let i = self.found[self.contact] as usize;
                        let all = host.contacts();
                        self.editor.open(Some(i), all.name(i), all.number(i));
                        self.show(ui, host, EditContact, 0)
                    }
                    _ => self.show(ui, host, DeleteContact, 0),
                },
                _ => {}
            },
            DeleteContact => {
                if back {
                    self.show(ui, host, Contact, 3)
                } else if ok {
                    return Action::DeleteContact(self.found[self.contact] as usize);
                }
            }
            EditContact => match self.editor.key(k, self.now) {
                editor::Outcome::Editing => self.show(ui, host, EditContact, 0),
                editor::Outcome::Save => return Action::SaveContact,
                editor::Outcome::Cancel if self.editor.contact().is_some() => self.show(ui, host, Contact, 2),
                editor::Outcome::Cancel => self.show(ui, host, Contacts, 0),
            },
            MenuOptions => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => {
                    let to = if self.info_app.is_some() { Tools } else { Menu };
                    self.show(ui, host, to, self.menu_sel)
                }
                _ if ok => {
                    if self.sel == 0 && self.info_app.is_none() {
                        self.moving = true;
                        self.show(ui, host, Menu, self.menu_sel);
                        self.toast(ui, "Arrows move it, OK drops it");
                    } else {
                        self.show(ui, host, AppInfo, 0)
                    }
                }
                _ => {}
            },
            Usb | AudioTune => {}
            AppInfo => match k {
                _ if back || ok => {
                    let to = if self.info_app.is_some() { Tools } else { Menu };
                    self.show(ui, host, to, self.menu_sel)
                }
                _ => {}
            },
            Tools => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok && self.count > 0 => return Action::Launch(self.sel),
                _ => {}
            },
            Settings => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok => {
                    self.settings_sel = self.sel;
                    match SETTINGS[self.sel].1 {
                        "USB storage" => return Action::UsbStorage,
                        "Audio test" => return Action::AudioTest,
                        "Alarm" => {
                            self.alarm_edit = true;
                            self.edit = clock::DateTime { hour: self.alarm_h, minute: self.alarm_m, ..clock::DEFAULT };
                            self.field_fresh = true;
                            self.show(ui, host, DateTime, 0)
                        }
                        "Display" => self.show(ui, host, Display, 0),
                        "Sound" => self.show(ui, host, Volume, 0),
                        "Profiles" => self.show(ui, host, Profiles, self.profile),
                        "Phone settings" => self.show(ui, host, PhoneSettings, 0),
                        "About phone" => self.show(ui, host, About, 0),
                        "UI benchmark" => return Action::Benchmark,
                        "Display test" => return Action::DisplayTest,
                        _ => self.toast(ui, "Not available yet"),
                    }
                }
                _ => {}
            },
            Display => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Settings, self.settings_sel),
                _ if ok => match self.sel {
                    0 => self.show(ui, host, Wallpapers, self.wallpaper_sel),
                    1 => self.show(ui, host, Theme, theme_index()),
                    2 => self.show(ui, host, Brightness, 0),
                    4 => self.show(ui, host, FontSize, self.font_size),
                    3 => {
                        self.backlight_time = (self.backlight_time + 1) % BACKLIGHT_TIMES.len();
                        self.show(ui, host, Display, 3)
                    }
                    _ => {
                        self.lock_time = (self.lock_time + 1) % LOCK_TIMES.len();
                        self.show(ui, host, Display, 5)
                    }
                },
                _ => {}
            },
            Volume => match k {
                key::LEFT | key::DOWN | key::RIGHT | key::UP => {
                    let up = k == key::RIGHT || k == key::UP;
                    let v = &mut self.volumes[self.profile];
                    *v = if up { (*v + 1).min(8) } else { v.saturating_sub(1) };
                    self.show(ui, host, Volume, 0);
                }
                _ if ok || back => self.show(ui, host, Settings, self.settings_sel),
                _ => {}
            },
            Brightness => match k {
                key::LEFT | key::DOWN | key::RIGHT | key::UP => {
                    let up = k == key::RIGHT || k == key::UP;
                    self.brightness = if up { (self.brightness + 1).min(8) } else { (self.brightness - 1).max(1) };
                    self.show(ui, host, Brightness, 0);
                }
                _ if ok || back => self.show(ui, host, Display, 2),
                _ => {}
            },
            Wallpapers | WallpaperPreview | Theme | FontSize | Profiles | PhoneSettings | DateTime | Reset => {
                return self.personal_key(ui, host, k);
            }
            About if k == key::SOFT_L || k == key::OK => self.show(ui, host, Hardware, 0),
            Hardware => {
                if ok || back {
                    self.show(ui, host, About, 0)
                }
            }
            About | Results => {
                if ok || back {
                    self.show(ui, host, Settings, self.settings_sel)
                }
            }
        }
        Action::None
    }

    fn open_contacts<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.query_len = 0;
        // the first contact, below the "New contact" row
        self.show(ui, host, Screen::Contacts, (!host.contacts().is_empty()) as usize);
    }

    fn lock(&mut self, root: Obj) {
        root.image(240, 320, self.wallpaper);
        self.clock_face(root);
        let card = root.rect(14, 222, 212, 62).fill_opa(0x0c1626, 185, 10);
        card.label(0, 13, 212, Font::S14, TEXT, Align::Center, "Keypad locked");
        let hint = if self.unlocking { "Now press *" } else { "Press Unlock, then *" };
        card.label(0, 35, 212, Font::S12, if self.unlocking { accent() } else { SUB }, Align::Center, hint);
        softkeys(root, "Unlock", "");
    }

    fn dial<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Phone");
        let typed = &self.number[..self.number_len];
        let text = core::str::from_utf8(typed).unwrap_or("");
        let font = match self.number_len {
            0..=12 => Font::S28,
            13..=19 => Font::S18,
            _ => Font::S12,
        };
        let card = root.rect(8, 66, 224, 64).fill_opa(card(), 140, 10);
        if text.is_empty() {
            card.label(0, 24, 224, Font::S14, SUB, Align::Center, "Enter a number");
        } else {
            card.label(4, if font == Font::S28 { 17 } else { 23 }, 216, font, TEXT, Align::Center, text);
        }
        if let Some(i) = host.contacts().find_number(typed) {
            avatar(root, 100, 156, 40, 0x4f7be0);
            root.label(8, 205, 224, Font::S16, accent(), Align::Center, host.contacts().name(i)).ellipsis(20);
            root.label(0, 230, 240, Font::S12, SUB, Align::Center, host.contacts().number(i));
        }
        softkeys(root, "Call", if text.is_empty() { "Back" } else { "Delete" });
    }

    fn home(&mut self, root: Obj) {
        root.image(240, 320, self.wallpaper);
        self.clock_face(root);
        self.notice_cards(root);
        softkeys(root, "Menu", "Contacts");
    }

    fn menu(&mut self, root: Obj) {
        if self.menu_layout == 1 {
            return self.menu_list(root);
        }
        if self.menu_layout == 2 {
            return self.menu_big(root);
        }
        self.menu_title = Some(title(root, MENU[self.menu_order[self.sel.min(8)] as usize]));
        root.rect(12, 50, 216, 1).fill(line(), 0);
        for (i, (top, bottom, ic)) in self.menu_tiles().into_iter().enumerate() {
            let (x, y) = (10 + (i as i32 % 3) * 75, 58 + (i as i32 / 3) * 78);
            self.rows[i] = Some(root.rect(x, y, 70, 70));
            let t = root.rect(x + 7, y + 7, 56, 56).fill(top, 14).gradient(bottom);
            icon(t, ic, 16, 16, TEXT);
        }
        self.count = 9;
        softkeys(root, "Select", "Back");
    }

    /// Colours (top, bottom) and glyph of each launcher entry, in `MENU` order.
    fn menu_tiles(&self) -> [(u32, u32, Icon); 9] {
        let base = [
            (0x2fb457, 0x157a35, Icon::Sym(sym::CALL)),
            (0xd98a3d, 0xa65c1c, Icon::People),
            (0xf7a823, 0xd17d08, Icon::Sym(sym::ENVELOPE)),
            (0xe0447e, 0xa81f55, Icon::Sym(sym::AUDIO)),
            (0x8b55e6, 0x5b2fb0, Icon::Camera),
            (0x2f8cf0, 0x1558b8, Icon::Sym(sym::IMAGE)),
            (0xf2b032, 0xc98410, Icon::Sym(sym::DIRECTORY)),
            (0x66717e, 0x3d4650, Icon::Sym(sym::SETTINGS)),
            (0x5a6573, 0x343c46, Icon::Grid),
        ];
        core::array::from_fn(|i| base[self.menu_order[i] as usize])
    }

    /// The launcher as a list: a small coloured tile and the name on each row.
    fn menu_list(&mut self, root: Obj) {
        title(root, "Menu");
        let l = self.make_list(root, 54, 234, 39);
        for (i, (top, bottom, ic)) in self.menu_tiles().into_iter().enumerate() {
            let r = l.rect(2, i as i32 * 39 + 1, 219, 36);
            let t = r.rect(8, 4, 28, 28).fill(top, 8).gradient(bottom);
            icon(t, ic, 2, 2, TEXT);
            r.label(48, 10, 150, Font::S14, TEXT, Align::Left, MENU[self.menu_order[i] as usize]);
            r.label(192, 11, 18, Font::S12, TEXT, Align::Right, sym::RIGHT);
            self.rows[i] = Some(r);
        }
        self.count = MENU.len();
        softkeys(root, "Select", "Back");
    }

    fn make_list(&mut self, root: Obj, y: i32, h: i32, row_h: i32) -> Obj {
        let l = root.rect(6, y, 228, h).scrollable();
        self.list = Some(l);
        self.row_h = row_h;
        self.list_h = h;
        l
    }

    fn contacts<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Contacts");
        let all = host.contacts();
        let query = &self.query[..self.query_len];
        self.count = 0;
        if query.is_empty() {
            self.found[0] = NEW_CONTACT;
            self.count = 1;
        }
        for i in 0..all.len() {
            if all.matches(i, query) {
                self.found[self.count] = i as u16;
                self.count += 1;
            }
        }
        self.sel = self.sel.min(self.count.saturating_sub(1));
        let s = root.rect(12, 53, 216, 30).fill(card(), 8);
        icon(s, Icon::Search, 8, 5, SUB);
        match core::str::from_utf8(query) {
            Ok(q) if !q.is_empty() => s.label(34, 7, 170, Font::S14, TEXT, Align::Left, q),
            _ => s.label(34, 8, 170, Font::S12, SUB, Align::Left, "Type to search"),
        };
        if all.is_empty() {
            root.label(0, 180, 240, Font::S14, SUB, Align::Center, "No contacts");
            root.label(0, 204, 240, Font::S12, SUB, Align::Center, "Add one, or put .vcf files in the");
            root.label(0, 220, 240, Font::S12, SUB, Align::Center, "vCard folder on the memory card");
        } else if self.count == 0 {
            root.label(0, 150, 240, Font::S14, SUB, Align::Center, "No matches");
        }
        softkeys(root, if self.count > 0 { "Open" } else { "" }, if query.is_empty() { "Back" } else { "Delete" });
        let l = self.make_list(root, 89, 200, 40);
        let rows = if self.recycle { POOL.min(self.count) } else { self.count.min(MAX_ROWS) };
        if rows < self.count {
            self.pool = rows;
            // gives the list its full scroll height
            l.rect(0, self.count as i32 * 40 - 1, 1, 1);
        }
        let first = self.sel.saturating_sub(rows / 2).min(self.count - rows);
        for i in first..first + rows {
            let slot = i % self.pool;
            let r = l.rect(2, i as i32 * 40 + 1, 219, 37);
            avatar(r, 8, 3, 30, 0x3a4858);
            let t = r.label(50, 10, 165, Font::S14, TEXT, Align::Left, contact_label(host, self.found[i])).ellipsis(17);
            self.rows[slot] = Some(r);
            self.shown[slot] = i;
            if slot < POOL {
                self.row_text[slot] = Some(t);
            }
        }
    }

    fn contact_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let all = host.contacts();
        let i = self.found[self.contact] as usize;
        avatar(root, 90, 30, 60, 0x4f7be0);
        root.label(8, 98, 224, Font::S18, TEXT, Align::Center, all.name(i)).ellipsis(22);
        let number = if all.number(i).is_empty() { "No number" } else { all.number(i) };
        root.label(0, 124, 240, Font::S14, TEXT, Align::Center, number);
        let items = [
            (Icon::Sym(sym::CALL), "Call"),
            (Icon::Sym(sym::ENVELOPE), "Send message"),
            (Icon::Sym(sym::EDIT), "Edit"),
            (Icon::Sym(sym::TRASH), "Delete"),
        ];
        for (i, (ic, t)) in items.into_iter().enumerate() {
            let r = root.rect(8, 155 + i as i32 * 34, 224, 33);
            icon(r, ic, 14, 7, TEXT);
            r.label(50, 8, 170, Font::S14, TEXT, Align::Left, t);
            self.rows[i] = Some(r);
        }
        self.count = 4;
        softkeys(root, "Select", "Back");
    }

    fn tools<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Tools");
        let l = self.make_list(root, 56, 234, 39);
        self.count = host.app_count().min(MAX_ROWS);
        if self.count == 0 {
            root.label(0, 140, 240, Font::S14, SUB, Align::Center, "No apps on the SD card");
        }
        for i in 0..self.count {
            let r = l.rect(2, i as i32 * 39 + 1, 219, 36);
            icon(r, Icon::Grid, 12, 6, TEXT);
            r.label(48, 10, 165, Font::S14, TEXT, Align::Left, host.app_name(i));
            self.rows[i] = Some(r);
        }
        softkeys(root, "Open", "Back");
    }

    fn settings(&mut self, root: Obj) {
        title(root, "Settings");
        let l = self.make_list(root, 54, 234, 39);
        for (i, (ic, t)) in SETTINGS.into_iter().enumerate() {
            let r = l.rect(2, i as i32 * 39 + 1, 219, 36);
            icon(r, ic, 10, 7, TEXT);
            r.label(44, 10, 150, Font::S14, TEXT, Align::Left, t);
            r.label(192, 11, 18, Font::S12, TEXT, Align::Right, sym::RIGHT);
            if i + 1 < SETTINGS.len() {
                l.rect(14, i as i32 * 39 + 38, 196, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = SETTINGS.len();
        softkeys(root, "Select", "Back");
    }

    fn display(&mut self, root: Obj) {
        title(root, "Display");
        let items = [
            ("Wallpaper", self.wallpaper_name.as_str()),
            ("Theme", THEMES[theme_index()].name),
            ("Brightness", ""),
            ("Backlight time", BACKLIGHT_TIMES[self.backlight_time].1),
            ("Font size", FONT_SIZES[self.font_size]),
            ("Auto-lock", LOCK_TIMES[self.lock_time].1),
        ];
        for (i, (k, v)) in items.into_iter().enumerate() {
            let y = 54 + i as i32 * 39;
            let r = root.rect(8, y, 224, 36);
            r.label(10, 10, 130, Font::S14, TEXT, Align::Left, k);
            r.label(120, 11, 93, Font::S12, SUB, Align::Right, v).ellipsis(15);
            if i == 2 {
                for b in 0..8 {
                    r.rect(118 + b * 12, 12, 10, 12).fill(if (b as u32) < self.brightness { accent() } else { off() }, 3);
                }
            }
            if i + 1 < items.len() {
                root.rect(18, y + 37, 206, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = items.len();
        softkeys(root, "Select", "Back");
    }

    fn brightness_screen(&mut self, root: Obj) {
        title(root, "Brightness");
        sun(root, 94, 72, 52, TEXT);
        for b in 0..8 {
            root.rect(21 + b * 25, 160, 22, 22).fill(if (b as u32) < self.brightness { accent() } else { off() }, 5);
        }
        for (x, s) in [(32, sym::MINUS), (148, sym::PLUS)] {
            let b = root.rect(x, 206, 60, 34).fill(card(), 10);
            b.label(0, 9, 60, Font::S16, TEXT, Align::Center, s);
        }
        softkeys(root, "OK", "Back");
    }

    fn volume_screen(&mut self, root: Obj) {
        title(root, "Volume");
        let volume = self.volumes[self.profile];
        root.label(0, 126, 240, Font::S12, SUB, Align::Center, PROFILES[self.profile].0);
        icon(root, Icon::Sym(sym::VOLUME), 108, 86, TEXT);
        for b in 0..8 {
            root.rect(21 + b * 25, 160, 22, 22).fill(if (b as usize) < volume { accent() } else { off() }, 5);
        }
        for (x, s) in [(32, sym::MINUS), (148, sym::PLUS)] {
            let b = root.rect(x, 206, 60, 34).fill(card(), 10);
            b.label(0, 9, 60, Font::S16, TEXT, Align::Center, s);
        }
        if volume == 0 {
            root.label(0, 260, 240, Font::S12, SUB, Align::Center, "Muted");
        }
        softkeys(root, "OK", "Back");
    }

    fn about<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "About phone");
        let mut apps = Text::new();
        let _ = write!(apps, "{}", host.app_count());
        let space = |v: Option<(u32, Option<u32>)>| {
            let mut t = Text::new();
            let _ = match v {
                None => write!(t, "Not found"),
                Some((total, Some(free))) => write!(t, "{free} of {total} KB free"),
                Some((total, None)) if total < 1024 * 1024 => write!(t, "{} MB", total / 1024),
                Some((total, None)) => write!(t, "{}.{} GB", total >> 20, (total & 0xfffff) * 10 >> 20),
            };
            t
        };
        let (phone, card_size) = (space(self.info.phone), space(self.info.card));
        let items = [
            ("Model", "Ergo E281"),
            ("Chip", "SC6531E"),
            ("Display", "240 x 320"),
            ("RAM", "4 MB"),
            ("Phone memory", phone.as_str()),
            ("Memory card", card_size.as_str()),
            ("Apps", apps.as_str()),
        ];
        let card = root.rect(8, 54, 224, 7 * 33).fill_opa(card(), 140, 10);
        for (i, (k, v)) in items.into_iter().enumerate() {
            let y = i as i32 * 33;
            card.label(10, y + 9, 100, Font::S12, TEXT, Align::Left, k);
            card.label(84, y + 9, 130, Font::S12, TEXT, Align::Right, v);
            if i + 1 < items.len() {
                card.rect(10, y + 32, 204, 1).fill(line(), 0);
            }
        }
        softkeys(root, "Hardware", "Back");
    }

    fn hardware_screen(&mut self, root: Obj) {
        title(root, "Hardware");
        let h = self.hardware;
        let mut rows: [(&str, Text); 8] = core::array::from_fn(|_| ("", Text::new()));
        for (row, name) in rows.iter_mut().zip(["Battery", "ADC reading", "Power cable", "Clock chip", "Clock", "Flash", "Saving", "Speaker ADC"]) {
            row.0 = name;
        }
        match h.battery {
            Some(b) => {
                let _ = write!(rows[0].1, "{} mV, {}%", b.millivolts, b.percent);
                let _ = write!(rows[1].1, "{}  ({}/{})", b.raw, b.calibration.0, b.calibration.1);
                let _ = rows[2].1.write_str(if b.charging { "Connected" } else { "Not connected" });
            }
            None => {
                let _ = rows[0].1.write_str("No reading");
                if let Some([a, b, c, d]) = h.battery_registers {
                    let _ = write!(rows[1].1, "{a:x} {b:x} {c:x} {d:x}");
                }
            }
        }
        let _ = match h.rtc {
            Some(s) => write!(rows[3].1, "{}d {:02}:{:02}:{:02}", s / 86400, s / 3600 % 24, s / 60 % 60, s % 60),
            None => rows[3].1.write_str("No reading"),
        };
        let _ = rows[4].1.write_str(match (clock::get(self.now), self.clock_offset) {
            (None, _) => "Not set",
            (Some(_), Some(_)) => "Kept by clock chip",
            (Some(_), None) => "Until reboot",
        });
        let _ = match h.flash {
            Some(f) => write!(rows[5].1, "{:06x} sr {:02x}", f.id, f.status),
            None => rows[5].1.write_str("..."),
        };
        let _ = rows[6].1.write_str(match (h.flash.and_then(|f| f.problem), h.saving) {
            (Some(problem), _) => problem,
            (None, Saving::Ready) => "OK",
            (None, Saving::Unavailable) => "No storage",
            (None, Saving::Damaged) => "Saved data is damaged",
            (None, Saving::Failed) => "Last save failed",
        });
        let _ = match h.pa_reading {
            Some(v) => write!(rows[7].1, "{v}  (amp {})", if v > 0xbff { "B" } else { "A" }),
            None => rows[7].1.write_str("No reading"),
        };
        let card = root.rect(8, 54, 224, 8 * 28).fill_opa(card(), 140, 10);
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = i as i32 * 28;
            card.label(10, y + 7, 100, Font::S12, TEXT, Align::Left, k);
            card.label(84, y + 7, 130, Font::S12, TEXT, Align::Right, v.as_str());
            if i + 1 < rows.len() {
                card.rect(10, y + 27, 204, 1).fill(line(), 0);
            }
        }
        softkeys(root, "OK", "Back");
    }

    fn results(&mut self, root: Obj) {
        title(root, "UI benchmark, ms");
        let b = self.bench;
        let col = |i: usize| 97 + i as i32 * 46;
        for (i, h) in ["Before", "+Panel", "Now"].into_iter().enumerate() {
            root.label(col(i), 54, 44, Font::S12, SUB, Align::Right, h);
        }
        for (r, (name, ms)) in b.rows.iter().enumerate() {
            let y = 73 + r as i32 * 30;
            let card = root.rect(6, y, 228, 27).fill_opa(card(), 140, 8);
            card.label(6, 7, 100, Font::S12, TEXT, Align::Left, name);
            for (i, v) in ms.iter().enumerate() {
                let mut t = Text::new();
                let _ = write!(t, "{v}");
                card.label(col(i) - 6, 7, 44, Font::S12, if i == 0 { TEXT } else { accent() }, Align::Right, t.as_str());
            }
        }
        let mut t = Text::new();
        let _ = write!(t, "clk {:x}  cp15 {:x}", b.cpu[0], b.cpu[1]);
        root.label(0, 256, 240, Font::S12, SUB, Align::Center, t.as_str());
        let mut t = Text::new();
        let _ = write!(t, "cache {:x}  ram {}", b.cpu[2], if b.ram_ok { "ok" } else { "FAILED" });
        root.label(0, 272, 240, Font::S12, SUB, Align::Center, t.as_str());
        softkeys(root, "OK", "Back");
    }
}

impl Default for Shell {
    fn default() -> Self {
        Self::new()
    }
}

fn contact_label<H: Host>(host: &H, entry: u16) -> &str {
    if entry == NEW_CONTACT {
        "+  New contact"
    } else {
        host.contacts().name(entry as usize)
    }
}

fn find_app<H: Host>(host: &H, name: &str) -> Option<usize> {
    (0..host.app_count()).find(|&i| host.app_name(i).eq_ignore_ascii_case(name))
}
