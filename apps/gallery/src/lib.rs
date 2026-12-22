//! Gallery: photos on the memory card or in the phone memory. A hub (Photos, Albums, Favorites, Recent), thumbnail grid or
//! list, a viewer with slideshow, selection with delete, and a few settings. Favourites, recents and settings are kept in
//! `/GALLERY.DAT`.
#![cfg_attr(not(test), no_std)]

mod store;

use core::fmt::Write;
use sc_image::{decode_to, Mode, Scratch, Src};
use sc_sdk::ui::{align, font, Obj, Ui};
use sc_sdk::*;
use store::{count, hash, size_text, Store};

// ---------------------------------------------------------------------------------------------------- look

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
const RED: u32 = 0xff5d73;

mod sym {
    pub const IMAGE: &str = "\u{f03e}";
    pub const DIRECTORY: &str = "\u{f07b}";
    pub const LEFT: &str = "\u{f053}";
    pub const RIGHT: &str = "\u{f054}";
    pub const BARS: &str = "\u{f0c9}";
    pub const OK: &str = "\u{f00c}";
    pub const CLOSE: &str = "\u{f00d}";
    pub const TRASH: &str = "\u{f2ed}";
    pub const SETTINGS: &str = "\u{f013}";
    pub const PLAY: &str = "\u{f04b}";
    pub const EYE: &str = "\u{f06e}";
    pub const LOOP: &str = "\u{f079}";
    pub const PLUS: &str = "\u{f067}";
    pub const MINUS: &str = "\u{f068}";
}

const CY: i32 = 54; // top of the content area
const CH: i32 = 236; // its height (down to the soft-key bar at 292)

// ---------------------------------------------------------------------------------------------------- the library

const MAX: usize = 512;
const NAME_MAX: usize = 44;
const DIR_MAX: usize = 96;
const ALBUMS: usize = 40;
const MAX_DEPTH: usize = 4;

struct Library {
    names: [[u8; NAME_MAX]; MAX],
    nlen: [u8; MAX],
    album: [u8; MAX],
    size: [u32; MAX],
    hash: [u32; MAX],
    count: usize,
    dirs: [[u8; DIR_MAX]; ALBUMS],
    dlen: [u8; ALBUMS],
    ndirs: usize,
    /// All pictures in display order (indices into the arrays above).
    order: [u16; MAX],
}

impl Library {
    fn name(&self, i: usize) -> &str {
        core::str::from_utf8(&self.names[i][..self.nlen[i] as usize]).unwrap_or("?")
    }
    fn dir(&self, a: usize) -> &[u8] {
        &self.dirs[a][..self.dlen[a] as usize]
    }
    fn album_name(&self, a: usize) -> &str {
        let d = self.dir(a);
        if d.len() <= 1 {
            return "Memory card";
        }
        let base = d.iter().rposition(|&c| c == b'/').map_or(d, |p| &d[p + 1..]);
        core::str::from_utf8(base).unwrap_or("?")
    }
    /// Full path of picture `i` into `buf`.
    fn path<'a>(&self, i: usize, buf: &'a mut [u8; 160]) -> &'a str {
        let d = self.dir(self.album[i] as usize);
        let n = &self.names[i][..self.nlen[i] as usize];
        let sep = (d.len() > 1) as usize;
        buf[..d.len()].copy_from_slice(d);
        if sep == 1 {
            buf[d.len()] = b'/';
        }
        buf[d.len() + sep..d.len() + sep + n.len()].copy_from_slice(n);
        core::str::from_utf8(&buf[..d.len() + sep + n.len()]).unwrap_or("/")
    }

    fn album_of(&mut self, dir: &[u8]) -> Option<usize> {
        if let Some(a) = (0..self.ndirs).find(|&a| self.dir(a) == dir) {
            return Some(a);
        }
        if self.ndirs == ALBUMS || dir.len() > DIR_MAX {
            return None;
        }
        self.dirs[self.ndirs][..dir.len()].copy_from_slice(dir);
        self.dlen[self.ndirs] = dir.len() as u8;
        self.ndirs += 1;
        Some(self.ndirs - 1)
    }

    fn add(&mut self, dir: &[u8], name: &[u8], size: u32) {
        if self.count == MAX || name.len() > NAME_MAX {
            return;
        }
        let Some(a) = self.album_of(dir) else { return };
        let i = self.count;
        self.names[i][..name.len()].copy_from_slice(name);
        self.nlen[i] = name.len() as u8;
        self.album[i] = a as u8;
        self.size[i] = size;
        self.hash[i] = hash(&[dir, b"/", name]);
        self.count += 1;
    }

    fn scan(&mut self, sys: &Sys, dir: &[u8], depth: usize) {
        let Ok(dir_str) = core::str::from_utf8(dir) else { return };
        // Sub-folders are walked after this listing has finished: the file system has one read cursor.
        let mut subs = [[0u8; 40]; 16];
        let mut sub_lens = [0usize; 16];
        let mut nsubs = 0;
        sys.dir_each(dir_str, |name, size, is_dir| {
            if name.is_empty() || name[0] == b'.' {
                return;
            }
            if is_dir {
                let skip = depth == 0 && ["apps", "roms", "System Volume Information", "saves"].iter().any(|s| name.eq_ignore_ascii_case(s.as_bytes()));
                if !skip && nsubs < subs.len() && name.len() <= 40 {
                    subs[nsubs][..name.len()].copy_from_slice(name);
                    sub_lens[nsubs] = name.len();
                    nsubs += 1;
                }
            } else if is_picture(name) {
                self.add(dir, name, size);
            }
        });
        if depth == MAX_DEPTH {
            return;
        }
        for k in 0..nsubs {
            let name = &subs[k][..sub_lens[k]];
            let mut child = [0u8; DIR_MAX];
            let sep = (dir.len() > 1) as usize;
            let n = dir.len() + sep + name.len();
            if n > DIR_MAX {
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

    fn sort(&mut self, how: u8) {
        for i in 0..self.count {
            self.order[i] = i as u16;
        }
        let n = self.count;
        let less = |lib: &Library, a: u16, b: u16| -> bool {
            let (a, b) = (a as usize, b as usize);
            match how {
                0 => lib.name(a).bytes().map(|c| c.to_ascii_lowercase()).lt(lib.name(b).bytes().map(|c| c.to_ascii_lowercase())),
                1 => lib.size[a] > lib.size[b],
                _ => a > b,
            }
        };
        for i in 1..n {
            let v = self.order[i];
            let mut j = i;
            while j > 0 && less(self, v, self.order[j - 1]) {
                self.order[j] = self.order[j - 1];
                j -= 1;
            }
            self.order[j] = v;
        }
    }

    fn remove(&mut self, i: usize) {
        let n = self.count;
        self.names.copy_within(i + 1..n, i);
        self.nlen.copy_within(i + 1..n, i);
        self.album.copy_within(i + 1..n, i);
        self.size.copy_within(i + 1..n, i);
        self.hash.copy_within(i + 1..n, i);
        self.count -= 1;
    }
}

fn is_picture(name: &[u8]) -> bool {
    let Some(dot) = name.iter().rposition(|&c| c == b'.') else { return false };
    [&b"jpg"[..], b"jpeg", b"png", b"bmp"].iter().any(|e| name[dot + 1..].eq_ignore_ascii_case(e))
}

struct File<'a> {
    sys: Sys<'a>,
    path: &'a str,
}

impl Src for File<'_> {
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize {
        self.sys.read_file(self.path, off, buf).unwrap_or(0)
    }
}

