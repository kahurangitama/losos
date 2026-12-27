//! The tiles of the menu: the entries of the shell, the apps inside the firmware and the apps on the SD card.
//!
//! There may be any number of apps, so the list itself is a file on the card (`INDEX`) in the order of the menu, and memory
//! holds three pages of it: the one shown and its neighbours. The index is a cache. It is made again whenever the
//! files in `APPS_DIR` are no longer the ones it was made from, and then only new and changed packages are read. After the tiles it lists the extensions, which lie in the same folder,
//! so that nobody has to open every package to find them.
#![no_std]

use sc_abi::{crc32, find_resource, icon_bytes, meta_size, Header, Meta, Version, HEADER_SIZE, ICON_RES_BASE, ICON_SIDES, META_MAX, STR_MAX};
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::{LoadError, Package, System};

pub const APPS_DIR: &str = sc_hal::card::APPS;
pub const APP_EXT: &str = ".cvr";
pub const INDEX: &str = "/.losos/cache/MENU.IDX";
const MAX_FILE: usize = 32;
pub const PATH_CAP: usize = APPS_DIR.len() + 1 + MAX_FILE;
/// Tiles on a page of the menu.
pub const PAGE: usize = 12;
const PAGES: usize = 3;

const TILE: usize = 160;
const HEAD: usize = 32;
const MAGIC: u32 = u32::from_le_bytes(*b"MIX1");
/// The part of the scratch memory used to make the index: the shell draws in the rest.
const SCRATCH: usize = 512 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    /// An entry of the shell.
    System = 0,
    /// An app inside the firmware.
    Bundled = 1,
    /// An app on the card.
    Card = 2,
    /// An extension on the card: known, but no tile.
    Extension = 3,
}

/// One tile of the menu, just as it lies in the index.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Tile([u8; TILE]);

// Places in a record. A text is followed by its length.
const NAME: usize = 0;
const ID: usize = 48;
const FILE: usize = 96;
const KIND: usize = 129;
/// Which entry of the shell or bundled app it is.
const NUMBER: usize = 130;
/// Only while the index is made.
const STATE: usize = 131;
const ICONS: usize = 132;
const PERMISSIONS: usize = 140;
const VERSION: usize = 144;
const SIZE: usize = 148;
const MARK: usize = 152;
const CRC: usize = 156;

/// `STATE`: the tile stays.
const SEEN: u8 = 1;
/// `STATE`: the package is still to be read.
const UNREAD: u8 = 2;

impl Tile {
    const EMPTY: Self = Self([0; TILE]);

    fn text(&self, at: usize, cap: usize) -> &str {
        let n = (self.0[at + cap] as usize).min(cap);
        core::str::from_utf8(&self.0[at..at + n]).unwrap_or("?")
    }
    fn set_text(&mut self, at: usize, cap: usize, s: &str) {
        self.0[at..at + s.len()].copy_from_slice(s.as_bytes());
        self.0[at + cap] = s.len() as u8;
    }
    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }
    fn set_word(&mut self, at: usize, v: u32) {
        self.0[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn name(&self) -> &str {
        self.text(NAME, STR_MAX)
    }
    /// Unique application id (reverse-DNS style); empty for an entry of the shell.
    pub fn id(&self) -> &str {
        self.text(ID, STR_MAX)
    }
    fn file(&self) -> &str {
        self.text(FILE, MAX_FILE)
    }
    pub fn kind(&self) -> Kind {
        match self.0[KIND] {
            0 => Kind::System,
            1 => Kind::Bundled,
            2 => Kind::Card,
            _ => Kind::Extension,
        }
    }
    /// Which entry of the shell it is.
    pub fn system(&self) -> Option<usize> {
        (self.kind() == Kind::System).then_some(self.0[NUMBER] as usize)
    }
    /// `perm::*` bits the app asks for.
    pub fn permissions(&self) -> u32 {
        self.word(PERMISSIONS)
    }
    /// 0 if the package does not say.
    pub fn version(&self) -> Version {
        Version(self.word(VERSION))
    }
    /// Path of the package on the card.
    pub fn path<'a>(&self, out: &'a mut [u8; PATH_CAP]) -> Option<&'a str> {
        if self.kind() != Kind::Card {
            return None;
        }
        let (d, f) = (APPS_DIR.len(), self.file().as_bytes());
        out[..d].copy_from_slice(APPS_DIR.as_bytes());
        out[d] = b'/';
        out[d + 1..d + 1 + f.len()].copy_from_slice(f);
        core::str::from_utf8(&out[..d + 1 + f.len()]).ok()
    }

    fn seal(&mut self) {
        self.0[STATE] = 0;
        self.set_word(CRC, crc32(0, &self.0[..CRC]));
    }
    fn whole(&self) -> bool {
        self.word(CRC) == crc32(0, &self.0[..CRC]) && self.0[KIND] <= Kind::Extension as u8
    }
    fn is(&self, state: u8) -> bool {
        self.0[STATE] & state != 0
    }
}

