//! The menus: home, game lists, game info, the pause menu, save-state slots and settings, drawn with the OS widget toolkit.
use super::cfg::Cfg;
use super::*;
use sc_gb::{StatePeek, STATE_HEADER, THUMB_BYTES, THUMB_H, THUMB_W};
use sc_sdk::ui::{align, font, Obj, Ui, WallTime};

const BG_TOP: u32 = 0x14102f;
const BG_BOT: u32 = 0x33267a;
const ACCENT: u32 = 0x7b5cf0;
const CHIP: u32 = 0x261c58;
const TEXT: u32 = 0xf4f1ff;
const SUB: u32 = 0xaaa4d4;
const GOLD: u32 = 0xffc83d;

const TOP: i32 = 54;
const ROW_H: i32 = 40;
const ROWS: usize = 6;

/// Four shades, lightest first, as 0xRRGGBB.
pub const PALETTES: [(&str, [u32; 4]); 7] = [
    ("Classic", [0xe0f0d0, 0x88c070, 0x346856, 0x081820]),
    ("DMG green", [0x9bbc0f, 0x8bac0f, 0x306230, 0x0f380f]),
    ("Pocket", [0xe8e8e0, 0xa8a8a0, 0x585850, 0x181810]),
    ("Light", [0xfbf7e6, 0xd9d2a8, 0x8f875f, 0x3a361f]),
    ("Gray", [0xffffff, 0xaaaaaa, 0x555555, 0x000000]),
    ("Blue", [0xe0f4ff, 0x80c0f0, 0x3060b0, 0x081030]),
    ("Pink", [0xfff0f4, 0xf8a8c0, 0xc05080, 0x401028]),
];

pub fn palette565(i: u8) -> [u16; 4] {
    let p = PALETTES[(i as usize).min(PALETTES.len() - 1)].1;
    let c = |v: u32| rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    [c(p[0]), c(p[1]), c(p[2]), c(p[3])]
}

/// A small text builder (no heap).
pub struct Txt {
    b: [u8; 64],
    n: usize,
}

