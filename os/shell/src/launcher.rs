//! The launcher: built-in entries and one tile per app, as a paged grid of 3x4 that mirrors the keypad, or as a list.
//! Also the options sheet opened by holding OK (Move, Info) and the info page.
use crate::draw::*;
use crate::{Host, Screen, Shell, BUILTIN, MAX_TILES};
use sc_abi::key;
use sc_appmgr::{Kind, Tile};
use sc_nui::{Align, Font, Obj, Ui};

/// Hash of a tile's name; the launcher order is saved as a list of these.
pub(crate) fn tile_hash(name: &str) -> u16 {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    (h ^ (h >> 16)) as u16
}

/// Rows of the list that exist at a time: the nine on screen and as many on either side of the selected one.
const LIST_POOL: usize = 20;
const LIST_ROW: i32 = pick(28, 34);
/// The side of an app's picture in the grid, in pixels: it comes in 48 and 24.
pub(crate) const TILE: i32 = pick(48, 24);
/// The widgets count pixels in 16 bits, so the list ends here; the grid shows every tile.
const LIST_MAX: usize = i16::MAX as usize / LIST_ROW as usize;

/// Room for the icons on screen: 12 tiles of 48x48, 3 bytes a pixel (RGB565 and alpha). The list needs less: `LIST_POOL` of
/// 24x24.
const ICON_POOL_BYTES: usize = if COMPACT { LIST_POOL * 24 * 24 * 3 } else { 12 * 48 * 48 * 3 };
static mut ICON_POOL: [u16; ICON_POOL_BYTES / 2] = [0; ICON_POOL_BYTES / 2];

/// A byte array that starts on a word boundary (the UI reads the pixels as 16-bit values).
#[repr(align(4))]
struct Aligned<const N: usize>([u8; N]);

/// The icons of the OS's own tiles, made by `tools/icons_to_bin.py` from the icon pack: `side * side` RGB565 pixels, then
/// `side * side` alpha bytes, like the icons of an app.
macro_rules! builtin_icons {
    ($($name:literal),*) => {
        [$({
            static S24: Aligned<{ 24 * 24 * 3 }> = Aligned(*include_bytes!(concat!("../assets/icons/", $name, "_24.bin")));
            static S48: Aligned<{ 48 * 48 * 3 }> = Aligned(*include_bytes!(concat!("../assets/icons/", $name, "_48.bin")));
            [&S24.0 as &[u8], &S48.0 as &[u8]]
        }),*]
    };
}
/// In the order of `BUILTIN`; inside, the sides 24 and 48.
#[cfg(not(feature = "store"))]
pub(crate) static BUILTIN_ICONS: [[&[u8]; 2]; 4] = builtin_icons!("phone", "contacts", "messages", "settings");
#[cfg(feature = "store")]
pub(crate) static BUILTIN_ICONS: [[&[u8]; 2]; 5] = builtin_icons!("phone", "contacts", "messages", "settings", "caviar");

/// The icon of `side` x `side` pixels of `tile` (an app's own, or the OS's), as `icon_bytes(side)` bytes. For an app it
/// is read into slot `slot` of the pool; the UI draws straight from memory, so the pixels stay there until the screen is
/// built again. `None` for an app without icons (its tile is a letter). Nothing is ever clipped: the icon is the shape.
fn app_icon<H: Host>(host: &H, tile: &Tile, slot: usize, side: usize) -> Option<&'static [u8]> {
    let n = side * side * 3;
    if (slot + 1) * n > ICON_POOL_BYTES {
        return None;
    }
    // SAFETY: single-threaded UI. Slots do not overlap, and the images of the previous screen are gone when one is built.
    let buf = unsafe { core::slice::from_raw_parts_mut((core::ptr::addr_of_mut!(ICON_POOL) as *mut u8).add(slot * n), n) };
    if let Some(entry) = tile.system() {
        let set = BUILTIN_ICONS.get(entry)?;
        return match side {
            24 => Some(set[0]),
            48 => Some(set[1]),
            _ => None,
        };
    }
    if host.tile_icon(tile, side, buf) {
        Some(buf)
    } else {
        None
    }
}