/// Read and fully validate the header, metadata and icons of one package. `failed` is set if the card could not be read.
fn read_info<S: Storage>(st: &mut S, app: Package, size: u32, failed: &mut bool) -> Option<Tile> {
    let mut fill = |o: u32, b: &mut [u8]| {
        let r = app.read(st, o, b);
        *failed |= r.is_err();
        r == Ok(b.len())
    };
    let mut hb = [0u8; HEADER_SIZE];
    if !fill(0, &mut hb) {
        return None;
    }
    let hdr = Header::parse(&hb, size).ok()?;
    let mut mb = [0u8; 2];
    if !fill(HEADER_SIZE as u32, &mut mb) {
        return None;
    }
    let msize = meta_size(mb).ok()?;
    let mut meta = [0u8; META_MAX];
    let meta = &mut meta[..msize as usize];
    if !fill(HEADER_SIZE as u32, meta) {
        return None;
    }
    let m = Meta::parse(meta).ok()?;
    if m.kind.is_extension() {
        // nothing to start; `sc_kernel::ext` reads it
        let mut t = Tile::EMPTY;
        t.0[KIND] = Kind::Extension as u8;
        t.set_word(SIZE, size);
        return Some(t);
    }
    if hdr.is_data() {
        return None;
    }
    let lay = hdr.layout(msize, &mut fill).ok()?;
    let mut t = Tile::EMPTY;
    t.set_text(NAME, STR_MAX, m.name);
    t.set_text(ID, STR_MAX, m.id);
    t.set_word(PERMISSIONS, m.permissions);
    t.set_word(VERSION, m.version.0);
    t.set_word(SIZE, size);
    if hdr.has_resources() {
        let section = lay.res_off;
        let mut icons = [0u32; ICON_SIDES.len()];
        for (i, side) in ICON_SIDES.into_iter().enumerate() {
            let found = find_resource(hdr.content_end() - section, ICON_RES_BASE + i as u16, |o, b| fill(section + o, b)).ok()?;
            if let Some((off, size)) = found {
                if size as usize != icon_bytes(side) {
                    return None;
                }
                icons[i] = section + off;
            }
        }
        // An app ships every size or none: a half set would make tiles look different from layout to layout.
        if icons.iter().all(|&o| o != 0) {
            icons.iter().enumerate().for_each(|(i, &o)| t.set_word(ICONS + i * 4, o));
        }
    }
    Some(t)
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanReport {
    /// Apps in the menu.
    pub registered: usize,
    /// Unreadable or incompatible packages and those hidden by a newer one; 0 if the index was still good.
    pub rejected: usize,
    /// Files with names too long, and apps there was no room for.
    pub dropped: usize,
}

/// The tiles while the index is made.
struct Draft<'a> {
    all: &'a mut [Tile],
    len: usize,
    dropped: usize,
}

impl Draft<'_> {
    fn tiles(&mut self) -> &mut [Tile] {
        &mut self.all[..self.len]
    }
    fn add(&mut self, t: Tile) {
        match self.all.get_mut(self.len) {
            Some(place) => {
                *place = t;
                self.len += 1;
            }
            None => self.dropped += 1,
        }
    }
    /// Put `t` where the menu already has it, by `same`, or at the end.
    fn keep(&mut self, mut t: Tile, same: impl Fn(&Tile) -> bool) {
        t.0[STATE] = SEEN;
        match self.tiles().iter_mut().find(|o| same(o)) {
            Some(old) => *old = t,
            None => self.add(t),
        }
    }
}

struct Page {
    /// `usize::MAX`: nothing.
    number: usize,
    tiles: [Tile; PAGE],
}

