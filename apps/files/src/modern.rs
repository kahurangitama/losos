//! Files on the OS widget toolkit: folder list with type icons and a hex viewer.
use crate::{fmt_size, hex, text::Label};
use sc_sdk::ui::{align, font, Obj, Ui};
use sc_sdk::*;

const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const SEL: u32 = 0x109590;
const SEL_BOTTOM: u32 = 0x0b6e70;
const CARD: u32 = 0x1a2938;

// Glyphs from the OS font's built-in symbol set.
const SYM_AUDIO: &str = "\u{f001}";
const SYM_VIDEO: &str = "\u{f008}";
const SYM_LIST: &str = "\u{f00b}";
const SYM_IMAGE: &str = "\u{f03e}";
const SYM_RIGHT: &str = "\u{f054}";
const SYM_DIRECTORY: &str = "\u{f07b}";
const SYM_FILE: &str = "\u{f15b}";
const SYM_SETTINGS: &str = "\u{f013}";

const MAX: usize = 256;
const NAME: usize = 255;
const PATH_MAX: usize = 512;

const LIST_Y: i32 = 53;
const LIST_H: i32 = 237;
const ROW_H: i32 = 44;
/// Only this many rows exist as widgets at a time; the window moves with the selection. A widget per file would not
/// fit in the OS's widget pool for a big folder.
const WINDOW: usize = 24;
const MARGIN: usize = 7;

/// The folder in the root under which the OS shows the phone's own disk. Nothing can be changed there.
const PHONE: &str = "Phone memory";

fn in_phone(path: &str) -> bool {
    path.trim_start_matches('/').split('/').next() == Some(PHONE)
}

struct Dir {
    names: [[u8; NAME]; MAX],
    lens: [u8; MAX],
    sizes: [u32; MAX],
    dirs: [bool; MAX],
    count: usize,
}

impl Dir {
    fn name(&self, i: usize) -> &str {
        core::str::from_utf8(&self.names[i][..self.lens[i] as usize]).unwrap_or("?")
    }

    /// The phone's disk, folders, then files, each in directory order. Names starting with a dot are hidden (macOS leaves a
    /// `._name` file next to everything it copies).
    fn scan(&mut self, sys: &Sys, path: &str) {
        self.count = 0;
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
}

struct Path {
    buf: [u8; PATH_MAX],
    len: usize,
}

impl Path {
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("/")
    }
    fn push(&mut self, name: &str) -> bool {
        let sep = (self.len > 1) as usize;
        let end = self.len + sep + name.len();
        if end > PATH_MAX {
            return false;
        }
        if sep == 1 {
            self.buf[self.len] = b'/';
        }
        self.buf[self.len + sep..end].copy_from_slice(name.as_bytes());
        self.len = end;
        true
    }
    /// Drop the last component and return where it was in `buf`.
    fn pop(&mut self) -> Option<(usize, usize)> {
        if self.len <= 1 {
            return None;
        }
        let end = self.len;
        let slash = self.buf[..end].iter().rposition(|&c| c == b'/').unwrap_or(0);
        self.len = slash.max(1);
        Some((slash + 1, end))
    }
}

