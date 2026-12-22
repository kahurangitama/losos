//! The launcher: built-in entries and one tile per app, as a paged grid (3x3 or 4x4), a list or one large icon.
//! Also the options sheet opened by holding OK (Move, Info) and the info page.
use crate::draw::*;
use crate::{Host, Shell, BUILTIN, MAX_TILES};
use core::fmt::Write;
use sc_abi::key;
use sc_nui::{sym, Align, Font, Obj, Ui};

/// Hash of a tile's name; the launcher order is saved as a list of these.
pub(crate) fn tile_hash(name: &str) -> u16 {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    (h ^ (h >> 16)) as u16
}

/// Room for the icons on screen: 9 tiles of 64x64, 16 of 48x48, one of 128x128 or 36 list rows of 32x32 (every app of a
/// full card, 32 of them, and the four built-in entries), 3 bytes a pixel (RGB565 and alpha). The RAM is tight: this is
/// 108 KiB of it.
const ICON_POOL_BYTES: usize = 36 * 32 * 32 * 3;
static mut ICON_POOL: [u16; ICON_POOL_BYTES / 2] = [0; ICON_POOL_BYTES / 2];

/// A byte array that starts on a word boundary (the UI reads the pixels as 16-bit values).
#[repr(align(4))]
struct Aligned<const N: usize>([u8; N]);

/// The icons of the OS's own tiles, made by `tools/icons_to_bin.py` from the icon pack: `side * side` RGB565 pixels, then
/// `side * side` alpha bytes, like the icons of an app. Only 32, 48 and 64; 128 is made from the 64 at run time.
macro_rules! builtin_icons {
    ($($name:literal),*) => {
        [$({
            static S32: Aligned<{ 32 * 32 * 3 }> = Aligned(*include_bytes!(concat!("../assets/icons/", $name, "_32.bin")));
            static S48: Aligned<{ 48 * 48 * 3 }> = Aligned(*include_bytes!(concat!("../assets/icons/", $name, "_48.bin")));
            static S64: Aligned<{ 64 * 64 * 3 }> = Aligned(*include_bytes!(concat!("../assets/icons/", $name, "_64.bin")));
            [&S32.0 as &[u8], &S48.0 as &[u8], &S64.0 as &[u8]]
        }),*]
    };
}
/// In the order of `BUILTIN`; inside, the sides 32, 48, 64.
static BUILTIN_ICONS: [[&[u8]; 3]; 4] = builtin_icons!("phone", "contacts", "messages", "settings");

/// Double an icon (`side` -> `2 * side`) with a smooth filter. Colours are weighted by alpha so that the soft edge does
/// not pick up the colour of the transparent pixels around it.
fn upscale2(src: &[u8], side: usize, dst: &mut [u8]) {
    let (n, d) = (side * side, side * 2);
    let (rgb, alpha) = src.split_at(n * 2);
    // the two source rows or columns around a destination one, and the weight (in quarters) of the second
    let taps = |i: usize| if i % 2 == 0 { ((i / 2).saturating_sub(1), i / 2, 3) } else { (i / 2, (i / 2 + 1).min(side - 1), 1) };
    let (drgb, dalpha) = dst.split_at_mut(d * d * 2);
    for y in 0..d {
        let (y0, y1, wy) = taps(y);
        for x in 0..d {
            let (x0, x1, wx) = taps(x);
            let (mut sa, mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32, 0u32);
            for (sy, py) in [(y0, 4 - wy), (y1, wy)] {
                for (sx, px) in [(x0, 4 - wx), (x1, wx)] {
                    let i = sy * side + sx;
                    let w = (py * px) as u32;
                    let a = alpha[i] as u32;
                    let c = u16::from_le_bytes([rgb[i * 2], rgb[i * 2 + 1]]) as u32;
                    sa += w * a;
                    sr += w * a * (c >> 11);
                    sg += w * a * ((c >> 5) & 63);
                    sb += w * a * (c & 31);
                }
            }
            let o = y * d + x;
            dalpha[o] = (sa / 16) as u8;
            let c = if sa == 0 { 0 } else { ((sr / sa) << 11) | ((sg / sa) << 5) | (sb / sa) } as u16;
            drgb[o * 2..o * 2 + 2].copy_from_slice(&c.to_le_bytes());
        }
    }
}