impl Txt {
    pub const fn new() -> Txt {
        Txt { b: [0; 64], n: 0 }
    }
    pub fn s(&mut self, s: &str) -> &mut Txt {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        self
    }
    pub fn n(&mut self, v: u32) -> &mut Txt {
        let mut t = [0u8; 10];
        self.s(fmt_u32(v, &mut t))
    }
    /// `v10` tenths: 597 -> "59.7".
    pub fn tenths(&mut self, v10: u32) -> &mut Txt {
        self.n(v10 / 10).s(".").n(v10 % 10)
    }
    pub fn pad2(&mut self, v: u32) -> &mut Txt {
        if v < 10 {
            self.s("0");
        }
        self.n(v)
    }
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

/// "2026-12-20 14:05" (nothing if the clock was not set when the state was taken).
pub fn stamp_text(stamp: u32, t: &mut Txt) {
    if stamp == 0 {
        t.s("Saved");
        return;
    }
    let w = WallTime::from_seconds(stamp as i64);
    t.n(w.year as u32).s("-").pad2(w.month as u32).s("-").pad2(w.day as u32).s(" ").pad2(w.hour as u32).s(":").pad2(w.minute as u32);
}

fn page(ui: Ui, title: &str, left: &str, right: &str) -> Obj {
    let root = ui.page(title, left, right);
    root.fill(BG_TOP, 0).gradient(BG_BOT);
    root
}

fn row_box(root: Obj, y: i32, selected: bool) {
    if selected {
        root.rect(6, y, 228, ROW_H - 4).fill(ACCENT, 12);
    }
}

pub enum Pick {
    Open(usize),
    Left(usize),
    Back,
    Quit,
}

/// One list row: main text, second line, text at the right; returns true to put the gold favourite dot on it.
pub type RowFn<'a> = &'a mut dyn FnMut(usize, &mut Txt, &mut Txt, &mut Txt) -> bool;

/// Show a list and wait for a choice. OK opens, the left soft key is "Options", the right one (or End) goes back.
pub fn list(sys: &Sys, ui: Ui, title: &str, left: &str, right: &str, len: usize, sel: &mut usize, empty: &str, row: RowFn) -> Pick {
    let mut top = 0usize;
    loop {
        *sel = (*sel).min(len.saturating_sub(1));
        if *sel < top {
            top = *sel;
        }
        if *sel >= top + ROWS {
            top = *sel + 1 - ROWS;
        }
        let root = page(ui, title, left, right);
        if len == 0 {
            root.label(10, 120, 220, font::S16, SUB, align::CENTER, empty);
        }
        for r in 0..ROWS {
            let i = top + r;
            if i >= len {
                break;
            }
            let y = TOP + r as i32 * ROW_H;
            let (mut a, mut b, mut c) = (Txt::new(), Txt::new(), Txt::new());
            let star = row(i, &mut a, &mut b, &mut c);
            row_box(root, y, i == *sel);
            let x = if star { 28 } else { 16 };
            if star {
                root.rect(14, y + 11, 10, 10).fill(GOLD, 5);
            }
            root.label(x, y + 3, 170, font::S16, TEXT, align::LEFT, a.as_str()).ellipsis(20);
            if !b.is_empty() {
                root.label(x, y + 21, 170, font::S12, SUB, align::LEFT, b.as_str());
            }
            if !c.is_empty() {
                root.label(146, y + 9, 80, font::S14, SUB, align::RIGHT, c.as_str());
            }
        }
        if len > ROWS {
            // scroll bar
            let h = (ROWS as i32 * ROW_H) * ROWS as i32 / len as i32;
            let y = TOP + (ROWS as i32 * ROW_H - h) * top as i32 / (len - ROWS) as i32;
            root.rect(236, y, 3, h).fill(0x5d4fb0, 1);
        }
        loop {
            let Some(e) = sys.poll_event(u32::MAX) else { continue };
            if e.kind == EV_QUIT {
                return Pick::Quit;
            }
            if e.kind != EV_KEY_DOWN {
                continue;
            }
            match e.key {
                key::UP if *sel > 0 => *sel -= 1,
                key::UP if len > 0 => *sel = len - 1,
                key::DOWN if *sel + 1 < len => *sel += 1,
                key::DOWN => *sel = 0,
                key::OK if len > 0 => return Pick::Open(*sel),
                key::SOFT_L if !left.is_empty() => return Pick::Left(*sel),
                key::SOFT_R | key::END => return Pick::Back,
                _ => continue,
            }
            break;
        }
    }
}

// ------------------------------------------------------------------------------------------------ home

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Continue,
    Library,
    Recents,
    Favorites,
    Settings,
    About,
}

const TILES: [(Tile, &str, &str, u32); 6] = [
    (Tile::Continue, "Continue", ">", 0x2fbf71),
    (Tile::Library, "Library", "L", 0x7b5cf0),
    (Tile::Recents, "Recents", "R", 0x3b82f6),
    (Tile::Favorites, "Favorites", "F", 0xe0a92a),
    (Tile::Settings, "Settings", "S", 0x8b8fa8),
    (Tile::About, "About", "i", 0x36a8d8),
];

pub fn home(sys: &Sys, ui: Ui, sel: &mut usize, count: usize) -> Option<Tile> {
    loop {
        let root = page(ui, "Game Boy", "Select", "Exit");
        for (i, (_, name, glyph, col)) in TILES.iter().enumerate() {
            let (cx, cy) = ((i % 3) as i32, (i / 3) as i32);
            let (x, y) = (8 + cx * 76, 60 + cy * 104);
            let t = root.rect(x, y, 72, 96);
            t.fill(if i == *sel { ACCENT } else { CHIP }, 14);
            t.rect(14, 10, 44, 44).fill(*col, 12);
            t.label(0, 12, 72, font::S28, 0xffffff, align::CENTER, glyph);
            t.label(0, 66, 72, font::S14, TEXT, align::CENTER, name);
        }
        let mut n = Txt::new();
        n.n(count as u32).s(if count == 1 { " game on the card" } else { " games on the card" });
        root.label(0, 272, 240, font::S12, SUB, align::CENTER, n.as_str());
        loop {
            let Some(e) = sys.poll_event(u32::MAX) else { continue };
            if e.kind == EV_QUIT {
                return None;
            }
            if e.kind != EV_KEY_DOWN {
                continue;
            }
            match e.key {
                key::LEFT if *sel % 3 > 0 => *sel -= 1,
                key::RIGHT if *sel % 3 < 2 => *sel += 1,
                key::UP if *sel >= 3 => *sel -= 3,
                key::DOWN if *sel < 3 => *sel += 3,
                key::OK | key::SOFT_L => return Some(TILES[*sel].0),
                key::SOFT_R | key::END => return None,
                _ => continue,
            }
            break;
        }
    }
}

