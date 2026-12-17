//! Gallery: every picture on the SD card and in the phone memory, shown full screen.
//! List: Up/Down select, OK open. Viewer: Left/Right previous/next, Soft-R back. End exits.
#![cfg_attr(not(test), no_std)]

use sc_image::{Frame, Scratch, H, W};
use sc_sdk::ui::{align, font, Obj, Ui};
use sc_sdk::*;

const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const SEL: u32 = 0x109590;
const SEL_BOTTOM: u32 = 0x0b6e70;
const SYM_IMAGE: &str = "\u{f03e}";

const MAX: usize = 256;
const PATH_MAX: usize = 256;
/// Folder levels searched below the root.
const MAX_DEPTH: usize = 4;

struct Pictures {
    paths: [[u8; PATH_MAX]; MAX],
    lens: [u16; MAX],
    count: usize,
}

impl Pictures {
    fn path(&self, i: usize) -> &str {
        core::str::from_utf8(&self.paths[i][..self.lens[i] as usize]).unwrap_or("/")
    }

    fn add(&mut self, dir: &[u8], name: &[u8]) {
        let sep = (dir.len() > 1) as usize;
        let n = dir.len() + sep + name.len();
        if self.count == MAX || n > PATH_MAX {
            return;
        }
        let p = &mut self.paths[self.count];
        p[..dir.len()].copy_from_slice(dir);
        if sep == 1 {
            p[dir.len()] = b'/';
        }
        p[dir.len() + sep..n].copy_from_slice(name);
        self.lens[self.count] = n as u16;
        self.count += 1;
    }

    fn scan(&mut self, sys: &Sys, dir: &[u8], depth: usize) {
        let Ok(dir_str) = core::str::from_utf8(dir) else { return };
        // Sub-folders are walked after this listing has finished: the file system has one read cursor.
        let mut subs = [[0u8; 64]; 24];
        let mut sub_lens = [0usize; 24];
        let mut nsubs = 0;
        sys.dir_each(dir_str, |name, _, is_dir| {
            if name.is_empty() || name[0] == b'.' {
                return;
            }
            if is_dir {
                let skip = depth == 0 && ["apps", "roms", "System Volume Information"].iter().any(|s| name.eq_ignore_ascii_case(s.as_bytes()));
                if !skip && nsubs < subs.len() && name.len() <= 64 {
                    subs[nsubs][..name.len()].copy_from_slice(name);
                    sub_lens[nsubs] = name.len();
                    nsubs += 1;
                }
            } else if is_picture(name) {
                self.add(dir, name);
            }
        });
        if depth == MAX_DEPTH {
            return;
        }
        for k in 0..nsubs {
            let name = &subs[k][..sub_lens[k]];
            let mut child = [0u8; PATH_MAX];
            let sep = (dir.len() > 1) as usize;
            let n = dir.len() + sep + name.len();
            if n > PATH_MAX {
                continue;
            }
            child[..dir.len()].copy_from_slice(dir);
            if sep == 1 {
                child[dir.len()] = b'/';
            }
            child[dir.len() + sep..n].copy_from_slice(name);
            self.scan(sys, &child[..n], depth + 1);
        }
    }
}

fn is_picture(name: &[u8]) -> bool {
    let Some(dot) = name.iter().rposition(|&c| c == b'.') else { return false };
    [&b"jpg"[..], b"jpeg", b"png", b"bmp"].iter().any(|e| name[dot + 1..].eq_ignore_ascii_case(e))
}

/// `(file name, folder)` of a path.
fn split(path: &str) -> (&str, &str) {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    (name, if dir.is_empty() { "Memory card" } else { &dir[1..] })
}

const LIST_Y: i32 = 53;
const LIST_H: i32 = 237;
const ROW_H: i32 = 44;
/// Only this many rows exist as widgets at a time; the window moves with the selection.
const WINDOW: usize = 24;
const MARGIN: usize = 7;

struct List {
    list: Obj,
    rows: [Option<Obj>; WINDOW],
    first: usize,
    sel: usize,
    scroll: i32,
}

impl List {
    fn open(ui: Ui, pics: &Pictures, sel: usize) -> List {
        let root = ui.page("Gallery", if pics.count > 0 { "Open" } else { "" }, "Exit");
        if pics.count == 0 {
            root.label(0, 140, 240, font::S14, SUB, align::CENTER, "No pictures");
            root.label(0, 162, 240, font::S12, SUB, align::CENTER, "JPEG, PNG or BMP on the memory");
            root.label(0, 178, 240, font::S12, SUB, align::CENTER, "card or in the phone memory");
        }
        let list = root.rect(6, LIST_Y, 228, LIST_H).scrollable();
        let mut l = List { list, rows: [None; WINDOW], first: 0, sel, scroll: 0 };
        l.build(pics);
        l.reveal(pics, false);
        l
    }