/// The whole pool, for the store's list (its pages show no icons of the launcher).
#[cfg(feature = "store")]
pub(crate) fn icon_pool() -> &'static mut [u8] {
    // SAFETY: as in `app_icon`.
    unsafe { core::slice::from_raw_parts_mut(core::ptr::addr_of_mut!(ICON_POOL) as *mut u8, ICON_POOL_BYTES) }
}

/// The 24x24 tile of an app that need not be installed: its icon, or a letter.
#[cfg(feature = "store")]
pub(crate) fn app_tile(p: Obj, x: i32, y: i32, name: &str, icon: Option<&'static [u8]>) {
    if let Some(px) = icon {
        p.icon_image(24, 24, px).set_pos(x, y);
        return;
    }
    let (top, bottom) = APP_COLORS[tile_hash(name) as usize % APP_COLORS.len()];
    let t = p.rect(x, y, 24, 24).fill(top, 5).gradient(bottom);
    t.label(0, 3, 24, Font::Body, WHITE, Align::Center, first_letter(tr(name), &mut [0; 4]));
}

/// The logo of the boot splash without its black background, as an icon image with its size. It uses the icon pool, so
/// not on a screen with app icons.
pub(crate) fn logo() -> Option<(u16, u16, &'static [u8])> {
    let (w, h) = sc_gfx::splash::size();
    let n = w as usize * h as usize;
    if n == 0 || n * 3 > ICON_POOL_BYTES {
        return None;
    }
    // SAFETY: as in `app_icon`.
    let buf = unsafe { core::slice::from_raw_parts_mut(core::ptr::addr_of_mut!(ICON_POOL) as *mut u8, n * 3) };
    let (rgb, alpha) = buf.split_at_mut(n * 2);
    let mut i = 0;
    let whole = sc_gfx::splash::pixels(|px| {
        for &c in px {
            let c = c as u32;
            let (r, g, b) = (c >> 11, c >> 5 & 63, c & 31);
            // Black shows through: the brightest channel is the coverage, and the colour is what black dimmed.
            let a = (r * 2).max(g).max(b * 2).min(62);
            let full = |v: u32, max: u32| if a == 0 { 0 } else { (v * 62 / a).min(max) };
            let c = (full(r, 31) << 11 | full(g, 63) << 5 | full(b, 31)) as u16;
            rgb[i * 2..i * 2 + 2].copy_from_slice(&c.to_le_bytes());
            alpha[i] = (a * 255 / 62) as u8;
            i += 1;
        }
    });
    if !whole {
        return None;
    }
    // Half as wide and high, or it would not leave room for the lines under it. The small picture goes to the start of the large one: first
    // all colours, then the opacity, whose source lies behind.
    let (w2, h2) = (w as usize / 2, h as usize / 2);
    let (w, m) = (w as usize, w2 * h2);
    let four = |x: usize, y: usize| [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| (y * 2 + j) * w + x * 2 + i);
    for i in 0..m {
        let at = four(i % w2, i / w2);
        // colours count as much as they can be seen
        let sum: u32 = at.iter().map(|&p| buf[n * 2 + p] as u32).sum::<u32>().max(1);
        let mean = |shift: u32, mask: u32| at.iter().map(|&p| (u16::from_le_bytes([buf[p * 2], buf[p * 2 + 1]]) as u32 >> shift & mask) * buf[n * 2 + p] as u32).sum::<u32>() / sum;
        let c = (mean(11, 31) << 11 | mean(5, 63) << 5 | mean(0, 31)) as u16;
        buf[i * 2..i * 2 + 2].copy_from_slice(&c.to_le_bytes());
    }
    for i in 0..m {
        let sum: u32 = four(i % w2, i / w2).iter().map(|&p| buf[n * 2 + p] as u32).sum();
        buf[m * 2 + i] = (sum / 4) as u8;
    }
    Some((w2 as u16, h2 as u16, &buf[..m * 3]))
}