/// Close the toolkit screen to black before the game draws its pixels on it.
pub fn black(ui: Ui) {
    let root = ui.screen();
    root.clear();
    root.fill(0, 0).gradient(0);
}

/// Wait for any key on a message page.
pub fn notice(sys: &Sys, ui: Ui, title: &str, l1: &str, l2: &str) {
    let root = page(ui, title, "", "OK");
    root.label(10, 90, 220, font::S16, TEXT, align::CENTER, l1);
    root.label(10, 120, 220, font::S14, SUB, align::CENTER, l2);
    while let Some(e) = sys.poll_event(u32::MAX) {
        if e.kind == EV_QUIT || (e.kind == EV_KEY_DOWN && matches!(e.key, key::OK | key::SOFT_R | key::SOFT_L | key::END)) {
            break;
        }
    }
}

pub fn about(sys: &Sys, ui: Ui) {
    let root = page(ui, "About", "", "Back");
    root.rect(86, 70, 68, 68).fill(ACCENT, 16);
    root.label(0, 80, 240, font::S48, 0xffffff, align::CENTER, "GB");
    root.label(0, 154, 240, font::S18, TEXT, align::CENTER, "Game Boy emulator");
    root.label(0, 180, 240, font::S14, SUB, align::CENTER, "Game Boy and Game Boy Color");
    root.label(0, 200, 240, font::S14, SUB, align::CENTER, "for LOSOS'");
    root.label(0, 232, 240, font::S12, SUB, align::CENTER, "Save states, palettes, turbo");
    while let Some(e) = sys.poll_event(u32::MAX) {
        if e.kind == EV_QUIT || (e.kind == EV_KEY_DOWN && matches!(e.key, key::OK | key::SOFT_R | key::END)) {
            break;
        }
    }
}

// ------------------------------------------------------------------------------------------------ game info

pub struct Info {
    pub cgb: bool,
    pub mbc: &'static str,
    pub banks: usize,
    pub ram_kib: usize,
    pub battery: bool,
}

pub fn game_info(sys: &Sys, ui: Ui, name: &str, size: u32, info: Option<&Info>, states: usize, fav: bool) {
    let root = page(ui, "Game info", "", "Back");
    root.label(10, 56, 220, font::S16, TEXT, align::LEFT, name).ellipsis(40);
    let mut y = 104;
    let mut line = |k: &str, v: &str| {
        root.label(14, y, 100, font::S14, SUB, align::LEFT, k);
        root.label(110, y, 120, font::S14, TEXT, align::RIGHT, v);
        y += 24;
    };
    let mut t = Txt::new();
    t.n(size / 1024).s(" KiB");
    line("File size", t.as_str());
    if let Some(i) = info {
        line("System", if i.cgb { "Game Boy Color" } else { "Game Boy" });
        line("Mapper", i.mbc);
        let mut t = Txt::new();
        t.n(i.banks as u32).s(" x 16 KiB");
        line("ROM", t.as_str());
        let mut t = Txt::new();
        if i.ram_kib == 0 {
            t.s("none");
        } else {
            t.n(i.ram_kib as u32).s(" KiB");
        }
        line("Cartridge RAM", t.as_str());
        line("Battery save", if i.battery { "yes" } else { "no" });
    } else {
        line("System", "unreadable");
    }
    let mut t = Txt::new();
    t.n(states as u32).s(" of 4");
    line("Save states", t.as_str());
    line("Favorite", if fav { "yes" } else { "no" });
    while let Some(e) = sys.poll_event(u32::MAX) {
        if e.kind == EV_QUIT || (e.kind == EV_KEY_DOWN && matches!(e.key, key::OK | key::SOFT_R | key::END)) {
            break;
        }
    }
}

// ------------------------------------------------------------------------------------------------ save-state slots

pub const SLOTS: usize = 4;