/// Decode a picture file: in hardware if it can be done, else in software.
fn load(sys: Sys, path: &str, mode: Mode, w: usize, h: usize, out: &mut [u16], scratch: &mut Scratch) -> bool {
    sys.picture_load(path, matches!(mode, Mode::Cover), w, h, out, scratch.bytes()) || decode_to(&mut File { sys, path }, mode, w, h, out, scratch)
}

// ---------------------------------------------------------------------------------------------------- memory

const TW: usize = 72;
const TH: usize = 54;
const THUMB_SLOTS: usize = 27;
const CW: usize = 109;
const CHT: usize = 58;
const COVER_SLOTS: usize = 8;

struct Mem {
    lib: Library,
    store: Store,
    thumbs: [[u16; TW * TH]; THUMB_SLOTS],
    covers: [[u16; CW * CHT]; COVER_SLOTS],
    frame: [u16; 240 * 320],
    scratch: Scratch,
    view: [u16; MAX],
}

static mut MEM: Mem = Mem {
    lib: Library {
        names: [[0; NAME_MAX]; MAX],
        nlen: [0; MAX],
        album: [0; MAX],
        size: [0; MAX],
        hash: [0; MAX],
        count: 0,
        dirs: [[0; DIR_MAX]; ALBUMS],
        dlen: [0; ALBUMS],
        ndirs: 0,
        order: [0; MAX],
    },
    store: Store::zeroed(),
    thumbs: [[0; TW * TH]; THUMB_SLOTS],
    covers: [[0; CW * CHT]; COVER_SLOTS],
    frame: [0; 240 * 320],
    scratch: Scratch::new(),
    view: [0; MAX],
};

struct Fmt {
    buf: [u8; 64],
    n: usize,
}

impl Fmt {
    fn new() -> Fmt {
        Fmt { buf: [0; 64], n: 0 }
    }
    fn s(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.n]).unwrap_or("")
    }
}

impl Write for Fmt {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len().min(self.buf.len() - self.n);
        self.buf[self.n..self.n + n].copy_from_slice(&s.as_bytes()[..n]);
        self.n += n;
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------- the app

#[derive(Clone, Copy, PartialEq)]
enum Source {
    All,
    Album(u8),
    Favorites,
    Recent,
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Hub,
    Albums,
    Browse,
    Viewer,
    Menu,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Select,
    Slideshow,
    Favorite,
    Unfavorite,
    ToggleInfo,
    Delete,
    DeleteYes,
    Settings,
    Cancel,
}

const WIN: usize = 24;

struct App<'a> {
    sys: Sys<'a>,
    ui: Ui,
    m: &'static mut Mem,
    screen: Screen,
    /// Where Menu / Settings return to.
    back: Screen,
    source: Source,
    vlen: usize,
    sel: usize,
    hub_sel: usize,
    album_sel: usize,
    // browse
    wfirst: usize,
    scroll: i32,
    list: Option<Obj>,
    cursor: Option<Obj>,
    cells: [Option<Obj>; WIN],
    checks: [Option<Obj>; WIN],
    generation: u16,
    slot_key: [u32; THUMB_SLOTS], // (generation << 16 | position + 1), 0 = empty
    slot_failed: [bool; THUMB_SLOTS],
    selecting: bool,
    picked: [u8; MAX / 8],
    // albums
    afirst: usize,
    cover_key: [u32; COVER_SLOTS],
    cover_cells: [Option<Obj>; COVER_SLOTS],
    // viewer
    zoom: u8,
    slideshow: bool,
    // menu
    menu: [Act; 8],
    nmenu: usize,
    msel: usize,
    menu_title: Fmt,
    // settings
    ssel: usize,
    quit: bool,
}

fn lerp(a: u32, b: u32, t: i32, max: i32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as i32, ((b >> s) & 255) as i32);
        (x + (y - x) * t / max) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

const HEART_W: usize = 17;
const HEART_H: usize = 15;
const PINK: u32 = 0xff4f8b;
/// 0: outline and 1: filled, on the header gradient; 2: white on a flat pink tile.
static mut HEARTS: [[u16; HEART_W * HEART_H]; 3] = [[0; HEART_W * HEART_H]; 3];

fn rgb565(c: u32) -> u16 {
    (((c >> 8) & 0xf800) | ((c >> 5) & 0x07e0) | ((c >> 3) & 0x001f)) as u16
}

/// Coverage (0..=16) of the heart curve (x^2 + y^2 - 1)^3 - x^2 y^3 < 0 over pixel (px, py), by 4x4 supersampling;
/// `shrink` > 1 gives the inner heart of an outline.
fn heart_cover(px: usize, py: usize, shrink: f32) -> i32 {
    let mut inside = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            let x = ((px * 4 + sx) as f32 / 4.0 + 0.125 - HEART_W as f32 / 2.0) / (HEART_W as f32 / 2.0) * 1.2 * shrink;
            let y = (HEART_H as f32 / 2.0 + 0.5 - ((py * 4 + sy) as f32 / 4.0 + 0.125)) / (HEART_H as f32 / 2.0) * 1.15 * shrink + 0.1;
            let a = x * x + y * y - 1.0;
            if a * a * a - x * x * y * y * y < 0.0 {
                inside += 1;
            }
        }
    }
    inside
}