/// The tiles a new phone starts with, on the keys 1 to 9, *, 0 and #. The others follow.
const FIRST: [&str; 12] =
    ["Messages", "Contacts", "Phone", "Music", "Радіо", "Calendar", "Clock", "Calculator", "Диктофон", "Camera", "Files", "Settings"];
/// So many pages have a dot each; more are counted in figures.
const DOTS_MAX: usize = 16;
/// Tiles on a page of the grid.
pub(crate) const PAGE: usize = 12;

/// Backgrounds of app tiles that have no icon of their own: picked by the app's name.
const APP_COLORS: [(u32, u32); 8] = [
    (0x2f8cf0, 0x1558b8),
    (0x2fb457, 0x157a35),
    (0xd98a3d, 0xa65c1c),
    (0x8b55e6, 0x5b2fb0),
    (0xe0447e, 0xa81f55),
    (0x14b8a6, 0x0f766e),
    (0xef6a3a, 0xb7431a),
    (0x66717e, 0x3d4650),
];

/// Columns of the grid.
const COLS: usize = if FLAT { 4 } else { 3 };

/// The mark of the focus on tile `i`: (x, y, width, height).
pub(crate) fn tile_place(i: usize) -> (i32, i32, i32, i32) {
    (fit(19, 9, 8) + (i % PAGE % COLS) as i32 * fit(72, 57, 53), fit(43, 39, 38) + (i % PAGE / COLS) as i32 * fit(60, 36, 34), pick(58, 38), fit(58, 36, 34))
}

impl Shell {
    /// Columns of the grid, 0 for the list.
    pub(crate) fn grid_cols(&self) -> usize {
        if self.menu_layout == 0 { COLS } else { 0 }
    }

    /// Where a tile that is new in the menu goes: the saved order first, then the default order of a new phone, then the rest.
    pub(crate) fn rank(&self, name: &str) -> usize {
        let h = tile_hash(name);
        self.saved_order[..self.saved_len].iter().position(|&x| x == h).unwrap_or_else(|| {
            // the store comes after the apps
            let last = FIRST.len() + (name == "Caviar") as usize;
            self.saved_len + FIRST.iter().position(|&f| f == name && self.saved_len == 0).unwrap_or(last)
        })
    }

    /// Two tiles changed places (`moved`), and the selection goes with its tile to `to`. The first tiles are also kept in
    /// the settings, for a card that has no index of the menu.
    pub(crate) fn tile_moved<H: Host>(&mut self, ui: &mut Ui, host: &H, to: usize, moved: bool) {
        if !moved {
            return self.toast(ui, "Card error");
        }
        let mut n = 0;
        host.each_tile(&mut |i, t| {
            if i < MAX_TILES {
                self.saved_order[i] = tile_hash(t.name());
                n = i + 1;
            }
            i + 1 >= MAX_TILES
        });
        self.saved_len = n;
        self.menu_sel = to;
        self.show(ui, host, Screen::Menu, to);
    }

    /// The tile that is selected when the launcher opens: the second one, Contacts on a new phone.
    pub(crate) fn menu_start<H: Host>(&self, host: &H) -> usize {
        if self.grid_cols() == 0 { 0 } else { 1.min(host.tile_count().saturating_sub(1)) }
    }