/// The preview picture of a slot is kept in the (idle) picture buffer.
fn thumb_px() -> &'static mut [u16; THUMB_W * THUMB_H] {
    // SAFETY: VIEW is idle while a menu is up (the game is paused and the image is cleared before it draws again), it is 4-byte
    // aligned and 103 KB long; the header scratch below takes its first 11.6 KB, this its next 11.5 KB.
    unsafe { &mut *((core::ptr::addr_of_mut!(VIEW) as *mut u8).add(16384) as *mut [u16; THUMB_W * THUMB_H]) }
}

fn head_buf() -> &'static mut [u8] {
    // SAFETY: as above.
    unsafe { core::slice::from_raw_parts_mut(core::ptr::addr_of_mut!(VIEW) as *mut u8, STATE_HEADER + THUMB_BYTES) }
}

/// Which slots hold a state (1..=4) and what they say.
pub fn peek_slots(sys: &Sys, spath: &str) -> [Option<StatePeek>; SLOTS + 1] {
    let mut out = [None; SLOTS + 1];
    let mut h = [0u8; STATE_HEADER];
    for s in 0..=SLOTS {
        let mut p = [0u8; 24];
        let n = state_path(spath, s as u8, &mut p);
        let path = core::str::from_utf8(&p[..n]).unwrap_or("");
        if sys.read_file(path, 0, &mut h) == Some(STATE_HEADER) {
            out[s] = sc_gb::state_peek(&h);
        }
    }
    out
}

/// Choose a slot. Saving offers slots 1..4, loading also the automatic one (slot 0, written when you leave a game).
pub fn slots(sys: &Sys, ui: Ui, spath: &str, saving: bool) -> Option<u8> {
    let info = peek_slots(sys, spath);
    let first = if saving { 1 } else { 0 };
    let n = SLOTS + 1 - first;
    let mut sel = 0usize;
    // loading: start on the first slot that has something
    if !saving {
        sel = (0..n).find(|&i| info[first + i].is_some()).unwrap_or(0);
    }
    loop {
        let slot = first + sel;
        let root = page(ui, if saving { "Save state" } else { "Load state" }, "", "Back");
        for i in 0..n {
            let s = first + i;
            let y = TOP + i as i32 * 30;
            if i == sel {
                root.rect(6, y, 228, 28).fill(ACCENT, 10);
            }
            let mut a = Txt::new();
            if s == 0 {
                a.s("Auto (last exit)");
            } else {
                a.s("Slot ").n(s as u32);
            }
            root.label(16, y + 4, 120, font::S16, TEXT, align::LEFT, a.as_str());
            let mut b = Txt::new();
            match info[s] {
                Some(p) => stamp_text(p.stamp, &mut b),
                None => {
                    b.s("Empty");
                }
            }
            root.label(110, y + 8, 118, font::S12, SUB, align::RIGHT, b.as_str());
        }
        // preview of the selected slot
        let y = TOP + n as i32 * 30 + 8;
        root.rect(12, y - 2, THUMB_W as i32 + 4, THUMB_H as i32 + 4).fill(CHIP, 6);
        let mut shown = false;
        if info[slot].is_some() {
            let mut p = [0u8; 24];
            let k = state_path(spath, slot as u8, &mut p);
            let path = core::str::from_utf8(&p[..k]).unwrap_or("");
            let buf = head_buf();
            if sys.read_file(path, 0, buf) == Some(buf.len()) && sc_gb::state_thumbnail(buf, thumb_px()) {
                root.image(14, y, THUMB_W as i32, THUMB_H as i32, &thumb_px()[..]);
                shown = true;
            }
        }
        if !shown {
            root.label(12, y + 28, THUMB_W as i32 + 4, font::S12, SUB, align::CENTER, "no picture");
        }
        let mut t = Txt::new();
        if let Some(p) = info[slot] {
            t.s("Frame ").n(p.frames);
            root.label(104, y + 4, 130, font::S12, SUB, align::LEFT, t.as_str());
        }
        root.label(104, y + 28, 130, font::S14, TEXT, align::LEFT, if saving { "OK: save here" } else { "OK: load this" });
        loop {
            let Some(e) = sys.poll_event(u32::MAX) else { continue };
            if e.kind == EV_QUIT {
                return None;
            }
            if e.kind != EV_KEY_DOWN {
                continue;
            }
            match e.key {
                key::UP if sel > 0 => sel -= 1,
                key::DOWN if sel + 1 < n => sel += 1,
                key::OK if saving || info[slot].is_some() => return Some(slot as u8),
                key::SOFT_R | key::END => return None,
                _ => continue,
            }
            break;
        }
    }
}