fn make_hearts(y0: i32) {
    for py in 0..HEART_H {
        let bg = lerp(HDR_TOP, HDR_BOTTOM, y0 + py as i32, 52);
        for px in 0..HEART_W {
            let outer = heart_cover(px, py, 1.0);
            let inner = heart_cover(px, py, 1.3);
            let put = |k: usize, c: u32| unsafe { HEARTS[k][py * HEART_W + px] = rgb565(c) };
            put(0, lerp(bg, ACCENT_L, outer - inner, 16));
            put(1, lerp(bg, PINK, outer, 16));
            put(2, lerp(PINK, 0xffffff, outer, 16));
        }
    }
}

impl<'a> App<'a> {
    fn cols(&self) -> usize {
        if self.m.store.settings.view == 0 {
            3
        } else {
            1
        }
    }
    fn stride(&self) -> i32 {
        if self.cols() == 3 {
            59
        } else {
            58
        }
    }
    fn cell_xy(&self, pos: usize) -> (i32, i32) {
        let c = self.cols();
        (if c == 3 { 8 + (pos % 3) as i32 * 77 } else { 8 }, (pos / c) as i32 * self.stride() + 2)
    }
    fn is_fav(&self, pic: usize) -> bool {
        self.m.store.is_fav(self.m.lib.hash[pic])
    }
    fn pic(&self, pos: usize) -> usize {
        self.m.view[pos] as usize
    }

    // ---- views

    fn build_view(&mut self) {
        let lib = &self.m.lib;
        let mut n = 0;
        match self.source {
            Source::All => {
                for k in 0..lib.count {
                    self.m.view[n] = lib.order[k];
                    n += 1;
                }
            }
            Source::Album(a) => {
                for k in 0..lib.count {
                    if lib.album[lib.order[k] as usize] == a {
                        self.m.view[n] = lib.order[k];
                        n += 1;
                    }
                }
            }
            Source::Favorites => {
                for k in 0..lib.count {
                    if self.m.store.is_fav(lib.hash[lib.order[k] as usize]) {
                        self.m.view[n] = lib.order[k];
                        n += 1;
                    }
                }
            }
            Source::Recent => {
                for r in 0..self.m.store.nrecent {
                    let h = self.m.store.recent[r];
                    if let Some(p) = (0..lib.count).find(|&p| lib.hash[p] == h) {
                        self.m.view[n] = p as u16;
                        n += 1;
                    }
                }
            }
        }
        self.vlen = n;
        self.generation = self.generation.wrapping_add(1);
        self.slot_key = [0; THUMB_SLOTS];
        self.cover_key = [0; COVER_SLOTS];
    }

    fn album_count(&self, a: usize) -> usize {
        (0..self.m.lib.count).filter(|&p| self.m.lib.album[p] as usize == a).count()
    }

    fn save(&self) {
        let mut buf = [0u8; store::FILE_MAX];
        let n = self.m.store.save(&mut buf);
        self.sys.write_file(store::FILE, &buf[..n]);
    }

    // ---- chrome

    fn page(&self, title: &str, icon: &str, left: &str, right: &str) -> Obj {
        let root = self.ui.screen();
        root.clear();
        root.fill(BG, 0).gradient(BG_BOTTOM);
        root.rect(0, 0, 240, 52).fill(HDR_TOP, 0).gradient(HDR_BOTTOM);
        root.rect(0, 51, 240, 1).fill(LINE, 0);
        root.status_bar();
        if !icon.is_empty() {
            root.label(10, 29, 24, font::S16, ACCENT_L, align::CENTER, icon);
        }
        root.label(if icon.is_empty() { 12 } else { 40 }, 27, 170, font::S18, TEXT, align::LEFT, title).ellipsis(22);
        self.softkeys(root, left, right);
        root
    }

    fn softkeys(&self, root: Obj, left: &str, right: &str) {
        root.rect(0, 292, 240, 28).fill_opa(BG_BOTTOM, 235, 0);
        root.rect(0, 292, 240, 1).fill(LINE, 0);
        root.label(12, 298, 100, font::S14, TEXT, align::LEFT, left);
        root.label(128, 298, 100, font::S14, TEXT, align::RIGHT, right);
        root.label(104, 297, 32, font::S16, SUB, align::CENTER, sym::BARS);
    }

    fn card(&self, parent: Obj, x: i32, y: i32, w: i32, h: i32, on: bool) -> Obj {
        let c = parent.rect(x, y, w, h);
        if on {
            c.fill(CARD_SEL, 10).gradient(CARD_SEL_BOTTOM).border(ACCENT_L, 2)
        } else {
            c.fill(CARD, 10)
        }
    }

    // ---- hub

    fn hub(&mut self) {
        self.screen = Screen::Hub;
        let root = self.page("Gallery", sym::IMAGE, "Select", "Back");
        let mut b = [0u8; 16];
        let mut f = Fmt::new();
        let rows = [
            ("Photos", sym::IMAGE, self.m.lib.count, "items"),
            ("Albums", sym::DIRECTORY, self.m.lib.ndirs, "albums"),
            ("Favorites", "", self.m.store.nfav, "items"),
            ("Recent", sym::LOOP, self.m.store.nrecent, "items"),
        ];
        let tiles = [0x6d5af2, 0xf2a21f, 0xff4f8b, 0x4a74e8];
        for (i, (name, icon, n, unit)) in rows.into_iter().enumerate() {
            let y = CY + 4 + i as i32 * 58;
            let c = self.card(root, 8, y, 224, 52, i == self.hub_sel);
            let tile = c.rect(10, 9, 34, 34).fill(tiles[i], 9);
            if i == 2 {
                tile.image(9, 10, HEART_W as i32, HEART_H as i32, unsafe { &HEARTS[2] });
            } else {
                tile.label(0, 8, 34, font::S16, TEXT, align::CENTER, icon);
            }
            c.label(54, 8, 140, font::S16, TEXT, align::LEFT, name);
            f.n = 0;
            let _ = write!(f, "{} {}", count(n as u32, &mut b), if n == 1 && unit == "items" { "item" } else { unit });
            c.label(54, 29, 140, font::S12, SUB, align::LEFT, f.s());
            c.label(196, 17, 20, font::S16, if i == self.hub_sel { TEXT } else { SUB }, align::CENTER, sym::RIGHT);
        }
        if self.m.lib.count == 0 {
            root.label(0, 250, 240, font::S12, SUB, align::CENTER, "No pictures: put JPEG, PNG or BMP files");
            root.label(0, 266, 240, font::S12, SUB, align::CENTER, "on the card or in the phone memory");
        }
    }

