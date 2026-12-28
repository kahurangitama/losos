//! Music on the OS widget toolkit: home, lists and the player. `app.rs` has the keys, the playback and the pixel fallback.
use super::*;
use sc_sdk::ui::{align, font, Obj, Ui};

const BG: u32 = 0x080a1c;
const TEXT: u32 = 0xf4f5ff;
const SUB: u32 = 0x9aa3c7;
const DIM: u32 = 0x59628c;
const BLUE: u32 = 0x5b6cff;
const PURPLE: u32 = 0xa63df0;
const PINK: u32 = 0xff5fc4;
const WARN: u32 = 0xffb35c;
const CARD: u32 = 0x12173a;
const EDGE: u32 = 0x252d5c;
const SEL: u32 = 0x2b2f7a;
const SEL_BOTTOM: u32 = 0x3f2370;
const SEL_EDGE: u32 = 0x8fa2ff;
const TRACK: u32 = 0x323a6b;
/// Icon tiles: top and bottom colour.
const TILES: [(u32, u32); 4] = [(0xc03aa8, 0x5f2bb0), (0x4c5be8, 0x2c2f96), (0xd0486e, 0x702a72), (0x2f86ea, 0x2c40b0)];

pub const ROWS_M: usize = 6;
const ROW_M: i32 = 40;
const LIST_TOP: i32 = 51;

const COVER: i32 = SIZE as i32;
const COVER_X: i32 = (240 - COVER) / 2;
const COVER_Y: i32 = 27;
const COVER_R: i32 = 12;
/// Glow around the cover: how far it reaches, its opacity.
const GLOW: [(i32, u8); 2] = [(8, 36), (4, 60)];
const GLOW_RGB: u32 = 0x8a4dff;
const BAR_X: i32 = 16;
const BAR_Y: i32 = 215;
const BAR_W: i32 = 208;
const KNOB: i32 = 10;

const PLAY: &str = "\u{f04b}";
const PAUSE: &str = "\u{f04c}";
const REPEAT: &str = "\u{f079}";
const VOLUME: &str = "\u{f028}";
const NOTE: &str = "\u{f001}";
const LIST: &str = "\u{f00b}";
const QUEUE: &str = "\u{f0c9}";
const CHEVRON: &str = "\u{f054}";

/// A Font Awesome icon the system fonts lack: 4 bits of opacity per pixel, high nibble first.
struct Glyph {
    w: i32,
    h: i32,
    px: &'static [u8],
}
static PREV: Glyph = Glyph { w: 12, h: 17, px: &[107, 144, 0, 0, 3, 162, 159, 224, 0, 0, 79, 249, 159, 224, 0, 5, 255, 250, 159, 224, 0, 111, 255, 250, 159, 224, 7, 255, 255, 250, 159, 224, 143, 255, 255, 250, 159, 233, 255, 255, 255, 250, 159, 255, 255, 255, 255, 250, 159, 255, 255, 255, 255, 250, 159, 254, 255, 255, 255, 250, 159, 225, 223, 255, 255, 250, 159, 224, 28, 255, 255, 250, 159, 224, 0, 191, 255, 250, 159, 224, 0, 10, 255, 250, 159, 224, 0, 0, 159, 250, 159, 224, 0, 0, 8, 246, 0, 0, 0, 0, 0, 0] };
static NEXT: Glyph = Glyph { w: 12, h: 17, px: &[74, 32, 0, 0, 10, 180, 191, 227, 0, 0, 15, 248, 207, 255, 64, 0, 15, 248, 207, 255, 245, 0, 15, 248, 207, 255, 255, 96, 15, 248, 207, 255, 255, 247, 15, 248, 207, 255, 255, 255, 159, 248, 207, 255, 255, 255, 255, 248, 207, 255, 255, 255, 255, 248, 207, 255, 255, 255, 223, 248, 207, 255, 255, 252, 31, 248, 207, 255, 255, 176, 15, 248, 207, 255, 250, 0, 15, 248, 207, 255, 128, 0, 15, 248, 191, 247, 0, 0, 15, 248, 127, 96, 0, 0, 15, 247, 0, 0, 0, 0, 0, 0] };
static SHUFFLE: Glyph = Glyph { w: 16, h: 16, px: &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 216, 0, 0, 0, 0, 0, 0, 0, 255, 128, 255, 255, 112, 0, 7, 255, 255, 248, 255, 255, 246, 0, 111, 255, 255, 253, 120, 142, 255, 21, 255, 232, 255, 226, 0, 2, 229, 79, 254, 32, 254, 32, 0, 0, 19, 255, 243, 0, 82, 0, 0, 0, 63, 255, 49, 0, 82, 0, 0, 2, 239, 244, 94, 32, 254, 32, 120, 142, 255, 81, 255, 232, 255, 226, 255, 255, 246, 0, 111, 255, 255, 253, 255, 255, 112, 0, 7, 255, 255, 248, 0, 0, 0, 0, 0, 0, 255, 128, 0, 0, 0, 0, 0, 0, 216, 0, 0, 0, 0, 0, 0, 0, 0, 0] };