// ------------------------------------------------------------------------------------------------ settings

const SET_NAMES: [&str; 8] = ["Scaling", "Palette", "HUD", "Frameskip", "Sound", "Volume", "Turbo A", "Turbo B"];

fn set_value(sys: &Sys, c: &Cfg, i: usize) -> &'static str {
    let onoff = |b: bool| if b { "On" } else { "Off" };
    match i {
        0 => ["1.5x smooth", "1x pixels"][c.scale as usize & 1],
        1 => PALETTES[c.palette as usize].0,
        2 => ["Off", "Minimal", "Bar", "Debug"][c.hud as usize & 3],
        3 => ["Auto", "Off"][c.frameskip as usize & 1],
        4 => onoff(c.sound),
        5 => ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"][sys.system_volume(0).unwrap_or(VOLUME_MAX).min(VOLUME_MAX) as usize],
        6 => onoff(c.turbo_a),
        _ => onoff(c.turbo_b),
    }
}

fn set_step(sys: &Sys, c: &mut Cfg, i: usize, d: i32) {
    let cyc = |v: u8, n: u8| ((v as i32 + d).rem_euclid(n as i32)) as u8;
    match i {
        0 => c.scale = cyc(c.scale, 2),
        1 => c.palette = cyc(c.palette, PALETTES.len() as u8),
        2 => c.hud = cyc(c.hud, 4),
        3 => c.frameskip = cyc(c.frameskip, 2),
        4 => c.sound = !c.sound,
        // of the phone
        5 => {
            sys.system_volume(d);
        }
        6 => c.turbo_a = !c.turbo_a,
        _ => c.turbo_b = !c.turbo_b,
    }
}

/// Settings: up/down choose, left/right change. `apply` is called after every change so that a running game follows at once.
pub fn settings(sys: &Sys, ui: Ui, c: &mut Cfg, apply: &mut dyn FnMut(&Cfg)) {
    let (mut sel, mut top) = (0usize, 0usize);
    loop {
        if sel < top {
            top = sel;
        }
        if sel >= top + ROWS {
            top = sel + 1 - ROWS;
        }
        let root = page(ui, "Settings", "", "Back");
        for r in 0..ROWS {
            let i = top + r;
            if i >= SET_NAMES.len() {
                break;
            }
            let y = TOP + r as i32 * ROW_H;
            row_box(root, y, i == sel);
            root.label(16, y + 8, 110, font::S16, TEXT, align::LEFT, SET_NAMES[i]);
            let mut v = Txt::new();
            v.s(if i == sel { "< " } else { "" }).s(set_value(sys, c, i)).s(if i == sel { " >" } else { "" });
            root.label(110, y + 9, 118, font::S14, if i == sel { TEXT } else { SUB }, align::RIGHT, v.as_str());
            if i == 1 {
                // the four shades
                let p = PALETTES[c.palette as usize].1;
                for (k, col) in p.iter().enumerate() {
                    root.rect(100 + k as i32 * 11, y + 13, 9, 14).fill(*col, 2);
                }
            }
        }
        root.label(0, 288, 240, font::S12, SUB, align::CENTER, if sel == 1 { "Monochrome games only" } else { "Left / right changes" });
        loop {
            let Some(e) = sys.poll_event(u32::MAX) else { continue };
            if e.kind == EV_QUIT {
                return;
            }
            if e.kind != EV_KEY_DOWN {
                continue;
            }
            match e.key {
                key::UP if sel > 0 => sel -= 1,
                key::DOWN if sel + 1 < SET_NAMES.len() => sel += 1,
                key::LEFT => {
                    set_step(sys, c, sel, -1);
                    apply(c);
                }
                key::RIGHT | key::OK => {
                    set_step(sys, c, sel, 1);
                    apply(c);
                }
                key::SOFT_R | key::END => return,
                _ => continue,
            }
            break;
        }
    }
}

pub const PAUSE_ITEMS: [&str; 6] = ["Resume", "Save State", "Load State", "Settings", "Reset Game", "Exit to Library"];
