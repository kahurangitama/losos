//! LVGL home screen and launcher. [`Shell`] holds the screens and reacts to keys; [`run`] connects it to a [`System`].
#![no_std]

mod appui;
mod draw;
mod runner;

pub use runner::{run, Hooks};

use core::fmt::Write;
use draw::*;
use sc_abi::key;
use sc_lvgl::{sym, Align, Font, Obj, Ui};

/// What the shell needs from the outside world.
pub trait Host {
    fn app_count(&self) -> usize;
    fn app_name(&self, index: usize) -> &str;
    fn set_backlight(&mut self, percent: u32);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    None,
    Launch(usize),
    Benchmark,
    DisplayTest,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Screen {
    Home,
    Menu,
    Contacts,
    Contact,
    Tools,
    Settings,
    Display,
    Brightness,
    About,
    Results,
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
/// Row widgets kept for a long list. They are recycled as the selection moves: enough for the visible rows plus the
/// distance a scroll animation covers.
const POOL: usize = 12;

pub struct Shell {
    screen: Screen,
    sel: usize,
    /// Selection to restore when going back to a parent screen.
    menu_sel: usize,
    contact: usize,
    settings_sel: usize,
    brightness: u32,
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
    now: u32,
    /// Smooth list scrolling. The benchmark turns it off to time complete frames.
    pub animate: bool,
    pub bench: Bench,
}

const MENU: [&str; 9] = ["Phone", "Contacts", "Messages", "Music", "Camera", "Gallery", "Files", "Settings", "Tools"];
const SETTINGS: [(Icon, &str); 8] = [
    (Icon::Sun, "Display"),
    (Icon::Sym(sym::VOLUME), "Sound"),
    (Icon::Person, "Profiles"),
    (Icon::Sym(sym::WIFI), "Connectivity"),
    (Icon::Sym(sym::SETTINGS), "Phone settings"),
    (Icon::Info, "About phone"),
    (Icon::Sym(sym::LOOP), "UI benchmark"),
    (Icon::Sym(sym::EYE), "Display test"),
];
const CONTACTS: [&str; 40] = [
    "Alex Chen", "Anna Li", "Daniel Wu", "Maria Gomez", "Support", "Adam Novak", "Bella Rossi", "Carl Jensen",
    "Diana Prior", "Emil Berg", "Fatima Noor", "George Hall", "Hanna Weiss", "Igor Petrenko", "Julia Kovac", "Kevin Park",
    "Laura Silva", "Martin Kral", "Nina Larsen", "Oscar Diaz", "Paula Stein", "Quentin Roy", "Rita Moreno", "Sam Taylor",
    "Tina Brooks", "Umar Khan", "Vera Lind", "Walter Fox", "Xenia Popa", "Yusuf Demir", "Zoe Martin", "Arthur King",
    "Boris Ivanov", "Clara Schmidt", "David Levi", "Elena Marin", "Frank Ocampo", "Greta Holm", "Henry Ward", "Irene Costa",
];

impl Shell {
    pub fn new() -> Self {
        Shell {
            screen: Screen::Home,
            sel: 0,
            menu_sel: 0,
            contact: 1,
            settings_sel: 0,
            brightness: 8,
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
            now: 0,
            animate: true,
            bench: Bench::default(),
        }
    }

    pub fn show<H: Host>(&mut self, ui: &mut Ui, host: &H, screen: Screen, sel: usize) {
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
        root.fill(BG, 0).gradient(BG_BOTTOM);
        match screen {
            Screen::Home => self.home(root),
            Screen::Menu => self.menu(root),
            Screen::Contacts => self.contacts(root),
            Screen::Contact => self.contact_screen(root),
            Screen::Tools => self.tools(root, host),
            Screen::Settings => self.settings(root),
            Screen::Display => self.display(root),
            Screen::Brightness => self.brightness_screen(root),
            Screen::About => self.about(root, host),
            Screen::Results => self.results(root),
        }
        status_bar(root);
        for i in 0..self.count.min(MAX_ROWS) {
            self.style_row(i);
        }
        self.reveal(false);
    }

    fn style_row(&self, i: usize) {
        let slot = i % self.pool;
        if self.shown[slot] != i {
            return;
        }
        let Some(r) = self.rows[slot] else { return };
        let on = i == self.sel;
        if self.screen == Screen::Menu {
            r.fill_opa(SEL, if on { 70 } else { 0 }, 16).border(ACCENT, if on { 2 } else { 0 });
        } else {
            r.fill_opa(SEL, if on { 255 } else { 0 }, 8).gradient(SEL_BOTTOM).border(ACCENT, if on { 1 } else { 0 });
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

    fn select(&mut self, i: usize) {
        let old = core::mem::replace(&mut self.sel, i);
        self.style_row(old);
        self.populate();
        self.style_row(i);
        if let Some(t) = self.menu_title {
            t.set_text(MENU[i]);
        }
        self.reveal(self.animate);
    }

    /// Point the recycled rows of a long list at the items around the selection.
    fn populate(&mut self) {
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
                t.set_text(CONTACTS[i]);
            }
            self.style_row(i);
        }
    }

    fn step(&mut self, delta: i32) {
        if self.count > 0 {
            self.select((self.sel as i32 + delta).rem_euclid(self.count as i32) as usize);
        }
    }

    fn toast(&mut self, ui: &Ui, text: &str) {
        let t = match self.toast {
            Some(t) => t,
            None => {
                let b = ui.screen().rect(20, 246, 200, 36).fill(0x22313f, 10).border(ACCENT, 1);
                let l = b.label(0, 10, 198, Font::S12, TEXT, Align::Center, "");
                self.toast = Some(l);
                l
            }
        };
        t.set_text(text);
        self.toast_until = self.now.wrapping_add(1800);
    }

    /// Call regularly: expires the toast.
    pub fn tick<H: Host>(&mut self, ui: &mut Ui, host: &H, now_ms: u32) {
        self.now = now_ms;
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
        use Screen::*;
        let ok = k == key::OK || k == key::SOFT_L || k == key::CALL;
        let back = k == key::SOFT_R;
        match self.screen {
            Home => match k {
                key::SOFT_L | key::OK => self.show(ui, host, Menu, 0),
                key::SOFT_R => self.show(ui, host, Contacts, 0),
                _ => {}
            },
            Menu => match k {
                key::LEFT => self.step(-1),
                key::RIGHT => self.step(1),
                key::UP => self.step(-3),
                key::DOWN => self.step(3),
                _ if back => self.show(ui, host, Home, 0),
                _ if ok => {
                    self.menu_sel = self.sel;
                    match MENU[self.sel] {
                        "Contacts" => self.show(ui, host, Contacts, 0),
                        "Settings" => self.show(ui, host, Settings, 0),
                        "Tools" => self.show(ui, host, Tools, 0),
                        name @ ("Music" | "Files") => match find_app(host, name) {
                            Some(i) => return Action::Launch(i),
                            None => self.toast(ui, "App is not on the SD card"),
                        },
                        _ => self.toast(ui, "Not available yet"),
                    }
                }
                _ => {}
            },
            Contacts => match k {
                key::UP => self.step(-1),
                key::DOWN => self.step(1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok => {
                    self.contact = self.sel;
                    self.show(ui, host, Contact, 0)
                }
                _ => {}
            },
            Contact => match k {
                key::UP => self.step(-1),
                key::DOWN => self.step(1),
                _ if back => {
                    self.show(ui, host, Contacts, self.contact);
                }
                _ if ok => self.toast(ui, "Not available yet"),
                _ => {}
            },
            Tools => match k {
                key::UP => self.step(-1),
                key::DOWN => self.step(1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok && self.count > 0 => return Action::Launch(self.sel),
                _ => {}
            },
            Settings => match k {
                key::UP => self.step(-1),
                key::DOWN => self.step(1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok => {
                    self.settings_sel = self.sel;
                    match SETTINGS[self.sel].1 {
                        "Display" => self.show(ui, host, Display, 0),
                        "About phone" => self.show(ui, host, About, 0),
                        "UI benchmark" => return Action::Benchmark,
                        "Display test" => return Action::DisplayTest,
                        _ => self.toast(ui, "Not available yet"),
                    }
                }
                _ => {}
            },
            Display => match k {
                key::UP => self.step(-1),
                key::DOWN => self.step(1),
                _ if back => self.show(ui, host, Settings, self.settings_sel),
                _ if ok && self.sel == 2 => self.show(ui, host, Brightness, 0),
                _ if ok => self.toast(ui, "Not available yet"),
                _ => {}
            },
            Brightness => match k {
                key::LEFT | key::DOWN | key::RIGHT | key::UP => {
                    let up = k == key::RIGHT || k == key::UP;
                    self.brightness = if up { (self.brightness + 1).min(8) } else { (self.brightness - 1).max(1) };
                    host.set_backlight(self.brightness * 100 / 8);
                    self.show(ui, host, Brightness, 0);
                }
                _ if ok || back => self.show(ui, host, Display, 2),
                _ => {}
            },
            About | Results => {
                if ok || back {
                    self.show(ui, host, Settings, self.settings_sel)
                }
            }
        }
        Action::None
    }

    fn home(&mut self, root: Obj) {
        root.image(240, 320, include_bytes!(concat!(env!("OUT_DIR"), "/wallpaper.bin")));
        root.label(0, 46, 240, Font::S48, TEXT, Align::Center, "12:30");
        root.label(0, 104, 240, Font::S16, TEXT, Align::Center, "Thu, 17 Dec");
        let card = root.rect(14, 222, 212, 62).fill_opa(0x0c1626, 185, 10);
        icon(card, Icon::Sym(sym::ENVELOPE), 12, 8, TEXT);
        card.label(44, 11, 165, Font::S12, TEXT, Align::Left, "3 new messages");
        icon(card, Icon::Sym(sym::CALL), 12, 33, TEXT);
        card.label(44, 36, 165, Font::S12, TEXT, Align::Left, "1 missed call");
        softkeys(root, "Menu", "Contacts");
    }

    fn menu(&mut self, root: Obj) {
        self.menu_title = Some(title(root, MENU[self.sel]));
        root.rect(12, 50, 216, 1).fill(LINE, 0);
        let tiles: [(u32, u32, Icon); 9] = [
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
        for (i, (top, bottom, ic)) in tiles.into_iter().enumerate() {
            let (x, y) = (10 + (i as i32 % 3) * 75, 58 + (i as i32 / 3) * 78);
            self.rows[i] = Some(root.rect(x, y, 70, 70));
            let t = root.rect(x + 7, y + 7, 56, 56).fill(top, 14).gradient(bottom);
            icon(t, ic, 16, 16, TEXT);
        }
        self.count = 9;
        softkeys(root, "Select", "Back");
    }

    fn make_list(&mut self, root: Obj, y: i32, h: i32, row_h: i32) -> Obj {
        let l = root.rect(6, y, 228, h).scrollable();
        self.list = Some(l);
        self.row_h = row_h;
        self.list_h = h;
        l
    }

    fn contacts(&mut self, root: Obj) {
        title(root, "Contacts");
        let s = root.rect(12, 53, 216, 30).fill(CARD, 8);
        icon(s, Icon::Search, 8, 5, SUB);
        s.label(34, 8, 170, Font::S12, SUB, Align::Left, "Search contacts");
        let l = self.make_list(root, 89, 200, 40);
        self.count = CONTACTS.len();
        let rows = if self.recycle { POOL } else { self.count };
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
            let t = r.label(50, 10, 165, Font::S14, TEXT, Align::Left, CONTACTS[i]);
            self.rows[slot] = Some(r);
            self.shown[slot] = i;
            if slot < POOL {
                self.row_text[slot] = Some(t);
            }
        }
        softkeys(root, "Options", "Back");
    }

    fn contact_screen(&mut self, root: Obj) {
        avatar(root, 90, 30, 60, 0x4f7be0);
        root.label(0, 98, 240, Font::S18, TEXT, Align::Center, CONTACTS[self.contact]);
        root.label(0, 124, 240, Font::S14, TEXT, Align::Center, "+86 138 0013 8000");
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
                l.rect(14, i as i32 * 39 + 38, 196, 1).fill(LINE, 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = SETTINGS.len();
        softkeys(root, "Select", "Back");
    }

    fn display(&mut self, root: Obj) {
        title(root, "Display");
        let items = [
            ("Wallpaper", sym::RIGHT),
            ("Theme", "Default"),
            ("Brightness", ""),
            ("Backlight time", "30 seconds"),
            ("Font size", "A"),
            ("Auto-lock", "1 minute"),
        ];
        for (i, (k, v)) in items.into_iter().enumerate() {
            let y = 54 + i as i32 * 39;
            let r = root.rect(8, y, 224, 36);
            r.label(10, 10, 130, Font::S14, TEXT, Align::Left, k);
            r.label(110, 11, 103, Font::S12, SUB, Align::Right, v);
            if i == 2 {
                for b in 0..8 {
                    r.rect(118 + b * 12, 12, 10, 12).fill(if (b as u32) < self.brightness { ACCENT } else { OFF }, 3);
                }
            }
            if i + 1 < items.len() {
                root.rect(18, y + 37, 206, 1).fill(LINE, 0);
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
            root.rect(21 + b * 25, 160, 22, 22).fill(if (b as u32) < self.brightness { ACCENT } else { OFF }, 5);
        }
        for (x, s) in [(32, sym::MINUS), (148, sym::PLUS)] {
            let b = root.rect(x, 206, 60, 34).fill(CARD, 10);
            b.label(0, 9, 60, Font::S16, TEXT, Align::Center, s);
        }
        softkeys(root, "OK", "Back");
    }

    fn about<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "About phone");
        let mut apps = Text::new();
        let _ = write!(apps, "{}", host.app_count());
        let items = [("Model", "Ergo E281"), ("Chip", "SC6531E"), ("Display", "240 x 320"), ("Memory (RAM)", "4.0 MB"), ("UI", "LVGL 9.3"), ("Apps", apps.as_str())];
        let card = root.rect(8, 56, 224, 6 * 37).fill_opa(CARD, 140, 10);
        for (i, (k, v)) in items.into_iter().enumerate() {
            let y = i as i32 * 37;
            card.label(10, y + 11, 120, Font::S12, TEXT, Align::Left, k);
            card.label(100, y + 11, 114, Font::S12, TEXT, Align::Right, v);
            if i + 1 < items.len() {
                card.rect(10, y + 36, 204, 1).fill(LINE, 0);
            }
        }
        softkeys(root, "OK", "");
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
            let card = root.rect(6, y, 228, 27).fill_opa(CARD, 140, 8);
            card.label(6, 7, 100, Font::S12, TEXT, Align::Left, name);
            for (i, v) in ms.iter().enumerate() {
                let mut t = Text::new();
                let _ = write!(t, "{v}");
                card.label(col(i) - 6, 7, 44, Font::S12, if i == 0 { TEXT } else { ACCENT }, Align::Right, t.as_str());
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

fn find_app<H: Host>(host: &H, name: &str) -> Option<usize> {
    (0..host.app_count()).find(|&i| host.app_name(i).eq_ignore_ascii_case(name))
}
