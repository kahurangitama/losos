//! Files on the OS widget toolkit: the folder list, choosing several files, and the pages for what can be done with them.
use crate::ops::{copy_to, delete, exists, move_to, split, Fault, Path, NAME};
use crate::{fmt_size, hex};
use sc_sdk::ui::{align, font, Obj, Ui};
use sc_sdk::*;

const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const SEL: u32 = 0x109590;
const SEL_BOTTOM: u32 = 0x0b6e70;
const CARD: u32 = 0x1a2938;
const WARN: u32 = 0xffc857;

// Glyphs from the OS font's built-in symbol set.
const SYM_AUDIO: &str = "\u{f001}";
const SYM_VIDEO: &str = "\u{f008}";
const SYM_LIST: &str = "\u{f00b}";
const SYM_IMAGE: &str = "\u{f03e}";
const SYM_RIGHT: &str = "\u{f054}";
const SYM_DIRECTORY: &str = "\u{f07b}";
const SYM_FILE: &str = "\u{f0c5}";
const SYM_SETTINGS: &str = "\u{f013}";

const MAX: usize = 256;

const LIST_Y: i32 = 51;
const LIST_H: i32 = 239;
/// The line under the list, while files are chosen or on their way.
const STRIP_H: i32 = 23;
const ROW_H: i32 = 24;
/// Only this many rows exist as widgets at a time; the window moves with the selection. A widget per file would not
/// fit in the OS's widget pool for a big folder.
const WINDOW: usize = 28;
const MARGIN: usize = 9;

/// The folder in the root under which the OS shows the phone's own disk. Nothing can be changed there.
const PHONE: &str = "Phone memory";

static mut UKRAINIAN: bool = false;

fn tr(en: &'static str, uk: &'static str) -> &'static str {
    // SAFETY: single-threaded, set once at the start.
    if unsafe { UKRAINIAN } { uk } else { en }
}

fn in_phone(path: &str) -> bool {
    path.trim_start_matches('/').split('/').next() == Some(PHONE)
}

/// A short text put together from pieces; what does not fit is left out.
struct Line {
    buf: [u8; 320],
    len: usize,
}