/// Icon glyph and tile colours for an entry.
fn look(name: &str, is_dir: bool) -> (&'static str, u32, u32) {
    if is_dir {
        return (SYM_DIRECTORY, 0xf2b032, 0xc98410);
    }
    let ext = name.rsplit_once('.').map_or("", |x| x.1);
    let is = |list: &[&str]| list.iter().any(|e| ext.eq_ignore_ascii_case(e));
    if is(&["mp3", "wav", "aac", "m4a"]) {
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

struct List {
    list: Obj,
    root: bool,
    rows: [Option<Obj>; WINDOW],
    /// Index of the entry shown by `rows[0]`.
    first: usize,
    sel: usize,
    scroll: i32,
}

impl List {
    fn open(ui: Ui, path: &Path, dir: &Dir, sel: usize) -> List {
        let p = path.as_str();
        let title = if p == "/" { Label::from_utf8(b"Files") } else { Label::from_utf8(p.rsplit('/').next().unwrap_or(p).as_bytes()) };
        let root = ui.page(title.as_str(), if dir.count > 0 { "Options" } else { "" }, if p == "/" { "Exit" } else { "Back" });
        if dir.count == 0 {
            root.label(0, 150, 240, font::S14, SUB, align::CENTER, "Folder is empty");
        }
        let list = root.rect(6, LIST_Y, 228, LIST_H).scrollable();
        let mut l = List { list, root: p == "/", rows: [None; WINDOW], first: 0, sel: sel.min(dir.count.saturating_sub(1)), scroll: 0 };
        l.build(dir);
        l.reveal(dir, false);
        l
    }

    fn build(&mut self, dir: &Dir) {
        self.list.clear();
        self.rows = [None; WINDOW];
        self.first = self.sel.saturating_sub(WINDOW / 2).min(dir.count.saturating_sub(WINDOW));
        if dir.count > 0 {
            // gives the list its full scroll height, whatever part of it is populated
            self.list.rect(0, dir.count as i32 * ROW_H - 1, 1, 1);
        }
        for slot in 0..WINDOW.min(dir.count - self.first) {
            let i = self.first + slot;
            let row = self.list.rect(2, i as i32 * ROW_H + 1, 219, ROW_H - 3);
            let phone = self.root && dir.dirs[i] && dir.name(i) == PHONE;
            let (glyph, top, bottom) = if phone { (SYM_DIRECTORY, 0x2f8cf0, 0x1558b8) } else { look(dir.name(i), dir.dirs[i]) };
            let tile = row.rect(6, 4, 33, 33).fill(top, 9).gradient(bottom);
            tile.label(0, 7, 33, font::S16, TEXT, align::CENTER, glyph);
            let name = Label::from_utf8(dir.name(i).as_bytes());
            row.label(48, 3, if dir.dirs[i] { 144 } else { 164 }, font::S14, TEXT, align::LEFT, name.as_str()).ellipsis(17);
            let mut b = [0u8; 12];
            let sub = if phone { "Read only" } else if dir.dirs[i] { "Folder" } else { fmt_size(dir.sizes[i], &mut b) };
            row.label(48, 22, 150, font::S12, if i == self.sel { TEXT } else { SUB }, align::LEFT, sub);
            if dir.dirs[i] {
                row.label(192, 14, 18, font::S12, TEXT, align::RIGHT, SYM_RIGHT);
            }
            self.rows[slot] = Some(row);
            self.style(i);
        }
    }

    fn style(&self, i: usize) {
        let Some(Some(row)) = i.checked_sub(self.first).and_then(|s| self.rows.get(s)) else { return };
        let on = i == self.sel;
        row.fill_opa(SEL, if on { 255 } else { 0 }, 10).gradient(SEL_BOTTOM).border(ACCENT, if on { 1 } else { 0 });
    }

    fn reveal(&mut self, dir: &Dir, animated: bool) {
        let max = (dir.count as i32 * ROW_H - LIST_H).max(0);
        let top = self.sel as i32 * ROW_H;
        let mut y = self.scroll;
        if top < y {
            y = top;
        } else if top + ROW_H > y + LIST_H {
            y = top + ROW_H - LIST_H;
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
            self.build(dir);
        } else {
            self.style(old);
            self.style(self.sel);
        }
        self.reveal(dir, !wrapped);
    }
}

const COLS: usize = 6;
const LINES: usize = 14;

/// Hex/ASCII viewer, from which the file can be sent. Returns false when the OS asked to quit.
fn view(sys: &Sys, ui: Ui, path: &str, name: &str, size: u32) -> bool {
    let title = Label::from_utf8(name.as_bytes());
    let root = ui.page(title.as_str(), "Send", "Back");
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
        offsets.set_text(if got == 0 { "Empty file" } else { core::str::from_utf8(&col[..n]).unwrap_or("") });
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
        bt_send::DENIED => "Files may not use Bluetooth.\nOpen Files again\nand allow it.",
        bt_send::UNSUPPORTED => "This phone cannot send files",
        bt_send::OFF => "Bluetooth is off.\nTurn it on in Settings.",
        bt_send::NOT_PAIRED => "No paired device.\nPair one in Settings,\nBluetooth.",
        bt_send::BUSY => "Bluetooth is busy",
        bt_send::BAD_FILE => "This file is empty\nor cannot be read",
        bt_send::NO_SERVICE => "The paired device\ncannot receive files",
        bt_send::REFUSED => "Refused by the device",
        _ => "Could not send",
    }
}

/// Send the file to the paired Bluetooth device. Returns false when the OS asked to quit.
fn send(sys: &Sys, ui: Ui, path: &str, name: &str, size: u32) -> bool {
    const BAR: i32 = 200;
    let title = Label::from_utf8(name.as_bytes());
    let page = |right: &str| {
        let root = ui.page("Send by Bluetooth", "", right);
        root.label(10, 90, 220, font::S16, TEXT, align::CENTER, title.as_str()).ellipsis(40);
        root
    };
    let mut code = 0;
    match sys.bt_send(path, size) {
        Err(e) => code = e,
        Ok(()) => {
            let root = page("Cancel");
            root.rect(20, 150, BAR, 8).fill(CARD, 4);
            let bar = root.rect(20, 150, 1, 8).fill(ACCENT, 4);
            let state = root.label(10, 172, 220, font::S14, SUB, align::CENTER, "Connecting...");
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
    let root = page("Back");
    root.label(10, 150, 220, font::S14, if code == bt_send::DONE { ACCENT } else { SUB }, align::CENTER, if code == bt_send::DONE { "Sent" } else { send_error(code) });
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
    Send,
    Delete,
    Back,
}

/// What can be done with the entry `name` (path in `full`). None when the OS asked to quit.
fn options(sys: &Sys, ui: Ui, full: &str, name: &str, is_dir: bool) -> Option<Act> {
    let all = [(Act::Open, "Open"), (Act::Send, "Send by Bluetooth"), (Act::Delete, "Delete")];
    let mut items = [all[0]; 3];
    let mut n = 0;
    for a in all {
        if (a.0 == Act::Send && is_dir) || (a.0 == Act::Delete && in_phone(full)) {
            continue;
        }
        items[n] = a;
        n += 1;
    }
    let title = Label::from_utf8(name.as_bytes());
    let root = ui.page(title.as_str(), "Select", "Back");
    let rows: [Option<Obj>; 3] = core::array::from_fn(|i| {
        (i < n).then(|| {
            let row = root.rect(8, 60 + i as i32 * 44, 224, 40);
            row.label(14, 11, 200, font::S14, TEXT, align::LEFT, items[i].1);
            row
        })
    });
    let mut sel = 0;
    loop {
        for (i, row) in rows.iter().flatten().enumerate() {
            row.fill_opa(SEL, if i == sel { 255 } else { 0 }, 10).gradient(SEL_BOTTOM);
        }
        let Some(ev) = sys.poll_event(u32::MAX) else { continue };
        match (ev.kind, ev.key) {
            (EV_QUIT, _) => return None,
            (EV_KEY_DOWN, key::UP) => sel = (sel + n - 1) % n,
            (EV_KEY_DOWN, key::DOWN) => sel = (sel + 1) % n,
            (EV_KEY_DOWN, key::SOFT_L | key::OK) => return Some(items[sel].0),
            (EV_KEY_DOWN, key::SOFT_R | key::LEFT) => return Some(Act::Back),
            _ => {}
        }
    }
}

/// Ask before deleting `name` (path in `full`). Returns Some(deleted) or None when the OS asked to quit.
fn confirm_delete(sys: &Sys, ui: Ui, full: &str, name: &str, is_dir: bool) -> Option<bool> {
    let title = Label::from_utf8(name.as_bytes());
    let root = ui.page("Delete?", "Delete", "Cancel");
    root.label(10, 110, 220, font::S16, TEXT, align::CENTER, title.as_str()).ellipsis(40);
    root.label(10, 170, 220, font::S12, SUB, align::CENTER, "This cannot be undone");
    loop {
        let Some(ev) = sys.poll_event(u32::MAX) else { continue };
        match (ev.kind, ev.key) {
            (EV_QUIT, _) => return None,
            (EV_KEY_DOWN, key::SOFT_L | key::OK) => {
                if sys.remove_file(full) {
                    return Some(true);
                }
                root.clear();
                root.label(10, 130, 220, font::S14, TEXT, align::CENTER, if is_dir { "Cannot delete.\nOnly an empty folder\ncan be deleted." } else { "Cannot delete this" });
                root.label(10, 280, 220, font::S12, SUB, align::CENTER, "Press any key");
                loop {
                    match sys.poll_event(u32::MAX) {
                        Some(e) if e.kind == EV_QUIT => return None,
                        Some(e) if e.kind == EV_KEY_DOWN => return Some(false),
                        _ => {}
                    }
                }
            }
            (EV_KEY_DOWN, key::SOFT_R | key::LEFT) => return Some(false),
            _ => {}
        }
    }
}

static mut DIR: Dir = Dir { names: [[0; NAME]; MAX], lens: [0; MAX], sizes: [0; MAX], dirs: [false; MAX], count: 0 };

const REPEAT_DELAY_MS: u32 = 400;
const REPEAT_MS: u32 = 110;

pub fn run(sys: &Sys, ui: Ui) -> i32 {
    // SAFETY: single-threaded, and `run` is entered once per app launch.
    let dir = unsafe { &mut *core::ptr::addr_of_mut!(DIR) };
    let mut path = Path { buf: [0; PATH_MAX], len: 1 };
    path.buf[0] = b'/';
    dir.scan(sys, path.as_str());
    let mut l = List::open(ui, &path, dir, 0);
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
        match k {
            key::UP | key::DOWN => l.step(dir, k == key::DOWN),
            key::OK | key::SOFT_L | key::RIGHT | key::STAR | key::POUND if dir.count > 0 => {
                let i = l.sel;
                let parent = path.len;
                if !path.push(dir.name(i)) {
                    continue;
                }
                let is_dir = dir.dirs[i];
                let act = match k {
                    key::SOFT_L => options(sys, ui, path.as_str(), dir.name(i), is_dir),
                    key::STAR if !is_dir => Some(Act::Send),
                    key::POUND if !in_phone(path.as_str()) => Some(Act::Delete),
                    key::OK => Some(Act::Open),
                    key::RIGHT if is_dir => Some(Act::Open),
                    _ => {
                        path.len = parent;
                        continue;
                    }
                };
                if act == Some(Act::Open) && is_dir {
                    dir.scan(sys, path.as_str());
                    l = List::open(ui, &path, dir, 0);
                    continue;
                }
                let deleted = match act {
                    None => return 0,
                    Some(Act::Open) if !view(sys, ui, path.as_str(), dir.name(i), dir.sizes[i]) => return 0,
                    Some(Act::Send) if !send(sys, ui, path.as_str(), dir.name(i), dir.sizes[i]) => return 0,
                    Some(Act::Delete) => match confirm_delete(sys, ui, path.as_str(), dir.name(i), is_dir) {
                        None => return 0,
                        Some(done) => done,
                    },
                    _ => false,
                };
                path.len = parent;
                if deleted {
                    dir.scan(sys, path.as_str());
                }
                l = List::open(ui, &path, dir, i);
            }
            key::LEFT | key::SOFT_R => match path.pop() {
                Some((a, b)) => {
                    dir.scan(sys, path.as_str());
                    // select the folder we just left
                    let came = (0..dir.count).find(|&i| dir.name(i).as_bytes() == &path.buf[a..b]).unwrap_or(0);
                    l = List::open(ui, &path, dir, came);
                }
                None if k == key::SOFT_R => return 0,
                None => {}
            },
            _ => {}
        }
    }
}