    /// Arrow keys in the launcher. In the grid Up and Down go round in the column, Left and Right leave the page at its edge.
    pub(crate) fn menu_move<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) {
        let (n, sel) = (self.count, self.sel);
        if n == 0 {
            return;
        }
        let cols = self.grid_cols();
        if cols == 0 {
            return match k {
                key::UP => self.select(host, (sel + n - 1) % n),
                key::DOWN => self.select(host, (sel + 1) % n),
                _ => {}
            };
        }
        let (page, at) = (sel / PAGE, sel % PAGE);
        let pages = n.div_ceil(PAGE);
        let here = (n - page * PAGE).min(PAGE);
        let (col, row) = (at % cols, at / cols);
        // rows of this page that reach the column
        let rows = (here - col).div_ceil(cols);
        let to = match k {
            key::UP => page * PAGE + (row + rows - 1) % rows * cols + col,
            key::DOWN => page * PAGE + (row + 1) % rows * cols + col,
            key::LEFT if col > 0 => sel - 1,
            key::LEFT => ((page + pages - 1) % pages * PAGE + row * cols + cols - 1).min(n - 1),
            _ if col + 1 < cols && at + 1 < here => sel + 1,
            _ => ((page + 1) % pages * PAGE + row * cols).min(n - 1),
        };
        if to / PAGE != page {
            self.page_turn = if k == key::LEFT || k == key::UP { -1 } else { 1 };
            self.show(ui, host, Screen::Menu, to);
        } else {
            self.select(host, to);
        }
    }

    /// The tile of the page shown that key `k` stands for: the grid mirrors the keypad.
    pub(crate) fn menu_key(&self, k: u16) -> Option<usize> {
        let at = match k {
            key::STAR => 9,
            key::DIGIT0 => 10,
            key::POUND => 11,
            _ => (k.checked_sub(key::DIGIT0 + 1)? as usize).lt(&9).then(|| (k - key::DIGIT0 - 1) as usize)?,
        };
        let i = self.sel / PAGE * PAGE + at;
        (self.grid_cols() != 0 && i < self.count).then_some(i)
    }

    /// The icon of a tile at (x, y): its own, or the first letter of the name on a colour.
    pub(crate) fn tile_icon<H: Host>(&self, host: &H, p: Obj, tile: &Tile, slot: usize, side: i32, x: i32, y: i32) -> Obj {
        if let Some(px) = app_icon(host, tile, slot, side as usize) {
            let icon = p.icon_image(side as u16, side as u16, px);
            icon.set_pos(x, y);
            return icon;
        }
        let large = side == 48;
        let side = units(side);
        let (top, bottom) = APP_COLORS[tile_hash(tile.name()) as usize % APP_COLORS.len()];
        let t = p.rect(x, y, side, side).fill(top, side * 11 / 48).gradient(bottom);
        let mut b = [0u8; 4];
        let letter = first_letter(tr(tile.name()), &mut b);
        let (font, line) = if large { (Font::DisplayTitle, 26) } else { (Font::Body, 17) };
        t.label(0, (side - line) / 2, side, font, WHITE, Align::Center, letter);
        t
    }

    /// The icon of tile `i` on the box that grows out of it.
    pub(crate) fn cover_icon<H: Host>(&self, host: &H, cover: Obj, i: usize) -> Option<Obj> {
        // only over its own tile: the icon takes the place of the one there in the pool
        let here = self.menu_box.is_some() && self.sel == i;
        let tile = host.tile(i).filter(|_| here)?;
        Some(self.tile_icon(host, cover, &tile, i % PAGE, TILE, 0, 0))
    }

    /// The launcher screen (67:1095).
    pub(crate) fn menu<H: Host>(&mut self, root: Obj, host: &H) {
        let list = self.grid_cols() == 0;
        self.count = host.tile_count().min(if list { LIST_MAX } else { usize::MAX });
        self.sel = self.sel.min(self.count.saturating_sub(1));
        if list {
            self.menu_list(root, host)
        } else {
            self.menu_grid(root, host)
        }
        if self.moving {
            keys(root, "", "Done", "Back")
        } else {
            keys(root, "Options", "Open", "Back")
        }
    }

    /// Glide the mark of the focus from tile `old` to tile `i` of the page shown, and show the title and the key's name of `i`.
    pub(crate) fn focus_tile<H: Host>(&mut self, host: &H, old: usize, i: usize) {
        if let Some(b) = self.menu_box {
            let ((ox, oy, ..), (x, y, ..)) = (tile_place(old), tile_place(i));
            b.set_pos(x, y);
            if self.animate && old != i {
                b.slide_from(ox - x, oy - y, crate::motion::GLIDE_MS);
                if let Some(icon) = self.tile_icons[i % PAGE] {
                    icon.hop(-6, 340, 40);
                }
            }
        }
        if let Some(t) = self.menu_title {
            let tile = host.tile(i);
            t.set_text(tile.as_ref().map_or("", |tile| tr(tile.name())));
        }
        if let Some(t) = self.menu_key {
            t.set_text(KEYS[i % PAGE]);
        }
    }

    fn menu_grid<H: Host>(&mut self, root: Obj, host: &H) {
        self.menu_title = Some(title_text(root, "").ellipsis(18));
        self.menu_title.unwrap().resize(WIDE - 40, 18);
        self.menu_key = Some(key_chip(root, WIDE - 24, 22, true).label(0, 0, 16, Font::Caption, WHITE, Align::Center, ""));
        // the focus is drawn first, so the tiles are over it
        self.menu_box = Some(root.rect(0, 0, tile_place(0).2, tile_place(0).3).fill(sel(), pick(17, 10)).border(sel_line(), 1));
        let page = self.sel / PAGE;
        for k in 0..PAGE.min(self.count - page * PAGE) {
            let (x, y, w, h) = tile_place(k);
            let (x, y) = (x + (w - units(TILE)) / 2, y + (h - units(TILE)) / 2);
            let Some(tile) = host.tile(page * PAGE + k) else { continue };
            self.tile_icons[k] = Some(self.tile_icon(host, root, &tile, k, TILE, x, y));
            let news = match tile.system().and_then(|n| BUILTIN.get(n)) {
                Some(&"Messages") => host.messages().map_or(0, |m| m.count_new()),
                Some(&"Phone") => host.calls().map_or(0, |c| c.missed()),
                _ => 0,
            };
            badge(root, x + pick(32, 24), y + pick(4, -2), news);
        }
        self.focus_tile(host, self.sel, self.sel);
        let pages = self.count.div_ceil(PAGE);
        if pages > DOTS_MAX {
            let mut t = Text::new();
            let _ = core::fmt::Write::write_fmt(&mut t, format_args!("{} / {}", page + 1, pages));
            root.label(0, BAR - 13, WIDE, Font::Small, ink2(), Align::Center, t.as_str());
        } else if pages > 1 {
            let lit = page_dots(root, BAR - fit(9, 7, 6), pages, page);
            if self.animate && self.page_turn != 0 {
                lit.slide_from(-9 * self.page_turn, 0, 220);
            }
        }
    }

    /// The launcher as a list: the icon and the name on each row.
    fn menu_list<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Menu");
        let l = self.make_list(root, TOP, PAGE_H, LIST_ROW);
        let rows = LIST_POOL.min(self.count);
        if rows < self.count {
            self.pool = rows;
            // gives the list its full scroll height
            l.rect(0, self.count as i32 * LIST_ROW - 1, 1, 1);
        }
        let first = self.sel.saturating_sub(rows / 2).min(self.count - rows);
        for i in first..first + rows {
            let slot = i % self.pool;
            let r = l.rect(4, i as i32 * LIST_ROW + 1, WIDE - 8, LIST_ROW - 2);
            self.menu_row(host, r, i, slot);
            self.rows[slot] = Some(r);
            self.shown[slot] = i;
        }
    }

    /// Fill row `r` of the list with tile `i`.
    pub(crate) fn menu_row<H: Host>(&self, host: &H, r: Obj, i: usize, slot: usize) {
        let Some(tile) = host.tile(i) else { return };
        self.tile_icon(host, r, &tile, slot, 24, 6, 1);
        r.label(pick(38, 44), pick(5, 7), WIDE - pick(68, 74), Font::Body, ink(), Align::Left, tr(tile.name())).ellipsis(17);
        row_opens(r, false);
    }

    /// Hold OK on a launcher tile.
    pub fn open_options<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        if self.screen != Screen::Menu || self.count == 0 {
            return;
        }
        self.menu_sel = self.sel;
        self.info_tile = host.tile(self.sel);
        self.show(ui, host, Screen::MenuOptions, 0);
    }

    pub fn set_usb_line(&mut self, line: &'static str) {
        self.usb_line = line;
    }

    pub(crate) fn usb_screen(&mut self, root: Obj) {
        title(root, "USB storage");
        let card = root.rect(8, pick(60, 40), WIDE - 16, fit(150, 150, 106)).fill_opa(card(), 140, 10);
        card.label(10, fit(16, 16, 4), WIDE - 36, Font::S16, ink(), Align::Center, tr("SD card"));
        card.label(10, fit(52, 52, 24), WIDE - 36, Font::S14, accent(), Align::Center, tr(self.usb_line)).ellipsis(40);
        card.label(10, fit(100, 100, 66), WIDE - 36, Font::S12, ink2(), Align::Center, tr("Plug in the USB cable."));
        card.label(10, fit(118, 118, 82), WIDE - 36, Font::S12, ink2(), Align::Center, tr("The phone leaves the card alone."));
        softkeys(root, "", "Stop");
    }

    /// Rows of the Audio test page: (name, largest value, value).
    #[cfg(feature = "dev")]
    pub fn set_tune_rows(&mut self, rows: &[(&'static str, u8, u8)]) {
        self.tune_len = rows.len().min(self.tune_rows.len());
        self.tune_rows[..self.tune_len].copy_from_slice(&rows[..self.tune_len]);
    }

    #[cfg(feature = "dev")]
    pub(crate) fn tune_screen(&mut self, root: Obj) {
        title(root, "Audio test");
        for i in 0..self.tune_len {
            let (name, max, v) = self.tune_rows[i];
            let y = 48 + i as i32 * 20;
            let on = i == self.sel;
            let r = root.rect(6, y, WIDE - 12, 19).fill_opa(sel(), if on { 255 } else { 0 }, 7);
            r.label(8, 2, WIDE - 130, Font::S12, ink(), Align::Left, tr(name));
            let mut t = crate::draw::Text::new();
            let _ = core::fmt::Write::write_fmt(&mut t, format_args!("< {v} / {max} >"));
            r.label(110, 2, WIDE - 130, Font::S12, if on { ink() } else { ink2() }, Align::Right, t.as_str());
        }
        softkeys(root, "Sweep", "Stop");
    }

    pub fn is_moving(&self) -> bool {
        self.moving
    }

    pub(crate) fn menu_options_screen(&mut self, root: Obj) {
        title(root, "Options");
        // what is in the firmware cannot go
        let all = if self.info_tile.as_ref().is_some_and(|t| t.kind() == Kind::Card) { &["Move", "Info", "Delete"][..] } else { &["Move", "Info"] };
        for (i, &t) in all.iter().enumerate() {
            self.rows[i] = Some(row(root, TOP + i as i32 * row_h(), None, tr(t)));
        }
        self.count = all.len();
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn app_info_screen(&mut self, root: Obj) {
        let (name, detail) = self.info_tile.as_ref().map_or(("", ""), |t| (t.name(), t.id()));
        let kind = match self.info_tile.as_ref().map(|t| t.kind()) {
            Some(Kind::Card) => "App on the SD card",
            Some(_) => "Built into the OS",
            None => "",
        };
        title(root, "Info");
        let card = root.rect(8, pick(60, 42), WIDE - 16, fit(130, 145, 104)).fill_opa(card(), 140, 10);
        card.label(10, fit(14, 14, 5), WIDE - 36, Font::S18, ink(), Align::Center, tr(name)).ellipsis(24);
        card.label(10, fit(48, 48, 31), WIDE - 36, Font::S12, ink2(), Align::Center, tr(kind));
        if !detail.is_empty() {
            card.label(10, fit(72, 72, 50), WIDE - 36, Font::S12, accent(), Align::Center, detail).ellipsis(30);
        }
        card.label(10, fit(104, 104, 78), WIDE - 36, Font::S12, ink2(), Align::Center, tr("Hold OK in the menu for options"));
        softkeys(root, "", "Back");
    }
}

/// The keys of the tiles of a page.
const KEYS: [&str; PAGE] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"];

/// The capital first letter of `name`.
fn first_letter<'b>(name: &str, buf: &'b mut [u8; 4]) -> &'b str {
    let c = name.chars().next().unwrap_or('?');
    c.to_uppercase().next().unwrap_or(c).encode_utf8(buf)
}