impl Line {
    fn of(parts: &[&str]) -> Self {
        let mut l = Line { buf: [0; 320], len: 0 };
        for c in parts.iter().flat_map(|p| p.chars()) {
            let n = c.len_utf8();
            if l.len + n > l.buf.len() {
                break;
            }
            c.encode_utf8(&mut l.buf[l.len..]);
            l.len += n;
        }
        l
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

/// "1 файл", "3 файли", "12 файлів".
fn count_text(n: usize) -> Line {
    let mut b = [0; 10];
    let word = if n == 1 {
        tr(" item", " об'єкт")
    } else if n % 10 == 1 && n % 100 != 11 {
        tr(" items", " об'єкт")
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        tr(" items", " об'єкти")
    } else {
        tr(" items", " об'єктів")
    };
    Line::of(&[fmt_u32(n as u32, &mut b), word])
}

struct Dir {
    names: [[u8; NAME]; MAX],
    lens: [u8; MAX],
    sizes: [u32; MAX],
    dirs: [bool; MAX],
    marks: [bool; MAX],
    count: usize,
}

impl Dir {
    const EMPTY: Self = Dir { names: [[0; NAME]; MAX], lens: [0; MAX], sizes: [0; MAX], dirs: [false; MAX], marks: [false; MAX], count: 0 };

    fn name(&self, i: usize) -> &str {
        core::str::from_utf8(&self.names[i][..self.lens[i] as usize]).unwrap_or("?")
    }

    fn marked(&self) -> usize {
        self.marks[..self.count].iter().filter(|m| **m).count()
    }

    fn put(&mut self, i: usize, from: &Dir, j: usize) {
        (self.names[i], self.lens[i], self.sizes[i], self.dirs[i]) = (from.names[j], from.lens[j], from.sizes[j], from.dirs[j]);
    }

    /// The phone's disk, folders, then files, each in directory order. Names starting with a dot are hidden (macOS leaves a
    /// `._name` file next to everything it copies).
    fn scan(&mut self, sys: &Sys, path: &str) {
        self.count = 0;
        self.marks = [false; MAX];
        let mut folders = 0;
        sys.dir_each(path, |name, size, is_dir| {
            let n = name.len();
            if n == 0 || n > NAME || name[0] == b'.' || (self.count == MAX && !is_dir) || folders == MAX {
                return;
            }
            let mut i = self.count.min(MAX - 1);
            if is_dir {
                let to = if path == "/" && name == PHONE.as_bytes() { 0 } else { folders };
                // make room after the folders found so far
                for j in (to..i).rev() {
                    self.names[j + 1] = self.names[j];
                    self.lens[j + 1] = self.lens[j];
                    self.sizes[j + 1] = self.sizes[j];
                    self.dirs[j + 1] = self.dirs[j];
                }
                i = to;
                folders += 1;
            }
            self.names[i][..n].copy_from_slice(name);
            self.lens[i] = n as u8;
            self.sizes[i] = size;
            self.dirs[i] = is_dir;
            self.count = (self.count + 1).min(MAX);
        });
    }

    fn find(&self, name: &str) -> Option<usize> {
        (0..self.count).find(|&i| self.name(i) == name)
    }
}

/// Icon glyph and tile colours for an entry.
fn look(name: &str, is_dir: bool) -> (&'static str, u32, u32) {
    if is_dir {
        return (SYM_DIRECTORY, 0xf2b032, 0xc98410);
    }
    let ext = name.rsplit_once('.').map_or("", |x| x.1);
    let is = |list: &[&str]| list.iter().any(|e| ext.eq_ignore_ascii_case(e));
    if is(&["mp3", "wav", "aac", "m4a", "mid", "midi"]) {
        (SYM_AUDIO, 0xe0447e, 0xa81f55)
    } else if is(&["jpg", "jpeg", "png", "bmp", "gif"]) {
        (SYM_IMAGE, 0x2f8cf0, 0x1558b8)
    } else if is(&["mp4", "avi", "3gp", "mov", "mkv"]) {
        (SYM_VIDEO, 0x8b55e6, 0x5b2fb0)
    } else if is(&["txt", "md", "m3u", "m3u8", "json", "log", "ini"]) {
        (SYM_LIST, 0x2fb457, 0x157a35)
    } else if is(&["cvr", "nes", "bin"]) {
        (SYM_SETTINGS, 0x66717e, 0x3d4650)
    } else {
        (SYM_FILE, 0x5a6573, 0x343c46)
    }
}

/// Files on their way to another folder.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Move,
    Copy,
}

struct List {
    list: Obj,
    root: bool,
    rows: [Option<Obj>; WINDOW],
    /// Index of the entry shown by `rows[0]`.
    first: usize,
    sel: usize,
    scroll: i32,
    high: i32,
}

impl List {
    fn open(ui: Ui, path: &Path, dir: &Dir, sel: usize, way: Option<(Way, usize)>) -> List {
        let p = path.as_str();
        let title = if p == "/" { tr("Files", "Файли") } else if &p[1..] == PHONE { tr(PHONE, "Пам'ять телефону") } else { p.rsplit('/').next().unwrap_or(p) };
        let marked = dir.marked();
        let right = match (way, p) {
            _ if marked > 0 => tr("Clear", "Зняти"),
            (Some(_), "/") => tr("Cancel", "Скасувати"),
            (None, "/") => tr("Exit", "Вийти"),
            _ => tr("Back", "Назад"),
        };
        let root = ui.page(title, tr("Options", "Опції"), right);
        if dir.count == 0 {
            root.label(0, 150, 240, font::S14, SUB, align::CENTER, tr("Folder is empty", "Папка порожня"));
        }
        let strip = marked > 0 || way.is_some();
        let high = LIST_H - if strip { STRIP_H } else { 0 };
        if strip {
            let bar = root.rect(6, LIST_Y + high + 2, 228, STRIP_H - 3).fill(CARD, 6);
            let mut b = [0; 12];
            let text = match way {
                _ if marked > 0 => {
                    let size = (0..dir.count).filter(|&i| dir.marks[i]).fold(0u32, |s, i| s.saturating_add(dir.sizes[i]));
                    Line::of(&[tr("Chosen: ", "Вибрано: "), count_text(marked).as_str(), if size > 0 { ", " } else { "" }, if size > 0 { fmt_size(size, &mut b) } else { "" }])
                }
                Some((Way::Move, n)) => Line::of(&[tr("Moving ", "Перемістити "), count_text(n).as_str(), tr(": choose a folder", ": куди?")]),
                Some((Way::Copy, n)) => Line::of(&[tr("Copying ", "Скопіювати "), count_text(n).as_str(), tr(": choose a folder", ": куди?")]),
                None => Line::of(&[]),
            };
            bar.label(6, 2, 216, font::S12, ACCENT, align::CENTER, text.as_str()).ellipsis(17);
        }
        let list = root.rect(4, LIST_Y, 232, high).scrollable();
        let mut l = List { list, root: p == "/", rows: [None; WINDOW], first: 0, sel: sel.min(dir.count.saturating_sub(1)), scroll: 0, high };
        l.build(dir);
        l.reveal(dir, false);
        l
    }

    /// Make the rows around the selected one. The list is at its beginning afterwards: `reveal` has to follow.
    fn build(&mut self, dir: &Dir) {
        self.list.clear();
        self.scroll = 0;
        self.rows = [None; WINDOW];
        self.first = self.sel.saturating_sub(WINDOW / 2).min(dir.count.saturating_sub(WINDOW));
        if dir.count > 0 {
            // gives the list its full scroll height, whatever part of it is populated
            self.list.rect(0, dir.count as i32 * ROW_H - 1, 1, 1);
        }
        for slot in 0..WINDOW.min(dir.count - self.first) {
            let i = self.first + slot;
            let row = self.list.rect(1, i as i32 * ROW_H, 224, ROW_H - 1);
            let phone = self.root && dir.dirs[i] && dir.name(i) == PHONE;
            let (glyph, top, bottom) = if phone { (SYM_DIRECTORY, 0x2f8cf0, 0x1558b8) } else { look(dir.name(i), dir.dirs[i]) };
            let tile = row.rect(4, 2, 19, 19).fill(top, 5).gradient(bottom);
            tile.label(0, 2, 19, font::S12, TEXT, align::CENTER, glyph);
            let name = if phone { tr(PHONE, "Пам'ять телефону") } else { dir.name(i) };
            let color = if dir.marks[i] { ACCENT } else { TEXT };
            row.label(29, 3, if dir.dirs[i] { 172 } else { 138 }, font::S14, color, align::LEFT, name).ellipsis(18);
            if dir.dirs[i] {
                row.label(203, 5, 15, font::S12, SUB, align::RIGHT, SYM_RIGHT);
            } else {
                let mut b = [0u8; 12];
                row.label(168, 4, 51, font::S12, SUB, align::RIGHT, fmt_size(dir.sizes[i], &mut b));
            }
            self.rows[slot] = Some(row);
            self.style(dir, i);
        }
    }