    // ---- browse (thumbnail grid or list)

    fn open_browse(&mut self, source: Source) {
        self.source = source;
        self.build_view();
        self.sel = 0;
        self.selecting = false;
        self.picked = [0; MAX / 8];
        self.screen = Screen::Browse;
        self.browse_build(true);
    }

    fn browse_title(&self) -> (Fmt, &'static str) {
        let mut f = Fmt::new();
        let icon = match self.source {
            Source::All => {
                f.n = 0;
                let _ = f.write_str("Photos");
                sym::IMAGE
            }
            Source::Album(a) => {
                let _ = f.write_str(self.m.lib.album_name(a as usize));
                sym::DIRECTORY
            }
            Source::Favorites => {
                let _ = f.write_str("Favorites");
                sym::OK
            }
            Source::Recent => {
                let _ = f.write_str("Recent");
                sym::LOOP
            }
        };
        (f, icon)
    }

    fn browse_build(&mut self, reset_scroll: bool) {
        let c = self.cols();
        self.wfirst = (self.sel.saturating_sub(WIN / 2) / c * c).min(self.vlen.saturating_sub(WIN) / c * c);
        let (left, right) = if self.selecting { ("Select all", "Done") } else { ("Options", "Back") };
        let (title, icon) = self.browse_title();
        let root = if self.selecting {
            let mut f = Fmt::new();
            let n = self.picked_count();
            let _ = write!(f, "{} selected", n);
            let r = self.page("", sym::OK, left, right);
            r.label(40, 38, 170, font::S12, SUB, align::LEFT, f.s());
            r.label(40, 21, 170, font::S16, TEXT, align::LEFT, "Select items");
            r
        } else {
            let r = self.page(title.s(), icon, left, right);
            if self.vlen > 0 {
                let mut f = Fmt::new();
                let mut b = [0u8; 16];
                let _ = write!(f, "{}", count(self.vlen as u32, &mut b));
                r.label(130, 29, 100, font::S14, SUB, align::RIGHT, f.s());
            }
            r
        };
        if self.vlen == 0 {
            let msg = match self.source {
                Source::Favorites => "No favorites yet",
                Source::Recent => "Nothing viewed yet",
                _ => "No pictures",
            };
            root.label(0, 150, 240, font::S16, SUB, align::CENTER, msg);
            if self.source == Source::Favorites {
                root.label(10, 176, 220, font::S12, SUB, align::CENTER, "Open a picture, press OK, choose Add to favorites").ellipsis(32);
            }
            self.list = None;
            self.cursor = None;
            return;
        }
        let rows = self.vlen.div_ceil(c);
        let list = root.rect(0, CY, 240, CH).scrollable();
        self.list = Some(list);
        self.cells = [None; WIN];
        self.checks = [None; WIN];
        let end = (self.wfirst + WIN).min(self.vlen);
        for pos in self.wfirst..end {
            let (x, y) = self.cell_xy(pos);
            let k = pos - self.wfirst;
            let pic = self.pic(pos);
            let cell = list.rect(x, y, TW as i32, TH as i32).fill(CARD, 4);
            self.cells[k] = Some(cell);
            if let Some(slot) = self.slot_of(pos) {
                self.attach(cell, slot);
            }
            if c == 1 {
                let name = self.m.lib.name(pic);
                list.label(x + 82, y + 6, 140, font::S14, TEXT, align::LEFT, name).ellipsis(17);
                let mut b = [0u8; 16];
                let mut f = Fmt::new();
                let _ = write!(f, "{}", size_text(self.m.lib.size[pic], &mut b));
                list.label(x + 82, y + 28, 140, font::S12, SUB, align::LEFT, f.s());
            }
            if self.is_fav(pic) && !self.selecting {
                list.rect(x + TW as i32 - 17, y + TH as i32 - 17, 13, 13).fill(PINK, 6).label(0, -1, 13, font::S12, TEXT, align::CENTER, sym::OK);
            }
            if self.selecting {
                let on = self.is_picked(pos);
                let b = list.rect(x + TW as i32 - 22, y + 4, 18, 18).fill_opa(if on { ACCENT } else { 0x0a1030 }, if on { 255 } else { 170 }, 5).border(if on { ACCENT_L } else { TEXT }, 1);
                if on {
                    b.label(0, 1, 18, font::S12, TEXT, align::CENTER, sym::OK);
                }
                self.checks[k] = Some(b);
            }
        }
        // gives the list its full scroll height, whatever part of it is populated
        list.rect(0, rows as i32 * self.stride() + 2, 1, 1);
        self.cursor = Some(list.rect(0, 0, 10, 10));
        self.place_cursor();
        if reset_scroll {
            self.scroll = 0;
        }
        list.scroll_to(self.scroll, false);
        self.reveal(false);
    }

    fn place_cursor(&mut self) {
        let Some(cur) = self.cursor else { return };
        let (x, y) = self.cell_xy(self.sel);
        if self.cols() == 3 {
            cur.set_pos(x - 3, y - 3);
            cur.resize(TW as i32 + 6, TH as i32 + 6);
        } else {
            cur.set_pos(4, y - 3);
            cur.resize(232, TH as i32 + 6);
        }
        cur.fill_opa(ACCENT, 0, 7).border(ACCENT_L, 2);
    }

    fn reveal(&mut self, animated: bool) {
        let Some(list) = self.list else { return };
        let c = self.cols();
        let rows = self.vlen.div_ceil(c) as i32;
        let max = (rows * self.stride() + 4 - CH).max(0);
        let top = (self.sel / c) as i32 * self.stride();
        let mut y = self.scroll;
        if top < y {
            y = top;
        } else if top + self.stride() + 4 > y + CH {
            y = top + self.stride() + 4 - CH;
        }
        y = y.min(max);
        if y != self.scroll {
            self.scroll = y;
            list.scroll_to(y, animated);
        }
    }

    fn slot_of(&self, pos: usize) -> Option<usize> {
        let s = pos % THUMB_SLOTS;
        (self.slot_key[s] == ((self.generation as u32) << 16 | (pos as u32 + 1))).then_some(s)
    }

    fn attach(&mut self, cell: Obj, slot: usize) {
        if self.slot_failed[slot] {
            cell.label(0, 16, TW as i32, font::S16, SUB, align::CENTER, sym::IMAGE);
        } else {
            cell.image(0, 0, TW as i32, TH as i32, &self.m.thumbs[slot]);
        }
    }