    fn build(&mut self, pics: &Pictures) {
        self.list.clear();
        self.rows = [None; WINDOW];
        self.first = self.sel.saturating_sub(WINDOW / 2).min(pics.count.saturating_sub(WINDOW));
        if pics.count > 0 {
            // gives the list its full scroll height, whatever part of it is populated
            self.list.rect(0, pics.count as i32 * ROW_H - 1, 1, 1);
        }
        for slot in 0..WINDOW.min(pics.count - self.first) {
            let i = self.first + slot;
            let row = self.list.rect(2, i as i32 * ROW_H + 1, 219, ROW_H - 3);
            let tile = row.rect(6, 4, 33, 33).fill(0x2f8cf0, 9).gradient(0x1558b8);
            tile.label(0, 7, 33, font::S16, TEXT, align::CENTER, SYM_IMAGE);
            let (name, dir) = split(pics.path(i));
            row.label(48, 3, 164, font::S14, TEXT, align::LEFT, name).ellipsis(17);
            row.label(48, 22, 164, font::S12, SUB, align::LEFT, dir).ellipsis(15);
            self.rows[slot] = Some(row);
            self.style(i);
        }
    }

    fn style(&self, i: usize) {
        let Some(Some(row)) = i.checked_sub(self.first).and_then(|s| self.rows.get(s)) else { return };
        let on = i == self.sel;
        row.fill_opa(SEL, if on { 255 } else { 0 }, 10).gradient(SEL_BOTTOM).border(ACCENT, if on { 1 } else { 0 });
    }

    fn reveal(&mut self, pics: &Pictures, animated: bool) {
        let max = (pics.count as i32 * ROW_H - LIST_H).max(0);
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

    fn step(&mut self, pics: &Pictures, down: bool) {
        if pics.count == 0 {
            return;
        }
        let old = self.sel;
        self.sel = if down { (old + 1) % pics.count } else { (old + pics.count - 1) % pics.count };
        let wrapped = self.sel.abs_diff(old) > 1;
        let low = self.first > 0 && self.sel < self.first + MARGIN;
        let high = self.first + WINDOW < pics.count && self.sel + MARGIN >= self.first + WINDOW;
        if low || high || wrapped {
            self.build(pics);
        } else {
            self.style(old);
            self.style(self.sel);
        }
        self.reveal(pics, !wrapped);
    }
}

struct File<'a> {
    sys: Sys<'a>,
    path: &'a str,
}

impl sc_image::Src for File<'_> {
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize {
        self.sys.read_file(self.path, off, buf).unwrap_or(0)
    }
}

/// Show pictures starting at `i` until the user goes back. Returns the picture to select in the list, or `None`
/// when the OS asked to quit.
fn view(sys: &Sys, ui: Ui, pics: &Pictures, mut i: usize, frame: &mut Frame, scratch: &mut Scratch) -> Option<usize> {
    loop {
        // a fresh black screen, drawn by the toolkit before we put pixels on top of it
        let root = ui.screen();
        root.clear();
        root.fill(0, 0).gradient(0);
        let msg = root.label(0, 152, 240, font::S14, SUB, align::CENTER, "Loading...");
        let start = sys.millis();
        let mut pending = None;
        while sys.millis().wrapping_sub(start) < 80 {
            match sys.poll_event(20) {
                Some(e) if e.kind == EV_QUIT => return None,
                Some(e) if e.kind == EV_KEY_DOWN => pending = Some(e.key),
                _ => {}
            }
        }
        if sc_image::decode(&mut File { sys: *sys, path: pics.path(i) }, sc_image::Mode::Contain, frame, scratch) {
            sys.blit(0, 0, W as u16, H as u16, frame);
        } else {
            msg.set_text("Can't open this picture");
        }
        loop {
            let k = match pending.take() {
                Some(k) => k,
                None => match sys.poll_event(u32::MAX) {
                    Some(e) if e.kind == EV_QUIT => return None,
                    Some(e) if e.kind == EV_KEY_DOWN => e.key,
                    _ => continue,
                },
            };
            match k {
                key::LEFT => i = (i + pics.count - 1) % pics.count,
                key::RIGHT => i = (i + 1) % pics.count,
                key::SOFT_R => return Some(i),
                _ => continue,
            }
            break;
        }
    }
}

static mut PICS: Pictures = Pictures { paths: [[0; PATH_MAX]; MAX], lens: [0; MAX], count: 0 };
static mut FRAME: Frame = [0; W * H];
static mut SCRATCH: Scratch = Scratch::new();

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let Some(ui) = sys.ui() else {
        sys.text(8, 8, "Gallery needs the LVGL firmware", 0xffff, 0);
        while !matches!(sys.poll_event(u32::MAX), Some(e) if e.kind == EV_QUIT || e.kind == EV_KEY_DOWN) {}
        return 1;
    };
    // SAFETY: single-threaded, and `app_main` is entered once per launch.
    let (pics, frame, scratch) = unsafe { (&mut *core::ptr::addr_of_mut!(PICS), &mut *core::ptr::addr_of_mut!(FRAME), &mut *core::ptr::addr_of_mut!(SCRATCH)) };
    pics.count = 0;
    pics.scan(&sys, b"/", 0);
    let mut l = List::open(ui, pics, 0);
    loop {
        let Some(ev) = sys.poll_event(u32::MAX) else { continue };
        match (ev.kind, ev.key) {
            (EV_QUIT, _) => return 0,
            (EV_KEY_DOWN, key::UP | key::DOWN) => l.step(pics, ev.key == key::DOWN),
            (EV_KEY_DOWN, key::OK | key::SOFT_L) if pics.count > 0 => match view(&sys, ui, pics, l.sel, frame, scratch) {
                Some(i) => l = List::open(ui, pics, i),
                None => return 0,
            },
            (EV_KEY_DOWN, key::SOFT_R) => return 0,
            _ => {}
        }
    }
}