    fn style(&self, dir: &Dir, i: usize) {
        let Some(Some(row)) = i.checked_sub(self.first).and_then(|s| self.rows.get(s)) else { return };
        let (on, marked) = (i == self.sel, dir.marks[i]);
        row.fill_opa(SEL, if on { 255 } else if marked { 70 } else { 0 }, 7).gradient(SEL_BOTTOM);
    }

    fn reveal(&mut self, dir: &Dir, animated: bool) {
        let max = (dir.count as i32 * ROW_H - self.high).max(0);
        let top = self.sel as i32 * ROW_H;
        let mut y = self.scroll;
        if top < y {
            y = top;
        } else if top + ROW_H > y + self.high {
            y = top + ROW_H - self.high;
        }
        y = y.min(max);
        if y != self.scroll {
            self.scroll = y;
            self.list.scroll_to(y, animated);
        }
    }

    fn step(&mut self, dir: &Dir, down: bool) {
        if dir.count == 0 {
            return;
        }
        let old = self.sel;
        self.sel = if down { (old + 1) % dir.count } else { (old + dir.count - 1) % dir.count };
        let wrapped = self.sel.abs_diff(old) > 1;
        let low = self.first > 0 && self.sel < self.first + MARGIN;
        let high = self.first + WINDOW < dir.count && self.sel + MARGIN >= self.first + WINDOW;
        if low || high || wrapped {
            // the same rows stay in their places on the screen
            let scroll = if wrapped { 0 } else { self.scroll };
            self.build(dir);
            if scroll != 0 {
                self.scroll = scroll;
                self.list.scroll_to(scroll, false);
            }
        } else {
            self.style(dir, old);
            self.style(dir, self.sel);
        }
        self.reveal(dir, !wrapped);
    }
}

const COLS: usize = 6;
const LINES: usize = 14;

/// Hex/ASCII viewer, from which the file can be sent. Returns false when the OS asked to quit.
fn view(sys: &Sys, ui: Ui, path: &str, name: &str, size: u32) -> bool {
    let title = name;
    let root = ui.page(title, tr("Send", "Надіслати"), tr("Back", "Назад"));
    let card = root.rect(4, 51, 232, 237).fill_opa(CARD, 140, 10);
    // the font is proportional, so every column is its own multi-line label
    let offsets = card.label(7, 9, 54, font::S12, ACCENT, align::LEFT, "");
    let bytes: [Obj; COLS] = core::array::from_fn(|c| card.label(61 + c as i32 * 19, 9, 19, font::S12, TEXT, align::CENTER, ""));
    let chars: [Obj; COLS] = core::array::from_fn(|c| card.label(176 + c as i32 * 9 - 3, 9, 15, font::S12, SUB, align::CENTER, ""));
    let rows_total = (size as usize).div_ceil(COLS);
    let last = rows_total.saturating_sub(LINES);
    let mut top = 0usize;
    loop {
        let mut buf = [0u8; COLS * LINES];
        let off = top * COLS;
        let got = sys.read_file(path, off as u32, &mut buf).unwrap_or(0);
        let lines = got.div_ceil(COLS);
        let mut col = [0u8; LINES * 7];
        let mut n = 0;
        for r in 0..lines {
            let a = off + r * COLS;
            for (k, b) in [a >> 16, a >> 8, a].into_iter().enumerate() {
                hex(b as u8, &mut col[n + k * 2..]);
            }
            col[n + 6] = b'\n';
            n += 7;
        }
        offsets.set_text(if got == 0 { tr("Empty file", "Порожній файл") } else { core::str::from_utf8(&col[..n]).unwrap_or("") });
        for c in 0..COLS {
            let (mut h, mut t) = ([b'\n'; LINES * 3], [b'\n'; LINES * 2]);
            for r in 0..lines {
                if let Some(&v) = buf[..got].get(r * COLS + c) {
                    hex(v, &mut h[r * 3..]);
                    t[r * 2] = if (0x21..0x7f).contains(&v) { v } else if v == b' ' { b' ' } else { b'.' };
                } else {
                    h[r * 3..r * 3 + 2].fill(b' ');
                    t[r * 2] = b' ';
                }
            }
            bytes[c].set_text(core::str::from_utf8(&h[..lines * 3]).unwrap_or(""));
            chars[c].set_text(core::str::from_utf8(&t[..lines * 2]).unwrap_or(""));
        }
        loop {
            let Some(ev) = sys.poll_event(u32::MAX) else { continue };
            top = match (ev.kind, ev.key) {
                (EV_QUIT, _) => return false,
                (EV_KEY_DOWN, key::UP) if top > 0 => top - 1,
                (EV_KEY_DOWN, key::DOWN) if top < last => top + 1,
                (EV_KEY_DOWN, key::LEFT) if top > 0 => top.saturating_sub(LINES),
                (EV_KEY_DOWN, key::RIGHT) if top < last => (top + LINES).min(last),
                (EV_KEY_DOWN, key::SOFT_L) => return send(sys, ui, path, name, size),
                (EV_KEY_DOWN, key::SOFT_R) => return true,
                _ => continue,
            };
            break;
        }
    }
}

fn send_error(code: i32) -> &'static str {
    match code {
        bt_send::DENIED => tr("Files may not use Bluetooth.\nOpen Files again\nand allow it.", "Файлам не дозволено Bluetooth.\nВідкрийте Файли знову\nй дозвольте."),
        bt_send::UNSUPPORTED => tr("This phone cannot send files", "Цей телефон не надсилає файли"),
        bt_send::OFF => tr("Bluetooth is off.\nTurn it on in Settings.", "Bluetooth вимкнено.\nУвімкніть у Налаштуваннях."),
        bt_send::NOT_PAIRED => tr("No paired device.\nPair one in Settings,\nBluetooth.", "Немає спареного пристрою.\nСпаруйте його в Налаштуваннях,\nBluetooth."),
        bt_send::BUSY => tr("Bluetooth is busy", "Bluetooth зайнятий"),
        bt_send::BAD_FILE => tr("This file is empty\nor cannot be read", "Файл порожній\nабо не читається"),
        bt_send::NO_SERVICE => tr("The paired device\ncannot receive files", "Спарений пристрій\nне приймає файли"),
        bt_send::REFUSED => tr("Refused by the device", "Пристрій відмовив"),
        _ => tr("Could not send", "Не вдалося надіслати"),
    }
}