    fn picked_count(&self) -> usize {
        (0..self.vlen).filter(|&p| self.is_picked(p)).count()
    }
    fn is_picked(&self, pos: usize) -> bool {
        self.picked[self.pic(pos) / 8] >> (self.pic(pos) % 8) & 1 != 0
    }
    fn toggle_picked(&mut self, pos: usize) {
        let p = self.pic(pos);
        self.picked[p / 8] ^= 1 << (p % 8);
    }

    /// Decode one missing thumbnail near the selection. False when everything visible is loaded.
    fn load_thumb(&mut self) -> bool {
        if self.screen != Screen::Browse || self.vlen == 0 {
            return false;
        }
        let end = (self.wfirst + WIN).min(self.vlen);
        for d in 0..WIN {
            for pos in [self.sel + d, self.sel.wrapping_sub(d)] {
                if pos < self.wfirst || pos >= end || self.slot_of(pos).is_some() {
                    continue;
                }
                let slot = pos % THUMB_SLOTS;
                let pic = self.pic(pos);
                let mut pb = [0u8; 160];
                let path = self.m.lib.path(pic, &mut pb);
                let ok = load(self.sys, path, Mode::Cover, TW, TH, &mut self.m.thumbs[slot], &mut self.m.scratch);
                self.slot_failed[slot] = !ok;
                self.slot_key[slot] = (self.generation as u32) << 16 | (pos as u32 + 1);
                if let Some(cell) = self.cells[pos - self.wfirst] {
                    self.attach(cell, slot);
                }
                return true;
            }
        }
        false
    }

    fn browse_key(&mut self, k: u16) {
        let c = self.cols();
        if self.vlen > 0 {
            let old = self.sel;
            match k {
                key::LEFT if c == 3 => self.sel = (old + self.vlen - 1) % self.vlen,
                key::RIGHT if c == 3 => self.sel = (old + 1) % self.vlen,
                key::UP => self.sel = if old >= c { old - c } else { ((self.vlen - 1) / c * c + old % c).min(self.vlen - 1) },
                key::DOWN => self.sel = if old + c < self.vlen { old + c } else { old % c },
                key::OK => {
                    if self.selecting {
                        self.toggle_picked(old);
                        self.browse_build(false);
                    } else {
                        self.open_viewer();
                    }
                    return;
                }
                _ => {}
            }
            if self.sel != old {
                let low = self.wfirst > 0 && self.sel < self.wfirst + 2 * c;
                let high = self.wfirst + WIN < self.vlen && self.sel + 2 * c >= self.wfirst + WIN;
                if low || high || self.sel.abs_diff(old) > c {
                    self.browse_build(false);
                } else {
                    self.place_cursor();
                    self.reveal(true);
                }
                return;
            }
        }
        match k {
            key::SOFT_L if self.selecting => {
                let all = self.picked_count() == self.vlen;
                for p in 0..self.vlen {
                    if self.is_picked(p) == all {
                        self.toggle_picked(p);
                    }
                }
                self.browse_build(false);
            }
            key::SOFT_L => self.open_menu(Screen::Browse),
            key::SOFT_R if self.selecting && self.picked_count() > 0 => self.open_menu(Screen::Browse),
            key::SOFT_R if self.selecting => {
                self.selecting = false;
                self.browse_build(false);
            }
            key::SOFT_R => match self.source {
                Source::Album(_) => self.albums(),
                _ => self.hub(),
            },
            _ => {}
        }
    }

    // ---- albums

    fn albums(&mut self) {
        self.screen = Screen::Albums;
        self.afirst = (self.album_sel / 2).saturating_sub(2) * 2;
        self.afirst = self.afirst.min(self.m.lib.ndirs.saturating_sub(COVER_SLOTS) / 2 * 2);
        self.cover_key = [0; COVER_SLOTS];
        self.albums_build();
    }

    fn albums_build(&mut self) {
        let n = self.m.lib.ndirs;
        let root = self.page("Albums", sym::DIRECTORY, "Open", "Back");
        if n == 0 {
            root.label(0, 150, 240, font::S16, SUB, align::CENTER, "No albums");
            return;
        }
        let end = (self.afirst + COVER_SLOTS).min(n);
        for a in self.afirst..end {
            let k = a - self.afirst;
            let (x, y) = (8 + (k % 2) as i32 * 115, CY + 4 + (k / 2) as i32 * 98);
            let on = a == self.album_sel;
            let card = self.card(root, x, y, 109, 92, on);
            let cover = card.rect(0, 0, 109, 58).fill(0x0c1230, 8);
            self.cover_cells[a % COVER_SLOTS] = Some(cover);
            if self.cover_key[a % COVER_SLOTS] == a as u32 + 1 {
                cover.image(0, 0, CW as i32, CHT as i32, &self.m.covers[a % COVER_SLOTS]);
            } else {
                cover.label(0, 20, 109, font::S16, SUB, align::CENTER, sym::IMAGE);
            }
            card.label(6, 60, 98, font::S14, TEXT, align::LEFT, self.m.lib.album_name(a)).ellipsis(17);
            let mut f = Fmt::new();
            let _ = write!(f, "{}", self.album_count(a));
            card.label(6, 76, 98, font::S12, SUB, align::LEFT, f.s());
        }
    }

    fn load_cover(&mut self) -> bool {
        if self.screen != Screen::Albums {
            return false;
        }
        let n = self.m.lib.ndirs;
        let end = (self.afirst + COVER_SLOTS).min(n);
        for d in 0..COVER_SLOTS {
            for a in [self.album_sel + d, self.album_sel.wrapping_sub(d)] {
                if a < self.afirst || a >= end || self.cover_key[a % COVER_SLOTS] == a as u32 + 1 {
                    continue;
                }
                let Some(pic) = (0..self.m.lib.count).map(|k| self.m.lib.order[k] as usize).find(|&p| self.m.lib.album[p] as usize == a) else {
                    self.cover_key[a % COVER_SLOTS] = a as u32 + 1;
                    continue;
                };
                let slot = a % COVER_SLOTS;
                let mut pb = [0u8; 160];
                let path = self.m.lib.path(pic, &mut pb);
                let ok = load(self.sys, path, Mode::Cover, CW, CHT, &mut self.m.covers[slot], &mut self.m.scratch);
                self.cover_key[slot] = a as u32 + 1;
                if let (true, Some(cell)) = (ok, self.cover_cells[slot]) {
                    cell.clear();
                    cell.image(0, 0, CW as i32, CHT as i32, &self.m.covers[slot]);
                }
                return true;
            }
        }
        false
    }