/// The icon of `side` x `side` pixels of tile `id` (an app's own, or the OS's), as `icon_bytes(side)` bytes. For an app it
/// is read into slot `slot` of the pool; the UI draws straight from memory, so the pixels stay there until the screen is
/// built again. `None` for an app without icons (its tile is a letter). Nothing is ever clipped: the icon is the shape.
fn app_icon<H: Host>(host: &H, id: u8, slot: usize, side: usize) -> Option<&'static [u8]> {
    let n = side * side * 3;
    if (slot + 1) * n > ICON_POOL_BYTES {
        return None;
    }
    // SAFETY: single-threaded UI. Slots do not overlap, and the images of the previous screen are gone when one is built.
    let buf = unsafe { core::slice::from_raw_parts_mut((core::ptr::addr_of_mut!(ICON_POOL) as *mut u8).add(slot * n), n) };
    let Some(index) = (id as usize).checked_sub(BUILTIN.len()) else {
        let set = BUILTIN_ICONS.get(id as usize)?;
        return match side {
            32 => Some(set[0]),
            48 => Some(set[1]),
            64 => Some(set[2]),
            128 => {
                upscale2(set[2], 64, buf);
                Some(buf)
            }
            _ => None,
        };
    };
    if host.app_icon(index, side, buf) {
        Some(buf)
    } else {
        None
    }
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
    whole.then_some((w, h, buf))
}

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

impl Shell {
    /// Columns (= rows) of the grid layouts, 0 for the list and the large icon.
    pub(crate) fn grid_cols(&self) -> usize {
        match self.menu_layout {
            0 => 3,
            3 => 4,
            _ => 0,
        }
    }