/// Send the file to the paired Bluetooth device. Returns false when the OS asked to quit.
fn send(sys: &Sys, ui: Ui, path: &str, name: &str, size: u32) -> bool {
    const BAR: i32 = 200;
    let title = name;
    let page = |right: &str| {
        let root = ui.page(tr("Send by Bluetooth", "Надіслати через Bluetooth"), "", right);
        root.label(10, 90, 220, font::S16, TEXT, align::CENTER, title).ellipsis(40);
        root
    };
    let mut code = 0;
    match sys.bt_send(path, size) {
        Err(e) => code = e,
        Ok(()) => {
            let root = page(tr("Cancel", "Скасувати"));
            root.rect(20, 150, BAR, 8).fill(CARD, 4);
            let bar = root.rect(20, 150, 1, 8).fill(ACCENT, 4);
            let state = root.label(10, 172, 220, font::S14, SUB, align::CENTER, tr("Connecting...", "З'єднання..."));
            let mut shown = 0;
            while (0..=100).contains(&code) {
                match sys.poll_event(200) {
                    Some(e) if e.kind == EV_QUIT => return false,
                    Some(e) if e.kind == EV_KEY_DOWN && e.key == key::SOFT_R => {
                        sys.bt_send_cancel();
                        return true;
                    }
                    _ => {}
                }
                code = sys.bt_send_status();
                if code != shown && (1..=100).contains(&code) {
                    shown = code;
                    bar.resize((code * BAR / 100).max(1), 8);
                    let mut b = [0u8; 10];
                    let n = fmt_u32(code as u32, &mut b).len();
                    let mut t = [b'%'; 4];
                    t[..n].copy_from_slice(&b[10 - n..]);
                    state.set_text(core::str::from_utf8(&t[..n + 1]).unwrap_or(""));
                }
            }
        }
    }
    let root = page(tr("Back", "Назад"));
    root.label(10, 150, 220, font::S14, if code == bt_send::DONE { ACCENT } else { SUB }, align::CENTER, if code == bt_send::DONE { tr("Sent", "Надіслано") } else { send_error(code) });
    loop {
        match sys.poll_event(u32::MAX) {
            Some(e) if e.kind == EV_QUIT => return false,
            Some(e) if e.kind == EV_KEY_DOWN && matches!(e.key, key::SOFT_R | key::OK | key::LEFT) => return true,
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Open,
    Mark,
    MarkAll,
    Paste,
    Drop,
    Move,
    Copy,
    Rename,
    Send,
    NewFolder,
    Delete,
}

/// The OS asked the app to end.
struct Quit;

/// Choose one of `items`. None = back.
fn menu(sys: &Sys, ui: Ui, title: &str, items: &[(Act, &'static str)]) -> Result<Option<Act>, Quit> {
    const HIGH: i32 = 26;
    let root = ui.page(title, tr("Select", "Вибрати"), tr("Back", "Назад"));
    let mut rows = [root; 12];
    let n = items.len().min(rows.len());
    for (i, (_, text)) in items[..n].iter().enumerate() {
        rows[i] = root.rect(8, 52 + i as i32 * HIGH, 224, HIGH - 2);
        rows[i].label(12, 3, 204, font::S14, TEXT, align::LEFT, text);
    }
    let mut sel = 0;
    loop {
        for (i, row) in rows[..n].iter().enumerate() {
            row.fill_opa(SEL, if i == sel { 255 } else { 0 }, 8).gradient(SEL_BOTTOM);
        }
        let Some(ev) = sys.poll_event(u32::MAX) else { continue };
        match (ev.kind, ev.key) {
            (EV_QUIT, _) => return Err(Quit),
            (EV_KEY_DOWN, key::UP) => sel = (sel + n - 1) % n,
            (EV_KEY_DOWN, key::DOWN) => sel = (sel + 1) % n,
            (EV_KEY_DOWN, key::SOFT_L | key::OK) => return Ok(Some(items[sel].0)),
            (EV_KEY_DOWN, key::SOFT_R | key::LEFT) => return Ok(None),
            _ => {}
        }
    }
}

/// A question, or with an empty `yes` something to read.
fn ask(sys: &Sys, ui: Ui, title: &str, name: &str, text: &str, yes: &str) -> Result<bool, Quit> {
    let root = ui.page(title, yes, if yes.is_empty() { tr("Back", "Назад") } else { tr("Cancel", "Скасувати") });
    root.label(10, 90, 220, font::S16, TEXT, align::CENTER, name).ellipsis(62);
    root.label(10, 165, 220, font::S14, SUB, align::CENTER, text);
    loop {
        let Some(ev) = sys.poll_event(u32::MAX) else { continue };
        match (ev.kind, ev.key) {
            (EV_QUIT, _) => return Err(Quit),
            (EV_KEY_DOWN, key::SOFT_L | key::OK) => return Ok(!yes.is_empty()),
            (EV_KEY_DOWN, key::SOFT_R | key::LEFT) => return Ok(false),
            _ => {}
        }
    }
}

fn say(sys: &Sys, ui: Ui, title: &str, name: &str, text: &str) -> Result<(), Quit> {
    ask(sys, ui, title, name, text, "").map(|_| ())
}

struct Typed {
    buf: [u8; 200],
    len: usize,
}

impl Typed {
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("").trim()
    }
}

/// Let the user write a name, beginning with `old`. `check` says what is wrong with it.
fn type_name(sys: &Sys, ui: Ui, title: &str, old: &str, ext: &str, check: &mut dyn FnMut(&str) -> Option<&'static str>) -> Result<bool, Quit> {
    let mut t = Typed { buf: [0; 200], len: 0 };
    for c in old.chars() {
        if t.len + c.len_utf8() > t.buf.len() - 8 {
            break;
        }
        t.len += c.encode_utf8(&mut t.buf[t.len..]).len();
    }
    sys.input_open(false);
    let root = ui.page(title, tr("Language", "Мова"), tr("Delete", "Стерти"));
    let layout = root.label(10, 56, 150, font::S12, SUB, align::LEFT, "");
    let case = root.label(170, 56, 60, font::S12, ACCENT, align::RIGHT, "");
    let field = root.rect(8, 76, 224, 92).fill(CARD, 8).border(ACCENT, 1);
    let text = field.label(8, 7, 206, font::S16, TEXT, align::LEFT, "");
    root.label(10, 174, 220, font::S12, SUB, align::LEFT, ext);
    let note = root.label(10, 200, 220, font::S14, WARN, align::CENTER, "");
    root.label(10, 240, 220, font::S12, SUB, align::CENTER, tr("OK saves, the right key deletes", "ОК зберігає, права клавіша стирає"));
    loop {
        let (now, letters, _) = sys.input_state();
        let mut b = [0; 32];
        let name = sys.input_name(now, &mut b).unwrap_or("");
        layout.set_text(name);
        let of = |en, uk| if name.starts_with("Укр") { uk } else { en };
        case.set_text(match letters {
            text_entry::CASE_LOWER => of("abc", "абв"),
            text_entry::CASE_UPPER => of("ABC", "АБВ"),
            text_entry::CASE_DIGITS => "123",
            _ => of("Abc", "Абв"),
        });
        text.set_text(Line::of(&[core::str::from_utf8(&t.buf[..t.len]).unwrap_or(""), "_"]).as_str());
        let k = loop {
            match sys.poll_event(u32::MAX) {
                Some(e) if e.kind == EV_QUIT => {
                    sys.input_open(false);
                    return Err(Quit);
                }
                Some(e) if e.kind == EV_KEY_DOWN => break e.key,
                _ => {}
            }
        };
        note.set_text("");
        if k == key::OK {
            let name = t.as_str();
            let wrong = if name.is_empty() {
                Some(tr("The name is empty", "Назва порожня"))
            } else if name.starts_with('.') || name.ends_with('.') && ext.is_empty() {
                Some(tr("No dot at the ends", "Без крапки на початку й у кінці"))
            } else if name.contains(|c| "\\/:*?\"<>|".contains(c)) {
                Some(tr("Not allowed: \\ / : * ? \" < > |", "Не можна: \\ / : * ? \" < > |"))
            } else {
                check(name)
            };
            match wrong {
                Some(w) => note.set_text(w),
                None => {
                    sys.input_open(false);
                    return Ok(true);
                }
            }
            continue;
        }
        let used = sys.input_key(if k == key::SOFT_L { key::LEFT } else { k }, &mut t.buf, &mut t.len);
        if used == text_entry::UNUSED && k == key::SOFT_R {
            return Ok(false);
        }
    }
}

fn fault_text(f: Fault) -> &'static str {
    match f {
        Fault::Taken => tr("The name is taken there", "Така назва там уже є"),
        Fault::Card => tr("The card is full\nor cannot be written", "Картка заповнена\nабо не записується"),
        Fault::Inside => tr("Not possible: a folder\ninto itself", "Не можна покласти папку\nв неї саму"),
        Fault::Cancelled => tr("Cancelled", "Скасовано"),
    }
}

/// The page of a long operation: what goes on, and whether the user wants it to end.
struct Work<'a> {
    sys: &'a Sys<'a>,
    line: Obj,
    /// KiB or files so far
    done: u32,
    shown_at: u32,
    quit: bool,
}

impl<'a> Work<'a> {
    fn new(sys: &'a Sys<'a>, ui: Ui, title: &str) -> Self {
        let root = ui.page(title, "", tr("Cancel", "Скасувати"));
        root.label(10, 120, 220, font::S14, TEXT, align::CENTER, tr("Please wait...", "Зачекайте..."));
        let line = root.label(10, 150, 220, font::S14, SUB, align::CENTER, "");
        Work { sys, line, done: 0, shown_at: sys.millis(), quit: false }
    }

    /// False when the user wants to stop.
    fn go(&mut self, more: u32, unit: &str) -> bool {
        self.done += more;
        let now = self.sys.millis();
        if now.wrapping_sub(self.shown_at) >= 250 {
            self.shown_at = now;
            let mut b = [0; 10];
            self.line.set_text(Line::of(&[fmt_u32(self.done, &mut b), unit]).as_str());
        }
        while let Some(e) = self.sys.poll_event(0) {
            self.quit |= e.kind == EV_QUIT;
            if self.quit || e.kind == EV_KEY_DOWN && e.key == key::SOFT_R {
                return false;
            }
        }
        true
    }
}

struct App<'a> {
    sys: &'a Sys<'a>,
    ui: Ui,
    path: Path,
    dir: &'static mut Dir,
    /// What is on its way, from `source`.
    clip: &'static mut Dir,
    source: Path,
    way: Option<Way>,
    /// The entry to be selected when the list is drawn next.
    sel: usize,
}