/// Pixels of the icons on screen, one buffer each: the toolkit shows them from here.
const ICON_MAX: usize = 20 * 20;
static mut ICON_PX: [[u16; ICON_MAX]; 3] = [[0; ICON_MAX]; 3];

/// Draw an icon centred on (cx, cy) over the plain colour `behind`.
fn icon(p: Obj, slot: usize, g: &Glyph, cx: i32, cy: i32, colour: u32, behind: u32) {
    // SAFETY: the app is single-threaded; the toolkit only reads this while drawing.
    let px = unsafe { &mut (*addr_of_mut!(ICON_PX))[slot] };
    for i in 0..(g.w * g.h) as usize {
        let a = g.px[i / 2] >> (4 - i % 2 * 4) & 15;
        let c = mix(behind, colour, a as i32, 15);
        px[i] = ((c >> 19 & 31) << 11 | (c >> 10 & 63) << 5 | (c >> 3 & 31)) as u16;
    }
    p.image(cx - g.w / 2, cy - g.h / 2, g.w, g.h, &px[..]);
}

/// Side of the small cover on the home screen.
const THUMB: usize = 42;
const THUMB_R: i32 = 7;
static mut THUMB_PX: [u16; THUMB * THUMB] = [0; THUMB * THUMB];

/// Widgets that change while a track plays.
#[derive(Clone, Copy)]
pub struct Widgets {
    pub fill: Option<Obj>,
    pub knob: Option<Obj>,
    pub now: Option<Obj>,
    pub total: Option<Obj>,
}

pub const NO_WIDGETS: Widgets = Widgets { fill: None, knob: None, now: None, total: None };

/// A little text builder for the info line.
struct Line {
    b: [u8; 64],
    n: usize,
}