    pub(crate) fn tile_name<'a, H: Host>(&self, host: &'a H, id: u8) -> &'a str {
        match BUILTIN.get(id as usize) {
            Some(n) => n,
            None => host.app_name(id as usize - BUILTIN.len()),
        }
    }

    /// Number of launcher tiles for this host.
    fn tile_total<H: Host>(host: &H) -> usize {
        BUILTIN.len() + host.app_count().min(MAX_TILES - BUILTIN.len())
    }

    /// Lay out the tiles: the saved order first, tiles that are not in it (new apps) after it in the default order.
    pub(crate) fn build_tiles<H: Host>(&mut self, host: &H) {
        let n = Self::tile_total(host);
        let mut rank = [usize::MAX; MAX_TILES];
        for id in 0..n {
            self.tiles[id] = id as u8;
            let h = tile_hash(self.tile_name(host, id as u8));
            rank[id] = self.saved_order[..self.saved_len].iter().position(|&x| x == h).unwrap_or(usize::MAX);
        }
        // stable insertion sort by saved position
        for i in 1..n {
            let t = self.tiles[i];
            let mut j = i;
            while j > 0 && rank[self.tiles[j - 1] as usize] > rank[t as usize] {
                self.tiles[j] = self.tiles[j - 1];
                j -= 1;
            }
            self.tiles[j] = t;
        }
        self.tile_count = n;
    }

    /// Make the current tile order the saved one.
    pub(crate) fn remember_order<H: Host>(&mut self, host: &H) {
        for i in 0..self.tile_count {
            self.saved_order[i] = tile_hash(self.tile_name(host, self.tiles[i]));
        }
        self.saved_len = self.tile_count;
    }

    /// The tile that is selected when the launcher opens: the centre one of the grid.
    pub(crate) fn menu_start<H: Host>(&self, host: &H) -> usize {
        let c = self.grid_cols();
        if c == 0 {
            return 0;
        }
        (((c - 1) / 2) * c + (c - 1) / 2).min(Self::tile_total(host) - 1)
    }

    /// Arrow keys in the launcher. Left/Right go one tile; Up/Down one row of the grid (wrapping to the same column).
    pub(crate) fn menu_move<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) {
        let n = self.tile_count;
        if n == 0 {
            return;
        }
        let (cols, sel) = (self.grid_cols(), self.sel);
        let prev = (sel + n - 1) % n;
        let next = (sel + 1) % n;
        let to = match (cols, k) {
            (_, key::LEFT) | (0, key::UP) => prev,
            (_, key::RIGHT) | (0, key::DOWN) => next,
            (c, key::UP) if sel >= c => sel - c,
            (c, key::UP) => sel + ((n - 1 - sel) / c) * c,
            (c, _) if sel + c < n => sel + c,
            (c, _) => sel % c,
        };
        let per = cols * cols;
        if cols == 0 && self.menu_layout == 2 || cols != 0 && to / per != sel / per {
            // another page, or the one-tile screen: draw again
            self.show(ui, host, crate::Screen::Menu, to);
        } else {
            self.select(host, to);
        }
    }

    /// Colours and picture of a tile. `None` for the picture means the first letter of the name.
    fn tile_look<H: Host>(&self, host: &H, id: u8) -> (u32, u32, Option<Icon>) {
        match BUILTIN.get(id as usize).copied() {
            Some("Phone") => (0x2fb457, 0x157a35, Some(Icon::Sym(sym::CALL))),
            Some("Contacts") => (0xd98a3d, 0xa65c1c, Some(Icon::People)),
            Some("Messages") => (0xf7a823, 0xd17d08, Some(Icon::Sym(sym::ENVELOPE))),
            Some(_) => (0x66717e, 0x3d4650, Some(Icon::Sym(sym::SETTINGS))),
            None => {
                let (t, b) = APP_COLORS[tile_hash(self.tile_name(host, id)) as usize % APP_COLORS.len()];
                (t, b, None)
            }
        }
    }

    /// Fill a tile with its picture, or the first letter of the app's name, centred in a square of side `size`.
    fn tile_art<H: Host>(&self, host: &H, t: Obj, id: u8, pic: Option<Icon>, size: i32, font: Font, font_px: i32) {
        match pic {
            Some(i) => icon(t, i, (size - 24) / 2, (size - 24) / 2, TEXT),
            None => {
                let mut b = [0u8; 4];
                let letter = first_letter(tr(self.tile_name(host, id)), &mut b);
                let (font, font_px) = if letter.is_ascii() { (font, font_px) } else { (Font::S18, 18) };
                t.label(0, (size - font_px) / 2 - 3, size, font, TEXT, Align::Center, letter);
            }
        }
    }

    /// Dots under the grid, one per page, the current one lit.
    fn page_dots(&self, root: Obj, pages: usize, page: usize) {
        let x0 = (240 - (pages as i32 * 12 - 6)) / 2;
        for p in 0..pages {
            let on = p == page;
            root.rect(x0 + p as i32 * 12, 281, 6, 6).fill_opa(if on { accent() } else { TEXT }, if on { 255 } else { 110 }, 3);
        }
    }

    /// The launcher screen: the wallpaper dimmed, with the tiles over it.
    pub(crate) fn menu<H: Host>(&mut self, root: Obj, host: &H) {
        self.build_tiles(host);
        self.sel = self.sel.min(self.tile_count - 1);
        root.image(240, 320, self.wallpaper);
        root.rect(0, 0, 240, 320).fill_opa(0x000000, 110, 0);
        match self.menu_layout {
            1 => self.menu_list(root, host),
            2 => self.menu_big(root, host),
            _ => self.menu_grid(root, host),
        }
    }

    /// Grid measurements: (cell, pitch x, pitch y, left, top, tile, tile corner radius). The selection box is the cell, so
    /// the tile has the same padding to the box on every side.
    fn grid_geom(&self) -> (i32, i32, i32, i32, i32, i32, i32) {
        if self.grid_cols() == 3 {
            (72, 76, 76, 8, 50, 64, 14)
        } else {
            (56, 58, 57, 5, 50, 48, 11)
        }
    }

    /// Top-left corner of the cell at position `k` of a page.
    fn grid_cell_xy(&self, k: usize) -> (i32, i32) {
        let (_, px, py, x0, y0, _, _) = self.grid_geom();
        let cols = self.grid_cols();
        (x0 + (k % cols) as i32 * px, y0 + (k / cols) as i32 * py)
    }

    /// Glide the selection box from tile `old` to tile `new` (both on the page shown).
    pub(crate) fn move_box(&mut self, old: usize, new: usize) {
        let Some(b) = self.menu_box else { return };
        if self.grid_cols() == 0 {
            // list: the box is a child of the scrolling list, one row high
            b.set_pos(2, new as i32 * self.row_h);
            if self.animate && old != new {
                b.slide_from(0, (old as i32 - new as i32) * self.row_h, 140);
            }
            return;
        }
        let per = self.grid_cols() * self.grid_cols();
        let ((ox, oy), (nx, ny)) = (self.grid_cell_xy(old % per), self.grid_cell_xy(new % per));
        b.set_pos(nx, ny);
        if self.animate && old != new {
            b.slide_from(ox - nx, oy - ny, 140);
        }
    }

    fn menu_grid<H: Host>(&mut self, root: Obj, host: &H) {
        let cols = self.grid_cols();
        let per = cols * cols;
        let (cell, _, _, _, _, tile, radius) = self.grid_geom();
        let page = self.sel / per;
        self.menu_title = Some(title(root, self.tile_name(host, self.tiles[self.sel])));
        // the selection box is drawn first, so the tiles are over it
        let inset = (cell - tile) / 2;
        let (bx, by) = self.grid_cell_xy(self.sel % per);
        self.menu_box = Some(root.rect(bx, by, cell, cell).fill_opa(sel(), 70, radius + inset).border(accent(), 2));
        for k in 0..per {
            let i = page * per + k;
            if i >= self.tile_count {
                break;
            }
            let id = self.tiles[i];
            let (x, y) = self.grid_cell_xy(k);
            let (top, bottom, pic) = self.tile_look(host, id);
            match app_icon(host, id, k, tile as usize) {
                Some(px) => {
                    root.icon_image(tile as u16, tile as u16, px).set_pos(x + inset, y + inset);
                }
                None => {
                    let t = root.rect(x + inset, y + inset, tile, tile).fill(top, radius).gradient(bottom);
                    self.tile_art(host, t, id, pic, tile, Font::S28, 28);
                }
            }
        }
        let pages = self.tile_count.div_ceil(per);
        if pages > 1 {
            self.page_dots(root, pages, page);
        }
        self.count = self.tile_count;
        softkeys(root, "Select", "Back");
    }

    /// The launcher as a list: a small coloured tile and the name on each row.
    fn menu_list<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Menu");
        let l = self.make_list(root, 54, 234, 40);
        // the highlight is drawn first, so the rows are over it
        self.menu_box = Some(l.rect(2, self.sel as i32 * 40, 219, 40).fill_opa(sel(), 70, 11).border(accent(), 2));
        for i in 0..self.tile_count {
            let id = self.tiles[i];
            let (top, bottom, pic) = self.tile_look(host, id);
            let r = l.rect(2, i as i32 * 40, 219, 40);
            match app_icon(host, id, i, 32) {
                Some(px) => {
                    r.icon_image(32, 32, px).set_pos(4, 4);
                }
                None => {
                    let t = r.rect(4, 4, 32, 32).fill(top, 7).gradient(bottom);
                    self.tile_art(host, t, id, pic, 32, Font::S18, 18);
                }
            }
            r.label(46, 12, 144, Font::S14, TEXT, Align::Left, tr(self.tile_name(host, id))).ellipsis(18);
            r.label(195, 13, 18, Font::S12, TEXT, Align::Right, sym::RIGHT);
            self.rows[i] = Some(r);
        }
        self.count = self.tile_count;
        softkeys(root, "Select", "Back");
    }

    /// One big tile per screen; the arrow keys page through the entries.
    fn menu_big<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Menu");
        let id = self.tiles[self.sel];
        let (top, bottom, pic) = self.tile_look(host, id);
        match app_icon(host, id, 0, 128) {
            Some(px) => {
                root.icon_image(128, 128, px).set_pos(56, 70);
            }
            None => {
                let tile = root.rect(56, 70, 128, 128).fill(top, 28).gradient(bottom);
                match pic {
                    Some(Icon::Sym(s)) => {
                        tile.label(0, 36, 128, Font::S48, TEXT, Align::Center, s);
                    }
                    Some(other) => icon(tile, other, 52, 52, TEXT),
                    None => {
                        let mut b = [0u8; 4];
                        let letter = first_letter(tr(self.tile_name(host, id)), &mut b);
                        let (font, y) = if letter.is_ascii() { (Font::S48, 36) } else { (Font::S18, 52) };
                        tile.label(0, y, 128, font, TEXT, Align::Center, letter);
                    }
                }
            }
        }
        let name = tr(self.tile_name(host, id));
        root.label(0, 218, 240, big_font(name), TEXT, Align::Center, name).ellipsis(34);
        if self.tile_count <= 12 {
            let x0 = (240 - (self.tile_count as i32 * 12 - 4)) / 2;
            for i in 0..self.tile_count {
                root.rect(x0 + i as i32 * 12, 262, 8, 8).fill(if i == self.sel { accent() } else { line() }, 4);
            }
        } else {
            let mut t = Text::new();
            let _ = write!(t, "{} / {}", self.sel + 1, self.tile_count);
            root.label(0, 260, 240, Font::S14, SUB, Align::Center, t.as_str());
        }
        self.count = self.tile_count;
        softkeys(root, "Select", "Back");
    }

    /// Hold OK on a launcher tile.
    pub fn open_options<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        if self.screen != crate::Screen::Menu || self.tile_count == 0 {
            return;
        }
        self.menu_sel = self.sel;
        let id = self.tiles[self.sel] as usize;
        if id < BUILTIN.len() {
            self.info_entry = Some(id);
            self.info_app = None;
        } else {
            self.info_app = Some(id - BUILTIN.len());
            self.info_entry = None;
        }
        self.show(ui, host, crate::Screen::MenuOptions, 0);
    }

    pub fn set_usb_line(&mut self, line: &'static str) {
        self.usb_line = line;
    }

    pub(crate) fn usb_screen(&mut self, root: Obj) {
        title(root, "USB storage");
        let card = root.rect(8, 60, 224, 150).fill_opa(card(), 140, 10);
        card.label(10, 16, 204, Font::S16, TEXT, Align::Center, tr("SD card"));
        card.label(10, 52, 204, Font::S14, accent(), Align::Center, tr(self.usb_line)).ellipsis(40);
        card.label(10, 100, 204, Font::S12, SUB, Align::Center, tr("Plug in the USB cable."));
        card.label(10, 118, 204, Font::S12, SUB, Align::Center, tr("The phone leaves the card alone."));
        softkeys(root, "", "Stop");
    }

    /// Rows of the Audio test page: (name, largest value, value).
    pub fn set_tune_rows(&mut self, rows: &[(&'static str, u8, u8)]) {
        self.tune_len = rows.len().min(self.tune_rows.len());
        self.tune_rows[..self.tune_len].copy_from_slice(&rows[..self.tune_len]);
    }

    pub(crate) fn tune_screen(&mut self, root: Obj) {
        title(root, "Audio test");
        for i in 0..self.tune_len {
            let (name, max, v) = self.tune_rows[i];
            let y = 48 + i as i32 * 20;
            let on = i == self.sel;
            let r = root.rect(6, y, 228, 19).fill_opa(sel(), if on { 255 } else { 0 }, 7);
            r.label(8, 2, 110, Font::S12, TEXT, Align::Left, tr(name));
            let mut t = crate::draw::Text::new();
            let _ = core::fmt::Write::write_fmt(&mut t, format_args!("< {v} / {max} >"));
            r.label(110, 2, 110, Font::S12, if on { TEXT } else { SUB }, Align::Right, t.as_str());
        }
        softkeys(root, "Sweep", "Stop");
    }

    pub fn is_moving(&self) -> bool {
        self.moving
    }

    pub(crate) fn menu_options_screen(&mut self, root: Obj) {
        title(root, "Options");
        for (i, t) in ["Move", "Info"].into_iter().enumerate() {
            let r = root.rect(8, 54 + i as i32 * 39, 224, 36);
            r.label(14, 10, 190, Font::S14, TEXT, Align::Left, tr(t));
            self.rows[i] = Some(r);
        }
        self.count = 2;
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn app_info_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let (name, kind, detail) = match (self.info_entry, self.info_app) {
            (_, Some(i)) => (host.app_name(i), "App on the SD card", host.app_id(i)),
            (Some(e), _) => (BUILTIN[e], "Built into the OS", ""),
            _ => ("", "", ""),
        };
        title(root, "Info");
        let card = root.rect(8, 60, 224, 130).fill_opa(card(), 140, 10);
        card.label(10, 14, 204, Font::S18, TEXT, Align::Center, tr(name)).ellipsis(24);
        card.label(10, 48, 204, Font::S12, SUB, Align::Center, tr(kind));
        if !detail.is_empty() {
            card.label(10, 72, 204, Font::S12, accent(), Align::Center, detail).ellipsis(30);
        }
        card.label(10, 104, 204, Font::S12, SUB, Align::Center, tr("Hold OK in the menu for options"));
        softkeys(root, "", "Back");
    }
}

/// The capital first letter of `name`.
fn first_letter<'b>(name: &str, buf: &'b mut [u8; 4]) -> &'b str {
    let c = name.chars().next().unwrap_or('?');
    c.to_uppercase().next().unwrap_or(c).encode_utf8(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscale_keeps_colour_and_shape() {
        // 4x4 icon: a solid red 2x2 block in the middle, transparent around it (colour under alpha 0 is junk)
        let side = 4;
        let mut src = [0u8; 4 * 4 * 3];
        for i in 0..side * side {
            let (x, y) = (i % side, i / side);
            let inside = (1..3).contains(&x) && (1..3).contains(&y);
            let c: u16 = if inside { 0xF800 } else { 0x07E0 };
            src[i * 2..i * 2 + 2].copy_from_slice(&c.to_le_bytes());
            src[side * side * 2 + i] = if inside { 255 } else { 0 };
        }
        let mut dst = [0u8; 8 * 8 * 3];
        upscale2(&src, side, &mut dst);
        let (rgb, a) = dst.split_at(8 * 8 * 2);
        let at = |x: usize, y: usize| (u16::from_le_bytes([rgb[(y * 8 + x) * 2], rgb[(y * 8 + x) * 2 + 1]]), a[y * 8 + x]);
        // the middle of the block is still solid red; the corner is still empty
        assert_eq!(at(3, 3), (0xF800, 255));
        assert_eq!(at(4, 4), (0xF800, 255));
        assert_eq!(at(0, 0).1, 0);
        // the edge is soft and its colour is red, not the green that lies under the transparent pixels
        let (c, alpha) = at(2, 4);
        assert!(alpha > 0 && alpha < 255, "alpha {alpha}");
        assert_eq!(c, 0xF800);
    }
}