impl App<'_> {
    fn list(&self) -> List {
        List::open(self.ui, &self.path, self.dir, self.sel, self.way.map(|w| (w, self.clip.count)))
    }

    fn scan(&mut self) {
        self.dir.scan(self.sys, self.path.as_str());
        self.sel = self.sel.min(self.dir.count.saturating_sub(1));
    }

    /// Go into the selected folder.
    fn enter(&mut self) {
        if self.path.push(self.dir.name(self.sel)) {
            self.sel = 0;
            self.scan();
        }
    }

    /// Go to the folder this one is in. False in the root.
    fn leave(&mut self) -> bool {
        let Some((a, b)) = self.path.pop() else { return false };
        self.scan();
        self.sel = core::str::from_utf8(&self.path.buf[a..b]).ok().and_then(|n| self.dir.find(n)).unwrap_or(0);
        true
    }

    fn options(&mut self) -> Result<(), Quit> {
        let (marked, any) = (self.dir.marked(), self.dir.count > 0);
        let is_dir = any && self.dir.dirs[self.sel];
        let phone = in_phone(self.path.as_str());
        let disk = self.path.len == 1 && any && self.dir.name(self.sel) == PHONE;
        let one = any && marked == 0;
        let all = [
            (Act::Paste, if self.way == Some(Way::Copy) { tr("Copy here", "Скопіювати сюди") } else { tr("Move here", "Перемістити сюди") }, self.way.is_some() && !phone),
            (Act::Drop, tr("Cancel", "Скасувати"), self.way.is_some()),
            (Act::Open, tr("Open", "Відкрити"), one && (is_dir || self.way.is_none())),
            (Act::Mark, tr("Choose several  *", "Вибрати кілька  *"), one && !disk && self.way.is_none()),
            (Act::MarkAll, tr("Choose all", "Вибрати все"), any && self.way.is_none()),
            (Act::Move, tr("Move", "Перемістити"), any && !disk && !phone && self.way.is_none()),
            (Act::Copy, tr("Copy", "Скопіювати"), any && !disk && self.way.is_none()),
            (Act::Rename, tr("Rename", "Перейменувати"), one && !disk && !phone && self.way.is_none()),
            (Act::Send, tr("Send by Bluetooth", "Надіслати через Bluetooth"), one && !is_dir && self.way.is_none()),
            (Act::NewFolder, tr("New folder", "Нова папка"), !phone && marked == 0),
            (Act::Delete, tr("Delete  #", "Видалити  #"), any && !disk && !phone && self.way.is_none()),
        ];
        let mut items = [(Act::Open, ""); 12];
        let mut n = 0;
        for (act, text, _) in all.into_iter().filter(|a| a.2) {
            items[n] = (act, text);
            n += 1;
        }
        if n == 0 {
            return Ok(());
        }
        let several = count_text(marked);
        let title = if marked > 0 { several.as_str() } else if any { self.dir.name(self.sel) } else { tr("Options", "Опції") };
        match menu(self.sys, self.ui, title, &items[..n])? {
            Some(act) => self.act(act),
            None => Ok(()),
        }
    }

    fn act(&mut self, act: Act) -> Result<(), Quit> {
        match act {
            Act::Open => self.open(),
            Act::Mark => {
                self.dir.marks[self.sel] = true;
                Ok(())
            }
            Act::MarkAll => {
                for i in 0..self.dir.count {
                    self.dir.marks[i] = !(self.path.len == 1 && self.dir.name(i) == PHONE);
                }
                Ok(())
            }
            Act::Move | Act::Copy => {
                self.take();
                self.way = Some(if act == Act::Move { Way::Move } else { Way::Copy });
                Ok(())
            }
            Act::Drop => {
                self.way = None;
                Ok(())
            }
            Act::Paste => self.paste(),
            Act::Rename => self.rename(),
            Act::NewFolder => self.new_folder(),
            Act::Delete => self.delete(),
            Act::Send => {
                let Some(p) = self.full() else { return Ok(()) };
                if send(self.sys, self.ui, p.as_str(), self.dir.name(self.sel), self.dir.sizes[self.sel]) { Ok(()) } else { Err(Quit) }
            }
        }
    }

    /// The path of the selected entry.
    fn full(&self) -> Option<Path> {
        let mut p = self.path.copy();
        p.push(self.dir.name(self.sel)).then_some(p)
    }

    fn open(&mut self) -> Result<(), Quit> {
        if self.dir.dirs[self.sel] {
            self.enter();
            return Ok(());
        }
        let Some(p) = self.full() else { return Ok(()) };
        let name = self.dir.name(self.sel);
        if split(name).1.eq_ignore_ascii_case(".cvr") && !in_phone(p.as_str()) {
            return self.install(&p);
        }
        if view(self.sys, self.ui, p.as_str(), name, self.dir.sizes[self.sel]) { Ok(()) } else { Err(Quit) }
    }

    fn install(&mut self, p: &Path) -> Result<(), Quit> {
        let title = tr("Install?", "Встановити?");
        let text = tr("The file moves to the apps.\nInstall only what\nyou trust.", "Файл перейде до програм.\nВстановлюйте лише те,\nчому довіряєте.");
        if !ask(self.sys, self.ui, title, self.dir.name(self.sel), text, tr("Install", "Встановити"))? {
            return Ok(());
        }
        let r = self.sys.install(p.as_str());
        let text = match r {
            0 => tr("Installed.\nThe app is in the menu.", "Встановлено.\nПрограма вже в меню."),
            1.. => tr("Installed.\nThe extension works\nafter you leave Files.", "Встановлено.\nРозширення запрацює,\nколи вийдете з Файлів."),
            sc_sdk::install::NOT_A_PACKAGE => tr("The package is damaged\nor needs a newer system", "Пакет пошкоджений\nабо потребує новішої системи"),
            sc_sdk::install::HAVE_NEWER => tr("This or a newer version\nis installed already", "Ця або новіша версія\nвже встановлена"),
            _ => fault_text(Fault::Card),
        };
        say(self.sys, self.ui, tr("Install", "Встановлення"), self.dir.name(self.sel), text)?;
        self.scan();
        Ok(())
    }

    /// Note the chosen entries, or the selected one.
    fn take(&mut self) {
        let several = self.dir.marked() > 0;
        self.clip.count = 0;
        for i in 0..self.dir.count {
            if if several { self.dir.marks[i] } else { i == self.sel } {
                self.clip.put(self.clip.count, self.dir, i);
                self.clip.count += 1;
            }
        }
        self.source = self.path.copy();
        self.dir.marks = [false; MAX];
    }

    /// Do `what` with every entry noted and say how many it did not work for, and why.
    fn each(&mut self, title: &'static str, what: &mut dyn FnMut(&Self, &mut Work, usize) -> Result<(), Fault>) -> Result<(), Quit> {
        let mut work = Work::new(self.sys, self.ui, title);
        let mut failed: Option<(usize, usize, Fault)> = None;
        for i in 0..self.clip.count {
            let Err(f) = what(self, &mut work, i) else { continue };
            failed = Some(failed.map_or((1, i, f), |(n, first, why)| (n + 1, first, why)));
            if f == Fault::Cancelled {
                break;
            }
        }
        if work.quit {
            return Err(Quit);
        }
        self.scan();
        match failed {
            Some((1, i, Fault::Cancelled)) if self.clip.count == 1 => say(self.sys, self.ui, title, self.clip.name(i), fault_text(Fault::Cancelled)),
            Some((n, i, f)) => {
                let (name, several) = (self.clip.name(i), count_text(n));
                let more = Line::of(&[tr("Not done: ", "Не вийшло: "), several.as_str(), "\n", fault_text(f)]);
                say(self.sys, self.ui, title, name, more.as_str())
            }
            None => Ok(()),
        }
    }

    fn paste(&mut self) -> Result<(), Quit> {
        let Some(way) = self.way.take() else { return Ok(()) };
        let title = if way == Way::Move { tr("Move", "Переміщення") } else { tr("Copy", "Копіювання") };
        self.each(title, &mut |a, work, i| {
            let (name, is_dir) = (a.clip.name(i), a.clip.dirs[i]);
            if way == Way::Move {
                if !work.go(1, "") {
                    return Err(Fault::Cancelled);
                }
                return move_to(a.sys, &a.source, name, &a.path);
            }
            let mut rest = 0;
            copy_to(a.sys, &a.source, name, is_dir, &a.path, &mut |n| {
                rest += n;
                work.go(core::mem::replace(&mut rest, 0) / 1024, tr(" KB", " КБ"))
            })
        })?;
        // the first of them is selected
        self.sel = self.dir.find(self.clip.name(0)).unwrap_or(self.sel);
        Ok(())
    }

    fn delete(&mut self) -> Result<(), Quit> {
        self.take();
        let n = self.clip.count;
        let several = count_text(n);
        let folders = self.clip.dirs[..n].contains(&true);
        let text = if folders { tr("Folders go with everything\nin them. This cannot\nbe undone.", "Папки буде видалено з усім,\nщо в них є. Повернути\nне можна.") } else { tr("This cannot be undone", "Повернути не можна") };
        let name = if n == 1 { self.clip.name(0) } else { several.as_str() };
        if !ask(self.sys, self.ui, tr("Delete?", "Видалити?"), name, text, tr("Delete", "Видалити"))? {
            return Ok(());
        }
        self.each(tr("Delete", "Видалення"), &mut |a, work, i| {
            let mut p = a.source.copy();
            if !p.push(a.clip.name(i)) {
                return Err(Fault::Card);
            }
            delete(a.sys, &mut p, a.clip.dirs[i], 0, &mut || work.go(1, ""))
        })
    }

    fn rename(&mut self) -> Result<(), Quit> {
        let Some(p) = self.full() else { return Ok(()) };
        let mut whole = [0; NAME];
        let n = self.dir.name(self.sel).len();
        whole[..n].copy_from_slice(self.dir.name(self.sel).as_bytes());
        let old = core::str::from_utf8(&whole[..n]).unwrap_or("");
        let (stem, ext) = if self.dir.dirs[self.sel] { (old, "") } else { split(old) };
        let (sys, dir) = (self.sys, &self.path);
        let mut new = Line::of(&[]);
        let done = type_name(sys, self.ui, tr("Rename", "Нова назва"), stem, ext, &mut |name| {
            new = Line::of(&[name, ext]);
            if new.as_str() == old || sys.rename_file(p.as_str(), new.as_str()) {
                return None;
            }
            Some(if exists(sys, dir.as_str(), new.as_str()) { tr("The name is taken", "Така назва вже є") } else { tr("The card refused", "Картка не записала") })
        })?;
        if done {
            self.scan();
            self.sel = self.dir.find(new.as_str()).unwrap_or(self.sel);
        }
        Ok(())
    }

    fn new_folder(&mut self) -> Result<(), Quit> {
        let (sys, dir) = (self.sys, &self.path);
        let mut new = Line::of(&[]);
        let done = type_name(sys, self.ui, tr("New folder", "Нова папка"), "", "", &mut |name| {
            new = Line::of(&[name]);
            let mut p = dir.copy();
            if exists(sys, dir.as_str(), name) {
                Some(tr("The name is taken", "Така назва вже є"))
            } else if p.push(name) && sys.make_dir(p.as_str()) {
                None
            } else {
                Some(tr("The card refused", "Картка не записала"))
            }
        })?;
        if done {
            self.scan();
            self.sel = self.dir.find(new.as_str()).unwrap_or(self.sel);
        }
        Ok(())
    }
}