    fn albums_key(&mut self, k: u16) {
        let n = self.m.lib.ndirs;
        let old = self.album_sel;
        if n > 0 {
            match k {
                key::LEFT => self.album_sel = (old + n - 1) % n,
                key::RIGHT => self.album_sel = (old + 1) % n,
                key::UP => self.album_sel = if old >= 2 { old - 2 } else { old },
                key::DOWN => self.album_sel = (old + 2).min(n - 1),
                key::OK | key::SOFT_L => {
                    self.open_browse(Source::Album(old as u8));
                    return;
                }
                _ => {}
            }
        }
        match k {
            key::SOFT_R => self.hub(),
            _ if self.album_sel != old => {
                let row = self.album_sel / 2;
                if row * 2 < self.afirst || row * 2 >= self.afirst + COVER_SLOTS - 2 {
                    self.afirst = (row.saturating_sub(1) * 2).min(n.saturating_sub(COVER_SLOTS) / 2 * 2);
                }
                self.albums_build();
            }
            _ => {}
        }
    }

    // ---- viewer

    fn open_viewer(&mut self) {
        self.screen = Screen::Viewer;
        self.zoom = 0;
        self.slideshow = false;
        self.show_picture();
    }

    fn show_picture(&mut self) {
        let pic = self.pic(self.sel);
        self.m.store.viewed(self.m.lib.hash[pic]);
        let full = self.zoom != 0;
        // placeholder first, so the key press is acknowledged before the decode blocks
        let root = if full {
            let r = self.ui.screen();
            r.clear();
            r.fill(0, 0).gradient(0);
            r
        } else {
            self.viewer_chrome(pic)
        };
        let msg = root.label(0, if full { 152 } else { 160 }, 240, font::S14, SUB, align::CENTER, "Loading...");
        let _ = self.sys.poll_event(30);
        let (w, h, mode) = match self.zoom {
            0 => (240, 240, Mode::Contain),
            1 => (240, 320, Mode::Contain),
            _ => (240, 320, Mode::Cover),
        };
        let mut pb = [0u8; 160];
        let path = self.m.lib.path(pic, &mut pb);
        let ok = load(self.sys, path, mode, w, h, &mut self.m.frame, &mut self.m.scratch);
        if !ok {
            msg.set_text("Can't open this picture");
            return;
        }
        msg.set_text("");
        let y = if full { 0 } else { CY - 4 };
        root.image(0, y, w as i32, h as i32, &self.m.frame);
        if !full {
            self.viewer_overlay(root, pic);
        }
    }

    fn viewer_chrome(&self, pic: usize) -> Obj {
        let mut f = Fmt::new();
        let _ = write!(f, "{} / {}", self.sel + 1, self.vlen);
        let root = self.page("", sym::IMAGE, "Zoom", "Back");
        root.label(40, 27, 130, font::S18, TEXT, align::LEFT, f.s());
        let heart = unsafe { &HEARTS[self.is_fav(pic) as usize] };
        root.image(207, 29, HEART_W as i32, HEART_H as i32, heart);
        root
    }

    fn viewer_overlay(&self, root: Obj, pic: usize) {
        let y = CY - 4;
        if self.m.store.settings.info {
            root.rect(0, y + 240 - 22, 240, 22).fill_opa(0x000000, 150, 0);
            root.label(8, y + 240 - 19, 150, font::S12, TEXT, align::LEFT, self.m.lib.name(pic)).ellipsis(15);
            let mut b = [0u8; 16];
            root.label(150, y + 240 - 19, 82, font::S12, SUB, align::RIGHT, size_text(self.m.lib.size[pic], &mut b));
        }
        if self.vlen > 1 {
            for (x, s) in [(4, sym::LEFT), (208, sym::RIGHT)] {
                root.rect(x, y + 100, 28, 34).fill_opa(0x000000, 110, 10);
                root.label(x, y + 109, 28, font::S16, TEXT, align::CENTER, s);
            }
        }
    }

    fn viewer_key(&mut self, k: u16) {
        self.slideshow = false;
        match k {
            key::LEFT | key::RIGHT if self.vlen > 0 => {
                self.sel = if k == key::RIGHT { (self.sel + 1) % self.vlen } else { (self.sel + self.vlen - 1) % self.vlen };
                self.show_picture();
            }
            key::SOFT_L => {
                self.zoom = (self.zoom + 1) % 3;
                self.show_picture();
            }
            key::UP => {
                let h = self.m.lib.hash[self.pic(self.sel)];
                self.m.store.toggle_fav(h);
                self.show_picture();
            }
            key::OK if self.zoom == 0 => self.open_menu(Screen::Viewer),
            key::OK | key::DOWN => {
                self.zoom = 0;
                self.show_picture();
            }
            key::SOFT_R => self.leave_viewer(),
            _ => {}
        }
    }

    fn leave_viewer(&mut self) {
        self.save();
        // favourites and recents may have changed what this list holds
        if matches!(self.source, Source::Favorites | Source::Recent) {
            let keep = self.m.view[self.sel.min(self.vlen.saturating_sub(1))];
            self.build_view();
            self.sel = (0..self.vlen).find(|&p| self.m.view[p] == keep).unwrap_or(0);
        }
        self.screen = Screen::Browse;
        self.browse_build(false);
    }

    // ---- menus

    fn open_menu(&mut self, back: Screen) {
        self.back = back;
        self.screen = Screen::Menu;
        self.msel = 0;
        let pic = if self.vlen > 0 { Some(self.pic(self.sel)) } else { None };
        let mut items: [Act; 8] = [Act::Cancel; 8];
        let mut n = 0;
        let mut add = |a: Act| {
            items[n] = a;
            n += 1;
        };
        self.menu_title.n = 0;
        match (back, self.selecting) {
            (Screen::Viewer, _) => {
                let _ = self.menu_title.write_str("Options");
                add(if pic.is_some_and(|p| self.is_fav(p)) { Act::Unfavorite } else { Act::Favorite });
                add(Act::Slideshow);
                add(Act::ToggleInfo);
                add(Act::Delete);
                add(Act::Settings);
            }
            (_, true) => {
                let _ = write!(self.menu_title, "{} selected", self.picked_count());
                add(Act::Favorite);
                add(Act::Unfavorite);
                add(Act::Delete);
                add(Act::Cancel);
            }
            _ => {
                let _ = self.menu_title.write_str("Options");
                if self.vlen > 0 {
                    add(Act::Select);
                    add(Act::Slideshow);
                }
                add(Act::Settings);
            }
        }
        self.menu = items;
        self.nmenu = n;
        self.menu_build();
    }