pub struct AppManager {
    builtins: &'static [&'static str],
    bundled: &'static [&'static [u8]],
    count: usize,
    /// Extensions behind the tiles in the index.
    extensions: usize,
    /// The index on the card is good. Otherwise the pages in memory are all there is.
    filed: bool,
    sum: u32,
    stamp: u32,
    pages: [Page; PAGES],
}

impl AppManager {
    /// `builtins`: names of the entries of the shell. `bundled`: packages inside the firmware.
    pub const fn new(builtins: &'static [&'static str], bundled: &'static [&'static [u8]]) -> Self {
        const NONE: Page = Page { number: usize::MAX, tiles: [Tile::EMPTY; PAGE] };
        Self { builtins, bundled, count: 0, extensions: 0, filed: false, sum: 0, stamp: 0, pages: [NONE; PAGES] }
    }

    /// Number of tiles, the entries of the shell among them.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Changes with the firmware: the entries of the shell and the bundled apps.
    fn base(&self) -> u32 {
        let c = self.builtins.iter().fold(0, |c, n| crc32(crc32(c, n.as_bytes()), &[0]));
        self.bundled.iter().fold(c, |c, p| crc32(c, p))
    }

    fn head(&self) -> [u8; HEAD] {
        let mut h = [0; HEAD];
        for (i, v) in [MAGIC, TILE as u32, self.count as u32, self.stamp, self.base(), self.sum, self.extensions as u32].into_iter().enumerate() {
            h[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        let c = crc32(0, &h[..HEAD - 4]);
        h[HEAD - 4..].copy_from_slice(&c.to_le_bytes());
        h
    }

    /// Bring the tiles up to date with the files in `APPS_DIR`. `scratch` is overwritten. Tiles that were in the menu keep their
    /// places; new ones follow, ordered by `rank` of their name and then by the name.
    pub fn scan<S: Storage>(&mut self, st: &mut S, scratch: &mut [u32], rank: &dyn Fn(&str) -> usize) -> ScanReport {
        self.pages.iter_mut().for_each(|p| p.number = usize::MAX);
        // independent of the order, which a file system may change
        let mut stamp = 0u32;
        let listed = st.list_marked(APPS_DIR, &mut |name, size, mark| {
            if ends_with_ci(name, APP_EXT) {
                let c = crc32(0, name.as_bytes());
                stamp = stamp.wrapping_add(crc32(crc32(c, &size.to_le_bytes()), &mark.to_le_bytes()));
            }
        });
        let listed = listed.is_ok();
        self.stamp = stamp;
        if let Some(registered) = listed.then(|| self.reuse(st)).flatten() {
            return ScanReport { registered, ..Default::default() };
        }
        self.rebuild(st, scratch, rank, listed)
    }

    /// Take the index as it is, if it was made from these files and is whole. Returns the number of apps.
    fn reuse<S: Storage>(&mut self, st: &mut S) -> Option<usize> {
        let mut h = [0u8; HEAD];
        if st.read(INDEX, 0, &mut h) != Ok(HEAD) {
            return None;
        }
        let word = |i: usize| u32::from_le_bytes(h[i * 4..i * 4 + 4].try_into().unwrap());
        (self.count, self.sum, self.extensions) = (word(2) as usize, word(5), word(6) as usize);
        if h != self.head() {
            return None;
        }
        self.filed = true;
        let tiles = self.count;
        self.count += self.extensions; // to look at all of them
        let (mut n, mut apps, mut sum) = (0, 0, 0u32);
        self.each(st, &mut |_, t| {
            n += 1;
            apps += matches!(t.kind(), Kind::Bundled | Kind::Card) as usize;
            sum = sum.wrapping_add(t.word(CRC));
            false
        });
        // the sum also finds a swap of two tiles that was broken off
        self.filed = n == self.count && sum == self.sum;
        self.count = tiles;
        self.filed.then_some(apps)
    }

    fn rebuild<S: Storage>(&mut self, st: &mut S, scratch: &mut [u32], rank: &dyn Fn(&str) -> usize, mut listed: bool) -> ScanReport {
        let room = (scratch.len() * 4).min(SCRATCH) / TILE;
        // SAFETY: a tile is plain bytes, without alignment, and `room` of them lie inside `scratch`.
        let all = unsafe { core::slice::from_raw_parts_mut(scratch.as_mut_ptr() as *mut Tile, room) };
        let mut d = Draft { all, len: 0, dropped: 0 };
        let (mut rejected, mut failed) = (0, false);

        // 1. What the menu had, in its order.
        let mut h = [0u8; 8];
        if st.read(INDEX, 0, &mut h) == Ok(8) && h[..4] == MAGIC.to_le_bytes() && h[4..] == (TILE as u32).to_le_bytes() {
            let mut t = Tile::EMPTY;
            let mut at = HEAD as u32;
            while d.len < room && st.read(INDEX, at, &mut t.0) == Ok(TILE) {
                if t.whole() {
                    d.add(t);
                }
                at += TILE as u32;
            }
        }
        let old = d.len;

        // 2. What the firmware brings.
        for (i, name) in self.builtins.iter().enumerate() {
            let mut t = Tile::EMPTY;
            t.set_text(NAME, STR_MAX, name);
            t.0[NUMBER] = i as u8;
            d.keep(t, |o| o.kind() == Kind::System && o.name() == *name);
        }
        for (i, &bytes) in self.bundled.iter().enumerate() {
            let Some(mut t) = read_info(st, Package::Rom(bytes), bytes.len() as u32, &mut failed).filter(|t| t.kind() != Kind::Extension) else {
                rejected += 1;
                continue;
            };
            (t.0[KIND], t.0[NUMBER]) = (Kind::Bundled as u8, i as u8);
            d.keep(t, |o| o.kind() == Kind::Bundled && o.id() == t.id());
        }

        // 3. The files. A listing callback can't re-enter storage, so new ones are only noted.
        listed &= st.list_marked(APPS_DIR, &mut |name, size, mark| {
            if !ends_with_ci(name, APP_EXT) {
                return;
            }
            if name.len() > MAX_FILE {
                d.dropped += 1;
                return;
            }
            if let Some(o) = d.tiles().iter_mut().find(|o| matches!(o.kind(), Kind::Card | Kind::Extension) && o.file() == name) {
                let same = o.word(SIZE) == size && o.word(MARK) == mark;
                o.set_word(SIZE, size);
                o.set_word(MARK, mark);
                o.0[STATE] = if same { SEEN } else { SEEN | UNREAD };
                return;
            }
            let mut t = Tile::EMPTY;
            t.set_text(FILE, MAX_FILE, name);
            t.set_word(SIZE, size);
            t.set_word(MARK, mark);
            (t.0[KIND], t.0[STATE]) = (Kind::Card as u8, SEEN | UNREAD);
            d.add(t);
        }).is_ok();
        for t in d.tiles().iter_mut().filter(|t| t.is(UNREAD)) {
            let mut pb = [0u8; PATH_CAP];
            t.0[KIND] = Kind::Card as u8;
            let info = t.path(&mut pb).and_then(|p| read_info(st, Package::File(p), t.word(SIZE), &mut failed));
            let Some(mut new) = info else {
                t.0[STATE] = 0;
                t.0[ID + STR_MAX] = 0; // whatever it was, its place is not to be inherited by itself
                rejected += 1;
                continue;
            };
            new.set_text(FILE, MAX_FILE, t.file());
            new.set_word(MARK, t.word(MARK));
            new.0[KIND] = if new.kind() == Kind::Extension { Kind::Extension } else { Kind::Card } as u8;
            new.0[STATE] = SEEN;
            *t = new;
        }

        // 4. One tile for each app: of the packages with one id the newest, then the one in the firmware, then the first by
        // file name. It takes the best place any of them had.
        let better = |a: &Tile, b: &Tile| {
            let key = |t: &Tile| (!t.is(SEEN), core::cmp::Reverse(t.version().0), t.kind() as u8);
            key(a).cmp(&key(b)).then_with(|| a.file().cmp(b.file())).is_lt()
        };
        let n = d.len;
        let mut dropped = d.dropped;
        let tiles = d.tiles();
        for i in 0..n {
            if tiles[i].id().is_empty() {
                continue;
            }
            for j in i + 1..n {
                if tiles[j].id() != tiles[i].id() {
                    continue;
                }
                if tiles[i].is(SEEN) && tiles[j].is(SEEN) {
                    rejected += 1;
                }
                if better(&tiles[j], &tiles[i]) {
                    tiles[i] = tiles[j];
                }
                tiles[j].0[STATE] = 0;
                tiles[j].0[ID + STR_MAX] = 0;
            }
        }

        // 5. Close the gaps, put the new ones in order and the extensions behind them.
        let (mut len, mut menu, mut kept) = (0, 0, 0);
        for i in 0..n {
            if tiles[i].is(SEEN) {
                tiles[len] = tiles[i];
                if tiles[len].kind() != Kind::Extension {
                    tiles[menu..=len].rotate_right(1);
                    menu += 1;
                    kept += (i < old) as usize;
                }
                len += 1;
            }
        }
        tiles[kept..menu].sort_unstable_by(|a, b| rank(a.name()).cmp(&rank(b.name())).then_with(|| a.name().cmp(b.name())).then_with(|| a.id().cmp(b.id())));
        self.sum = 0;
        for t in &mut tiles[..len] {
            t.seal();
            self.sum = self.sum.wrapping_add(t.word(CRC));
        }
        let tiles = &mut tiles[..len];

        (self.count, self.extensions) = (menu, len - menu);
        // SAFETY: as above.
        let bytes = unsafe { core::slice::from_raw_parts(tiles.as_ptr() as *const u8, len * TILE) };
        if failed {
            self.stamp = !self.stamp; // try again next time
        }
        // without a listing the index on the card may be better than this one
        self.filed = listed && st.write_file_parts(INDEX, &self.head(), bytes).is_ok();
        let tiles = &mut tiles[..menu];
        if !self.filed {
            self.extensions = 0;
            // as many apps as there is room for beside what the firmware brings
            let mut room = (PAGES * PAGE).saturating_sub(tiles.iter().filter(|t| t.kind() != Kind::Card).count());
            self.count = 0;
            for i in 0..menu {
                if tiles[i].kind() == Kind::Card {
                    if room == 0 {
                        dropped += 1;
                        continue;
                    }
                    room -= 1;
                }
                tiles[self.count] = tiles[i];
                self.count += 1;
            }
        }
        for (number, (page, from)) in self.pages.iter_mut().zip(tiles[..self.count].chunks(PAGE)).enumerate() {
            page.number = number;
            page.tiles[..from.len()].copy_from_slice(from);
        }
        let registered = tiles[..self.count].iter().filter(|t| t.kind() != Kind::System).count();
        ScanReport { registered, rejected, dropped }
    }

    /// Call `f(file name, size)` for the extensions among the packages. False if there is no index to tell.
    pub fn extensions<S: Storage>(&self, st: &mut S, f: &mut dyn FnMut(&str, u32)) -> bool {
        let mut t = [Tile::EMPTY];
        self.filed && (self.count..self.count + self.extensions).all(|i| {
            let ok = load(st, i, &mut t);
            if ok {
                f(t[0].file(), t[0].word(SIZE));
            }
            ok
        })
    }

    /// Forget the order of the menu; the next `scan` makes it anew.
    pub fn forget<S: Storage>(&mut self, st: &mut S) {
        let _ = st.remove(INDEX);
    }

    fn in_memory(&self, i: usize) -> Option<&Tile> {
        self.pages.iter().find(|p| p.number == i / PAGE).map(|p| &p.tiles[i % PAGE])
    }

    /// Tile `i` of the menu: from memory if its page is there, otherwise from the card. `None` if that fails.
    pub fn get<S: Storage>(&self, st: &mut S, i: usize) -> Option<Tile> {
        if i >= self.count {
            return None;
        }
        if let Some(t) = self.in_memory(i) {
            return Some(*t);
        }
        let mut t = [Tile::EMPTY];
        (self.filed && load(st, i, &mut t)).then_some(t[0])
    }

    /// Call `f(place, tile)` for the tiles in the order of the menu until it returns true. Reads the whole index: not
    /// for something done for each row of a list.
    pub fn each<S: Storage>(&self, st: &mut S, f: &mut dyn FnMut(usize, &Tile) -> bool) {
        let mut some = [Tile::EMPTY; 8];
        let mut i = 0;
        while i < self.count {
            let n = some.len().min(self.count - i);
            if self.filed {
                if !load(st, i, &mut some[..n]) {
                    return;
                }
            } else {
                (0..n).for_each(|k| some[k] = self.in_memory(i + k).copied().unwrap_or(Tile::EMPTY));
            }
            if some[..n].iter().enumerate().any(|(k, t)| f(i + k, t)) {
                return;
            }
            i += n;
        }
    }

    /// The app with this id and its place in the menu.
    pub fn find<S: Storage>(&self, st: &mut S, id: &str) -> Option<(usize, Tile)> {
        let mut found = None;
        self.each(st, &mut |i, t| {
            if t.kind() != Kind::System && t.id() == id {
                found = Some((i, *t));
            }
            found.is_some()
        });
        found
    }

    /// Get the page of tile `i` and the pages beside it into memory, at most one with each call. False when all are there.
    pub fn preload<S: Storage>(&mut self, st: &mut S, i: usize) -> bool {
        if !self.filed || self.count == 0 {
            return false;
        }
        let total = self.count.div_ceil(PAGE);
        let p = (i / PAGE).min(total - 1);
        let want = [p, (p + 1) % total, (p + total - 1) % total];
        let Some(&number) = want.iter().find(|w| self.pages.iter().all(|p| p.number != **w)) else { return false };
        let Some(page) = self.pages.iter_mut().find(|p| !want.contains(&p.number)) else { return false };
        let n = (self.count - number * PAGE).min(PAGE);
        page.number = if load(st, number * PAGE, &mut page.tiles[..n]) { number } else { usize::MAX };
        page.number == number
    }

    /// Let two tiles change places.
    pub fn swap<S: Storage>(&mut self, st: &mut S, a: usize, b: usize) -> bool {
        let (Some(ta), Some(tb)) = (self.get(st, a), self.get(st, b)) else { return false };
        for (i, t) in [(a, tb), (b, ta)] {
            if self.filed && st.patch(INDEX, place(i), &t.0).is_err() {
                return false; // the sum tells the next scan if only one was written
            }
            if let Some(p) = self.pages.iter_mut().find(|p| p.number == i / PAGE) {
                p.tiles[i % PAGE] = t;
            }
        }
        true
    }

    fn package<'a>(&self, t: &Tile, pb: &'a mut [u8; PATH_CAP]) -> Option<Package<'a>> {
        match t.kind() {
            Kind::System | Kind::Extension => None,
            Kind::Bundled => self.bundled.get(t.0[NUMBER] as usize).map(|b| Package::Rom(b)),
            Kind::Card => t.path(pb).map(|p| Package::File(p)),
        }
    }

    /// Read the icon of `tile` whose side is `side` (one of `ICON_SIDES`) into `buf`, which must be exactly
    /// `icon_bytes(side)` long. Returns false if the app ships no icons or the read fails.
    pub fn read_icon<S: Storage>(&self, st: &mut S, tile: &Tile, side: usize, buf: &mut [u8]) -> bool {
        let Some(i) = ICON_SIDES.iter().position(|&s| s == side) else { return false };
        let at = tile.word(ICONS + i * 4);
        if at == 0 || buf.len() != icon_bytes(side) {
            return false;
        }
        self.package(tile, &mut [0; PATH_CAP]).is_some_and(|p| p.fill(st, at, buf))
    }

    pub fn launch<D: Display, K: Keypad, S: Storage, P: Platform>(&self, sys: &mut System<D, K, S, P>, tile: &Tile) -> Result<i32, LoadError> {
        self.launch_with(sys, tile, "")
    }

    /// Launch with an intent URI delivered to the app's entry point.
    pub fn launch_with<D: Display, K: Keypad, S: Storage, P: Platform>(
        &self,
        sys: &mut System<D, K, S, P>,
        tile: &Tile,
        uri: &str,
    ) -> Result<i32, LoadError> {
        let mut pb = [0u8; PATH_CAP];
        sys.run_app(self.package(tile, &mut pb).ok_or(LoadError::Io)?, uri)
    }
}

/// Where tile `i` lies in the index.
fn place(i: usize) -> u32 {
    (HEAD + i * TILE) as u32
}

/// Read the tiles from `i` on. False if one of them is damaged.
fn load<S: Storage>(st: &mut S, i: usize, out: &mut [Tile]) -> bool {
    // SAFETY: tiles are plain bytes.
    let bytes = unsafe { core::slice::from_raw_parts_mut(out.as_mut_ptr() as *mut u8, out.len() * TILE) };
    st.read(INDEX, place(i), bytes) == Ok(bytes.len()) && out.iter().all(Tile::whole)
}

fn ends_with_ci(s: &str, suffix: &str) -> bool {
    let (s, x) = (s.as_bytes(), suffix.as_bytes());
    s.len() >= x.len() && s[s.len() - x.len()..].eq_ignore_ascii_case(x)
}