static mut DIR: Dir = Dir::EMPTY;
static mut CLIP: Dir = Dir::EMPTY;

const REPEAT_DELAY_MS: u32 = 400;
const REPEAT_MS: u32 = 110;

pub fn run(sys: &Sys, ui: Ui) -> i32 {
    // SAFETY: single-threaded, and `run` is entered once per app launch.
    let (dir, clip) = unsafe {
        UKRAINIAN = sys.language() == *b"uk\0\0";
        (&mut *core::ptr::addr_of_mut!(DIR), &mut *core::ptr::addr_of_mut!(CLIP))
    };
    let mut a = App { sys, ui, path: Path::ROOT, dir, clip, source: Path::ROOT, way: None, sel: 0 };
    a.scan();
    let mut l = a.list();
    // held arrow key and how long to wait before it repeats
    let mut held: Option<(u16, u32)> = None;
    loop {
        let k = match sys.poll_event(held.map_or(u32::MAX, |h| h.1)) {
            Some(ev) if ev.kind == EV_QUIT => return 0,
            Some(ev) if ev.kind == EV_KEY_UP => {
                if held.is_some_and(|h| h.0 == ev.key) {
                    held = None;
                }
                continue;
            }
            Some(ev) if ev.kind == EV_KEY_DOWN => {
                held = matches!(ev.key, key::UP | key::DOWN).then_some((ev.key, REPEAT_DELAY_MS));
                ev.key
            }
            Some(_) => continue,
            None => match held {
                Some((k, _)) => {
                    held = Some((k, REPEAT_MS));
                    k
                }
                None => continue,
            },
        };
        let any = a.dir.count > 0;
        a.sel = l.sel;
        let phone = in_phone(a.path.as_str());
        let disk = a.path.len == 1 && any && a.dir.name(a.sel) == PHONE;
        let marked = a.dir.marked();
        let done = match k {
            key::UP | key::DOWN => {
                l.step(a.dir, k == key::DOWN);
                continue;
            }
            key::STAR | key::OK if any && !disk && a.way.is_none() && (k == key::STAR || marked > 0) => {
                a.dir.marks[a.sel] ^= true;
                if k == key::STAR {
                    a.sel = (a.sel + 1).min(a.dir.count - 1);
                }
                Ok(())
            }
            key::OK if any && (a.way.is_none() || a.dir.dirs[a.sel]) => a.open(),
            key::RIGHT if any && a.dir.dirs[a.sel] => {
                a.enter();
                Ok(())
            }
            key::POUND if any && !disk && !phone && a.way.is_none() => a.delete(),
            key::SOFT_L => a.options(),
            key::SOFT_R if marked > 0 => {
                a.dir.marks = [false; MAX];
                Ok(())
            }
            key::LEFT | key::SOFT_R => {
                if !a.leave() {
                    match (k, a.way.take()) {
                        (key::SOFT_R, None) => return 0,
                        (key::SOFT_R, Some(_)) => {}
                        (_, way) => {
                            a.way = way;
                            continue;
                        }
                    }
                }
                Ok(())
            }
            _ => continue,
        };
        if done.is_err() {
            return 0;
        }
        held = None;
        l = a.list();
    }
}