    fn act_label(&self, a: Act) -> (&'static str, &'static str) {
        match a {
            Act::Select => (sym::OK, "Select"),
            Act::Slideshow => (sym::PLAY, "Slideshow"),
            Act::Favorite => (sym::PLUS, "Add to favorites"),
            Act::Unfavorite => (sym::MINUS, "Remove from favorites"),
            Act::ToggleInfo => (sym::EYE, if self.m.store.settings.info { "Hide image info" } else { "Show image info" }),
            Act::Delete => (sym::TRASH, "Delete"),
            Act::DeleteYes => (sym::TRASH, "Yes, delete"),
            Act::Settings => (sym::SETTINGS, "Settings"),
            Act::Cancel => (sym::CLOSE, "Cancel"),
        }
    }

    fn menu_build(&mut self) {
        let root = self.page(self.menu_title.s(), sym::BARS, "Select", "Back");
        for i in 0..self.nmenu {
            let (icon, text) = self.act_label(self.menu[i]);
            let on = i == self.msel;
            let y = CY + 6 + i as i32 * 40;
            let c = self.card(root, 8, y, 224, 36, on);
            let danger = matches!(self.menu[i], Act::Delete | Act::DeleteYes);
            c.label(10, 9, 24, font::S16, if danger { RED } else { ACCENT_L }, align::CENTER, icon);
            c.label(44, 9, 170, font::S14, if danger { RED } else { TEXT }, align::LEFT, text).ellipsis(17);
        }
    }

    fn menu_key(&mut self, k: u16) {
        match k {
            key::UP => self.msel = (self.msel + self.nmenu - 1) % self.nmenu,
            key::DOWN => self.msel = (self.msel + 1) % self.nmenu,
            key::SOFT_R => return self.leave_menu(),
            key::OK | key::SOFT_L => return self.run(self.menu[self.msel]),
            _ => return,
        }
        self.menu_build();
    }

    fn leave_menu(&mut self) {
        match self.back {
            Screen::Viewer => {
                self.screen = Screen::Viewer;
                self.show_picture();
            }
            _ => {
                self.screen = Screen::Browse;
                self.browse_build(false);
            }
        }
    }

    fn selected_pics(&self, out: &mut [u16; MAX]) -> usize {
        let mut n = 0;
        if self.selecting {
            for p in 0..self.vlen {
                if self.is_picked(p) {
                    out[n] = self.m.view[p];
                    n += 1;
                }
            }
        } else if self.vlen > 0 {
            out[0] = self.m.view[self.sel];
            n = 1;
        }
        n
    }

    fn run(&mut self, a: Act) {
        match a {
            Act::Select => {
                self.selecting = true;
                self.picked = [0; MAX / 8];
                self.screen = Screen::Browse;
                self.browse_build(false);
            }
            Act::Slideshow => {
                self.back = Screen::Viewer;
                self.screen = Screen::Viewer;
                self.zoom = 1;
                self.slideshow = true;
                self.show_picture();
            }
            Act::Favorite | Act::Unfavorite => {
                let mut sel = [0u16; MAX];
                let n = self.selected_pics(&mut sel);
                for &p in &sel[..n] {
                    self.m.store.set_fav(self.m.lib.hash[p as usize], a == Act::Favorite);
                }
                self.save();
                self.selecting = false;
                if self.back == Screen::Viewer {
                    return self.leave_menu();
                }
                if self.source == Source::Favorites {
                    self.build_view();
                    self.sel = self.sel.min(self.vlen.saturating_sub(1));
                }
                self.screen = Screen::Browse;
                self.browse_build(false);
            }
            Act::ToggleInfo => {
                self.m.store.settings.info ^= true;
                self.save();
                self.leave_menu();
            }
            Act::Delete => {
                let mut sel = [0u16; MAX];
                let n = self.selected_pics(&mut sel);
                self.menu_title.n = 0;
                let _ = write!(self.menu_title, "Delete {} picture{}?", n, if n == 1 { "" } else { "s" });
                self.menu = [Act::Cancel; 8];
                self.menu[0] = Act::DeleteYes;
                self.nmenu = 2;
                self.msel = 1;
                self.menu_build();
            }
            Act::DeleteYes => self.delete_selected(),
            Act::Settings => {
                self.screen = Screen::Settings;
                self.ssel = 0;
                self.settings_build();
            }
            Act::Cancel => {
                self.selecting = false;
                self.leave_menu();
            }
        }
    }

    fn delete_selected(&mut self) {
        let mut sel = [0u16; MAX];
        let n = self.selected_pics(&mut sel);
        // highest index first: removing one shifts only the ones after it
        sel[..n].sort_unstable_by(|a, b| b.cmp(a));
        let mut failed = 0;
        for &p in &sel[..n] {
            let mut pb = [0u8; 160];
            let path = self.m.lib.path(p as usize, &mut pb);
            if self.sys.remove_file(path) {
                self.m.store.remove(self.m.lib.hash[p as usize]);
                self.m.lib.remove(p as usize);
            } else {
                failed += 1;
            }
        }
        self.m.lib.sort(self.m.store.settings.sort);
        self.save();
        self.selecting = false;
        let first_sel = self.sel;
        self.build_view();
        self.sel = first_sel.min(self.vlen.saturating_sub(1));
        self.screen = Screen::Browse;
        self.browse_build(false);
        if failed > 0 {
            let r = self.ui.screen();
            r.rect(20, 120, 200, 40).fill(0x3a1020, 10).border(RED, 1).label(0, 11, 200, font::S14, TEXT, align::CENTER, "Can't delete (card locked?)");
        }
    }

    // ---- settings