impl Line {
    fn push(&mut self, s: &str) {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
    }
    fn num(&mut self, v: u32) {
        let mut t = [0u8; 10];
        self.push(fmt_u32(v, &mut t));
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

/// The page: status bar and soft-key labels on the player's own background.
fn frame(ui: Ui, left: &str, right: &str) -> Obj {
    let root = ui.screen();
    root.clear();
    root.fill(BG, 0);
    root.status_bar();
    root.label(14, 298, 104, font::S14, SUB, align::LEFT, left);
    root.label(122, 298, 104, font::S14, SUB, align::RIGHT, right);
    root
}

/// `a` with `b` over it at `t` / `of`.
fn mix(a: u32, b: u32, t: i32, of: i32) -> u32 {
    [16, 8, 0].iter().fold(0, |c, &s| {
        let (x, y) = ((a >> s & 255) as i32, (b >> s & 255) as i32);
        c | ((x + (y - x) * t / of) as u32) << s
    })
}

/// Paint the corners of a square picture with the colour behind it, outside radius `r`.
fn round_corners(px: &mut [u16], side: i32, r: i32, behind: u32) {
    for y in 0..r {
        for x in 0..r {
            let (dx, dy) = (2 * (r - x) - 1, 2 * (r - y) - 1);
            // how much of the pixel is inside the circle, in 1/16
            let inside = ((4 * r * r - dx * dx - dy * dy) * 2 / r + 8).clamp(0, 16);
            for (cx, cy) in [(x, y), (side - 1 - x, y), (x, side - 1 - y), (side - 1 - x, side - 1 - y)] {
                let p = &mut px[(cy * side + cx) as usize];
                let c = *p as u32;
                let c = mix(behind, (c >> 11) << 19 | (c >> 5 & 63) << 10 | (c & 31) << 3, inside, 16);
                *p = ((c >> 19 & 31) << 11 | (c >> 10 & 63) << 5 | (c >> 3 & 31)) as u16;
            }
        }
    }
}

/// After decoding a cover: make the small one, round the corners of both.
pub fn prepare_cover(art: &mut cover::Image) {
    // SAFETY: the app is single-threaded; the toolkit only reads this while drawing.
    let thumb = unsafe { &mut *addr_of_mut!(THUMB_PX) };
    for (i, out) in thumb.iter_mut().enumerate() {
        let (x, y) = (i % THUMB * SIZE / THUMB, i / THUMB * SIZE / THUMB);
        let mut sum = [0u32; 3];
        for k in 0..9 {
            let c = art[(y + k / 3).min(SIZE - 1) * SIZE + (x + k % 3).min(SIZE - 1)] as u32;
            sum = [sum[0] + (c >> 11), sum[1] + (c >> 5 & 63), sum[2] + (c & 31)];
        }
        *out = ((sum[0] / 9) << 11 | (sum[1] / 9) << 5 | sum[2] / 9) as u16;
    }
    round_corners(thumb, THUMB as i32, THUMB_R, CARD);
    let glow = GLOW.iter().fold(BG, |c, g| mix(c, GLOW_RGB, g.1 as i32, 255));
    round_corners(&mut art[..], COVER, COVER_R, glow);
}

/// A big note in a 60 x 64 box (the large fonts have no symbols).
fn big_note(p: Obj, x: i32, y: i32, c: u32) {
    p.rect(x + 16, y, 44, 12).fill(c, 3);
    p.rect(x + 16, y + 4, 5, 50).fill(c, 2);
    p.rect(x + 55, y + 4, 5, 42).fill(c, 2);
    p.rect(x, y + 46, 21, 17).fill(c, 8);
    p.rect(x + 39, y + 38, 21, 17).fill(c, 8);
}

fn person(p: Obj, x: i32, y: i32, c: u32) {
    p.rect(x + 5, y, 8, 8).fill(c, 4);
    p.rect(x + 1, y + 10, 16, 8).fill(c, 4);
}

/// A playlist's name: its file name without the extension.
fn list_name(path: &str) -> crate::text::Label {
    let name = path.rsplit('/').next().unwrap_or(path);
    crate::text::Label::from_utf8(name.rsplit_once('.').map_or(name, |x| x.0).as_bytes())
}

fn count(n: usize, one: &str, many: &str) -> Line {
    let mut l = Line { b: [0; 64], n: 0 };
    l.num(n as u32);
    l.push(" ");
    l.push(if n == 1 { one } else { many });
    l
}

fn draw_toast(root: Obj, text: &str) {
    root.rect(30, 256, 180, 30).fill(SEL, 15).border(SEL_EDGE, 1).label(0, 7, 180, font::S12, TEXT, align::CENTER, text);
}

impl App<'_> {
    pub(super) fn draw_scan_ui(&mut self, ui: Ui) -> Obj {
        let root = frame(ui, "", "");
        big_note(root, 88, 86, PURPLE);
        root.label(10, 176, 220, font::S16, TEXT, align::CENTER, "Looking for music");
        root.label(10, 200, 220, font::S12, SUB, align::CENTER, "")
    }

    pub(super) fn draw_home_ui(&mut self, ui: Ui) {
        let root = frame(ui, "Select", "Exit");
        let sel = self.st.sel[Screen::Home as usize];
        root.label(12, 23, 200, font::S18, TEXT, align::LEFT, "Music");
        let tiles = [
            ("Songs", NOTE, self.lib.count), ("Artists", "", self.st.artist_count),
            ("Playlists", LIST, self.lib.list_count), ("Queue", QUEUE, self.st.qlen),
        ];
        for (i, (name, icon, n)) in tiles.into_iter().enumerate() {
            let t = root.rect(8 + i as i32 % 2 * 116, 51 + i as i32 / 2 * 62, 108, 54).fill(TILES[i].0, 12).gradient(TILES[i].1);
            if i == sel {
                t.border(TEXT, 2);
            }
            if icon.is_empty() {
                person(t, 11, 18, TEXT);
            } else {
                t.label(6, 17, 28, font::S18, TEXT, align::CENTER, icon);
            }
            t.label(38, 10, 68, font::S14, TEXT, align::LEFT, name);
            let mut l = Line { b: [0; 64], n: 0 };
            l.num(n as u32);
            t.label(38, 28, 66, font::S12, 0xdcdcf8, align::LEFT, l.as_str());
        }
        let current = self.current();
        root.label(12, 181, 216, font::S14, TEXT, align::LEFT, if current.is_some() { "Continue listening" } else { "Quick start" });
        let c = root.rect(8, 204, 224, 58).fill(CARD, 12).border(if sel == 4 { SEL_EDGE } else { EDGE }, if sel == 4 { 2 } else { 1 });
        let side = THUMB as i32;
        if current.is_some() && self.st.has_cover {
            // SAFETY: written only in `prepare_cover`, on this thread
            c.image(8, 8, side, side, unsafe { &*addr_of_mut!(THUMB_PX) });
        } else {
            let t = c.rect(8, 8, side, side).fill(BLUE, THUMB_R).gradient(PURPLE);
            t.label(0, 11, side, font::S18, TEXT, align::CENTER, NOTE);
        }
        let songs = count(self.lib.count, "song", "songs");
        let (title, sub) = match current {
            Some(id) => (self.lib.title(id), self.lib.artist(id)),
            None if self.lib.count > 0 => ("Shuffle all", songs.as_str()),
            None => ("No music yet", "Copy songs to the card"),
        };
        c.label(58, if sub.is_empty() { 20 } else { 11 }, 118, font::S14, TEXT, align::LEFT, title).ellipsis(18);
        c.label(58, 30, 118, font::S12, SUB, align::LEFT, sub).ellipsis(15);
        if self.lib.count > 0 {
            let playing = self.st.loaded && !self.st.paused;
            let b = c.rect(182, 13, 32, 32).fill(BLUE, 16).gradient(PURPLE);
            b.label(if playing { 0 } else { 1 }, 8, 32, font::S14, TEXT, align::CENTER, if playing { PAUSE } else { PLAY });
        }
        if !self.st.toast.is_empty() {
            draw_toast(root, self.st.toast);
        }
    }

    pub(super) fn draw_list_ui(&mut self, ui: Ui) {
        let screen = self.st.screen;
        let k = screen as usize;
        let len = self.list_len();
        self.st.sel[k] = self.st.sel[k].min(len.saturating_sub(1));
        let sel = self.st.sel[k];
        self.st.top[k] = self.st.top[k].clamp((sel + 1).saturating_sub(ROWS_M), sel);
        let top = self.st.top[k];
        let root = frame(ui, if self.st.qlen > 0 { "Player" } else { "" }, "Back");
        let opened;
        let title = match screen {
            Screen::Songs => "Songs",
            Screen::Artists => "Artists",
            Screen::Playlists => "Playlists",
            Screen::Playlist if self.st.view_from == Screen::Artists => self.lib.artist(self.st.artists[self.st.sel[Screen::Artists as usize]] as usize),
            Screen::Playlist => {
                opened = list_name(self.lib.list_path(self.st.sel[Screen::Playlists as usize]).0);
                opened.as_str()
            }
            _ => "Queue",
        };
        root.label(12, 23, 156, font::S18, TEXT, align::LEFT, title).ellipsis(22);
        if len == 0 {
            let (a, b) = match screen {
                Screen::Songs => ("No music on the SD card", "Add .mp3 .m4a .aac .wav .mid files"),
                Screen::Artists => ("No artists", "The songs have no artist tags"),
                Screen::Playlists => ("No playlists", "Add .m3u files to the card"),
                Screen::Playlist => ("Nothing to play here", "No listed file was found"),
                _ => ("The queue is empty", "* on a song adds it"),
            };
            big_note(root, 88, 96, EDGE);
            root.label(10, 182, 220, font::S14, TEXT, align::CENTER, a);
            root.label(10, 204, 220, font::S12, SUB, align::CENTER, b);
        } else {
            let mut l = Line { b: [0; 64], n: 0 };
            l.num(sel as u32 + 1);
            l.push(" / ");
            l.num(len as u32);
            root.label(168, 28, 60, font::S12, SUB, align::RIGHT, l.as_str());
        }
        if len > ROWS_M {
            let h = ROWS_M as i32 * ROW_M - 2;
            let thumb = (h * ROWS_M as i32 / len as i32).max(16);
            root.rect(235, LIST_TOP, 3, h).fill(CARD, 1);
            root.rect(235, LIST_TOP + (h - thumb) * top as i32 / (len - ROWS_M) as i32, 3, thumb).fill(DIM, 1);
        }
        let groups = matches!(screen, Screen::Playlists | Screen::Artists);
        let playing = self.current();
        for (row, i) in (top..len.min(top + ROWS_M)).enumerate() {
            let r = root.rect(6, LIST_TOP + row as i32 * ROW_M, 226, ROW_M - 2);
            if i == sel {
                r.fill(SEL, 11).gradient(SEL_BOTTOM).border(SEL_EDGE, 1);
            } else if groups {
                r.fill(CARD, 11).border(EDGE, 1);
            } else if i + 1 != sel {
                r.rect(42, ROW_M - 2, 178, 1).fill(EDGE, 0);
            }
            let tile = r.rect(6, 5, 28, 28).fill(TILES[i % 4].0, 8).gradient(TILES[i % 4].1);
            if groups {
                r.label(204, 11, 16, font::S12, SUB, align::CENTER, CHEVRON);
                if screen == Screen::Playlists {
                    tile.label(0, 6, 28, font::S14, TEXT, align::CENTER, LIST);
                    r.label(42, 10, 158, font::S14, TEXT, align::LEFT, list_name(self.lib.list_path(i).0).as_str()).ellipsis(18);
                } else {
                    person(tile, 5, 5, TEXT);
                    let artist = self.lib.artist(self.st.artists[i] as usize);
                    let n = (0..self.lib.count).filter(|&t| self.lib.artist(t).eq_ignore_ascii_case(artist)).count();
                    r.label(42, 3, 158, font::S14, TEXT, align::LEFT, artist).ellipsis(18);
                    r.label(42, 20, 158, font::S12, SUB, align::LEFT, count(n, "song", "songs").as_str());
                }
                continue;
            }
            let (id, is_current) = match screen {
                Screen::Songs => (i, playing == Some(i)),
                Screen::Playlist => (self.st.view[i] as usize, playing == Some(self.st.view[i] as usize)),
                _ => (self.st.queue[i] as usize, self.st.order[self.st.at] as usize == i),
            };
            if is_current {
                for (x, h) in [(7, 10), (12, 16), (17, 7)] {
                    tile.rect(x, 22 - h, 3, h).fill(TEXT, 1);
                }
            } else {
                tile.label(0, 6, 28, font::S14, TEXT, align::CENTER, NOTE);
            }
            let artist = self.lib.artist(id);
            let colour = if is_current { PINK } else { TEXT };
            r.label(42, if artist.is_empty() { 10 } else { 3 }, 178, font::S14, colour, align::LEFT, self.lib.title(id)).ellipsis(18);
            if !artist.is_empty() {
                r.label(42, 20, 178, font::S12, SUB, align::LEFT, artist).ellipsis(15);
            }
        }
        if !self.st.toast.is_empty() {
            draw_toast(root, self.st.toast);
        }
    }

    pub(super) fn draw_playing_ui(&mut self, ui: Ui) {
        let root = frame(ui, "Queue", "Back");
        let playing = self.st.loaded && !self.st.paused;
        // sound waves at the sides, flat while paused
        for (i, h) in [30, 52, 22, 64, 36, 16].into_iter().enumerate() {
            let i = i as i32;
            let h = if playing { h } else { 4 };
            let y = COVER_Y + (COVER - h) / 2;
            root.rect(38 - i * 6, y, 2, h).fill(mix(PINK, BG, 2 + i * 2, 14), 1);
            root.rect(200 + i * 6, y, 2, h).fill(mix(BLUE, BG, 2 + i * 2, 14), 1);
        }
        for (out, opa) in GLOW {
            root.rect(COVER_X - out, COVER_Y - out, COVER + 2 * out, COVER + 2 * out).fill_opa(GLOW_RGB, opa, COVER_R + out);
        }
        if self.st.has_cover {
            root.image(COVER_X, COVER_Y, COVER, COVER, &self.art[..]);
        } else {
            let tile = root.rect(COVER_X, COVER_Y, COVER, COVER).fill(0x3b3fc4, COVER_R).gradient(0x8a2f9e);
            big_note(tile, 34, 34, 0xe6dcff);
        }
        if self.st.qlen > 0 {
            let mut l = Line { b: [0; 64], n: 0 };
            l.num(self.st.at as u32 + 1);
            l.push("/");
            l.num(self.st.qlen as u32);
            root.label(1, 27, 42, font::S12, SUB, align::CENTER, l.as_str());
        }

        if let Some(id) = self.current() {
            root.label(10, 172, 220, font::S16, TEXT, align::CENTER, self.lib.title(id)).ellipsis(20);
            let (text, colour) = if self.st.error.is_empty() { (self.lib.artist(id), SUB) } else { (self.st.error, WARN) };
            root.label(10, 193, 220, font::S12, colour, align::CENTER, text).ellipsis(15);
        }

        root.rect(BAR_X, BAR_Y, BAR_W, 4).fill(TRACK, 2);
        self.w.fill = Some(root.rect(BAR_X, BAR_Y, 1, 4).fill(PINK, 2));
        self.w.knob = Some(root.rect(BAR_X, BAR_Y + 2 - KNOB / 2, KNOB, KNOB).fill(TEXT, KNOB / 2));
        self.w.now = Some(root.label(BAR_X, 224, 60, font::S12, SUB, align::LEFT, "0:00"));
        self.w.total = Some(root.label(BAR_X + BAR_W - 60, 224, 60, font::S12, SUB, align::RIGHT, "0:00"));

        let on = |x: bool| if x { PINK } else { DIM };
        icon(root, 0, &SHUFFLE, 26, 262, on(self.st.shuffle), BG);
        icon(root, 1, &PREV, 70, 262, TEXT, BG);
        icon(root, 2, &NEXT, 170, 262, TEXT, BG);
        root.label(198, 253, 32, font::S16, on(self.st.repeat != Repeat::Off), align::CENTER, REPEAT);
        if self.st.repeat == Repeat::One {
            root.label(198, 270, 32, font::S12, PINK, align::CENTER, "1");
        }
        let button = root.rect(96, 238, 48, 48).fill(BLUE, 24).gradient(0xc43df0);
        // the triangle looks centred a little to the right
        button.label(if playing { 0 } else { 2 }, 14, 48, font::S18, TEXT, align::CENTER, if playing { PAUSE } else { PLAY });

        if self.st.toast == VOLUME_TOAST {
            let t = root.rect(COVER_X + 4, COVER_Y + COVER - 34, COVER - 8, 28).fill(CARD, 14).border(EDGE, 1);
            t.label(6, 6, 22, font::S14, TEXT, align::CENTER, VOLUME);
            t.rect(32, 12, 64, 4).fill(TRACK, 2);
            let volume = self.volume();
            if volume > 0 {
                t.rect(32, 12, 64 * volume as i32 / sc_sdk::VOLUME_MAX as i32, 4).fill(PINK, 2);
            }
            let mut l = Line { b: [0; 64], n: 0 };
            l.num(volume as u32);
            t.label(98, 6, 24, font::S12, TEXT, align::CENTER, l.as_str());
        }
        self.st.shown_second = u32::MAX;
    }

    pub(super) fn draw_progress_ui(&mut self) {
        let dur = self.info().duration_ms;
        let pos = if self.st.loaded { self.st.wind.map_or(self.position_ms(), |w| w.0).min(dur) } else { 0 };
        if pos / 1000 == self.st.shown_second {
            return;
        }
        self.st.shown_second = pos / 1000;
        let w = if dur > 0 && self.st.loaded { (pos as u64 * BAR_W as u64 / dur as u64) as i32 } else { 0 };
        if let Some(f) = self.w.fill {
            f.resize(w.max(1), 4);
        }
        if let Some(k) = self.w.knob {
            k.set_pos(BAR_X + w * (BAR_W - KNOB) / BAR_W, BAR_Y + 2 - KNOB / 2);
        }
        let mut b = [0u8; 8];
        if let Some(l) = self.w.now {
            l.set_text(clock(pos / 1000, &mut b));
        }
        let mut b2 = [0u8; 8];
        if let Some(l) = self.w.total {
            l.set_text(clock(if self.st.loaded { dur / 1000 } else { 0 }, &mut b2));
        }
    }
}