    fn settings_build(&mut self) {
        let root = self.page("Gallery settings", sym::SETTINGS, "Change", "Back");
        let s = self.m.store.settings;
        let mut sl = Fmt::new();
        let _ = write!(sl, "{} s", s.slide);
        let rows: [(&str, &str, &str); 5] = [
            (sym::IMAGE, "View mode", if s.view == 0 { "Grid" } else { "List" }),
            (sym::LOOP, "Sort by", ["Name", "Size", "Newest"][s.sort as usize]),
            (sym::PLAY, "Slideshow", sl.s()),
            (sym::EYE, "Image info", if s.info { "On" } else { "Off" }),
            (sym::TRASH, "Clear history", ""),
        ];
        for (i, (icon, name, val)) in rows.into_iter().enumerate() {
            let c = self.card(root, 8, CY + 4 + i as i32 * 44, 224, 38, i == self.ssel);
            c.label(10, 10, 22, font::S16, ACCENT_L, align::CENTER, icon);
            c.label(40, 10, 110, font::S14, TEXT, align::LEFT, name);
            c.label(130, 10, 84, font::S14, SUB, align::RIGHT, val);
        }
    }

    fn settings_key(&mut self, k: u16) {
        let step = |v: u8, n: u8, back: bool| (v + if back { n - 1 } else { 1 }) % n;
        match k {
            key::UP => self.ssel = (self.ssel + 4) % 5,
            key::DOWN => self.ssel = (self.ssel + 1) % 5,
            key::OK | key::SOFT_L | key::LEFT | key::RIGHT => {
                let back = k == key::LEFT;
                let s = &mut self.m.store.settings;
                match self.ssel {
                    0 => s.view = step(s.view, 2, back),
                    1 => {
                        s.sort = step(s.sort, 3, back);
                        let how = s.sort;
                        self.m.lib.sort(how);
                    }
                    2 => s.slide = match (s.slide, back) {
                        (3, false) | (10, true) => 5,
                        (5, false) | (3, true) => 10,
                        _ => 3,
                    },
                    3 => s.info ^= true,
                    _ => {
                        self.m.store.nrecent = 0;
                    }
                }
            }
            key::SOFT_R => {
                self.save();
                self.build_view();
                self.sel = self.sel.min(self.vlen.saturating_sub(1));
                match self.back {
                    Screen::Viewer => {
                        self.screen = Screen::Viewer;
                        return self.show_picture();
                    }
                    _ => {
                        self.screen = Screen::Browse;
                        return self.browse_build(false);
                    }
                }
            }
            _ => return,
        }
        self.settings_build();
    }

    // ---- main loop

    fn hub_key(&mut self, k: u16) {
        match k {
            key::UP => self.hub_sel = (self.hub_sel + 3) % 4,
            key::DOWN => self.hub_sel = (self.hub_sel + 1) % 4,
            key::OK | key::SOFT_L | key::RIGHT => match self.hub_sel {
                0 => return self.open_browse(Source::All),
                1 => return self.albums(),
                2 => return self.open_browse(Source::Favorites),
                _ => return self.open_browse(Source::Recent),
            },
            key::SOFT_R => {
                self.quit = true;
                return;
            }
            _ => return,
        }
        self.hub();
    }

    fn key(&mut self, k: u16) {
        match self.screen {
            Screen::Hub => self.hub_key(k),
            Screen::Albums => self.albums_key(k),
            Screen::Browse => self.browse_key(k),
            Screen::Viewer => self.viewer_key(k),
            Screen::Menu => self.menu_key(k),
            Screen::Settings => self.settings_key(k),
        }
    }

    fn idle(&mut self) -> bool {
        self.load_thumb() || self.load_cover()
    }

    fn run_loop(&mut self) {
        let mut next_slide = 0u32;
        while !self.quit {
            let busy = self.idle();
            let wait = if busy {
                0
            } else if self.slideshow && self.screen == Screen::Viewer {
                next_slide.wrapping_sub(self.sys.millis()).min(1000)
            } else {
                u32::MAX
            };
            match self.sys.poll_event(wait) {
                Some(e) if e.kind == EV_QUIT => break,
                Some(e) if e.kind == EV_KEY_DOWN => {
                    let was_show = self.slideshow;
                    self.key(e.key);
                    if was_show && self.screen != Screen::Viewer {
                        self.slideshow = false;
                    }
                }
                _ => {
                    if self.slideshow && self.screen == Screen::Viewer && self.sys.millis().wrapping_sub(next_slide) < 0x8000_0000 {
                        self.sel = (self.sel + 1) % self.vlen;
                        self.show_picture();
                        next_slide = self.sys.millis().wrapping_add(self.m.store.settings.slide as u32 * 1000);
                    }
                }
            }
            if self.slideshow && self.screen == Screen::Viewer && !busy && wait == u32::MAX {
                next_slide = self.sys.millis().wrapping_add(self.m.store.settings.slide as u32 * 1000);
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let Some(ui) = sys.ui() else {
        sys.text(8, 8, "Gallery needs the new firmware", 0xffff, 0);
        while !matches!(sys.poll_event(u32::MAX), Some(e) if e.kind == EV_QUIT || e.kind == EV_KEY_DOWN) {}
        return 1;
    };
    // SAFETY: single-threaded, and `app_main` is entered once per launch.
    let m = unsafe { &mut *core::ptr::addr_of_mut!(MEM) };
    m.lib.count = 0;
    m.lib.ndirs = 0;
    m.store = Store::new();
    let mut buf = [0u8; store::FILE_MAX];
    if let Some(n) = sys.read_file(store::FILE, 0, &mut buf) {
        m.store.load(&buf[..n]);
    }
    m.lib.scan(&sys, b"/", 0);
    m.lib.sort(m.store.settings.sort);
    make_hearts(29);
    let mut app = App {
        sys,
        ui,
        m,
        screen: Screen::Hub,
        back: Screen::Hub,
        source: Source::All,
        vlen: 0,
        sel: 0,
        hub_sel: 0,
        album_sel: 0,
        wfirst: 0,
        scroll: 0,
        list: None,
        cursor: None,
        cells: [None; WIN],
        checks: [None; WIN],
        generation: 0,
        slot_key: [0; THUMB_SLOTS],
        slot_failed: [false; THUMB_SLOTS],
        selecting: false,
        picked: [0; MAX / 8],
        afirst: 0,
        cover_key: [0; COVER_SLOTS],
        cover_cells: [None; COVER_SLOTS],
        zoom: 0,
        slideshow: false,
        menu: [Act::Cancel; 8],
        nmenu: 0,
        msel: 0,
        menu_title: Fmt::new(),
        ssel: 0,
        quit: false,
    };
    app.hub();
    app.run_loop();
    app.save();
    0
}
