//! Caviar, the store: the list of apps and extensions in the repository, the page of one, its pictures, and the work behind them
//! (`serve`, called by the shell's loop). Installing itself is `sc-store`. See `docs/dist/STORE.ai.md`.
use crate::launcher::{app_tile, icon_pool};
use crate::{draw::*, Action, Host, Screen, Shell, MAX_ROWS, POOL};
use core::fmt::Write;
use sc_abi::{crc32, icon_bytes, key, Category, Kind, Version, STR_MAX};
use sc_appmgr::{AppManager, Kind as Lies, PATH_CAP};
use sc_hal::{Display, Http, Keypad, Platform, Storage};
use sc_kernel::{ext, System};
use sc_nui::{icons, text_width, Align, Font, Obj, Ui, H, W, WIDE};
use crate::uninstall::{Answer, Removal};
use sc_store::{clean, Entry, Job, Line, List, Media, Problem, Source, Step, LIST_MAX, MAX_APPS, MAX_SHOTS, THUMB};

const DIR: &str = sc_hal::card::STORE;
const PART: &str = "NEW.PRT";
const ICONS: &str = "ICONS2.BIN";
/// In `Caviar::rows`: a heading, not an app.
const UPDATES: u8 = 0xFE;
const OTHERS: u8 = 0xFF;
const SIDE: usize = 24;
const BAR: i32 = 208;
/// The list and the tabs above it.
const LIST: (i32, i32) = (66, 228);
/// The line that moves while something is fetched.
const RUNNER: i32 = 60;

/// The pictures lie in the idle arena: one of the whole display, then what the page of an app shows. After them is room to unpack from.
const SHOT: usize = W as usize * H as usize * 2;
const MEDIA: usize = Media::size(MAX_SHOTS);
const PICTURES: usize = SHOT + MEDIA;

/// The list on show, and what is being fetched. Used only by the shell's loop.
static mut TEXT: [u8; LIST_MAX] = [0; LIST_MAX];
static mut WORK: Work = Work::None;

enum Work {
    None,
    File(Fetch),
    App(Job),
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    List,
    Icons,
    /// The icon and the thumbnails of the open app.
    Media,
    /// Its picture with this number, from 0.
    Shot(usize),
}

/// A file of the repository on its way to `DIR/PART`.
struct Fetch {
    what: What,
    saved: u32,
    held: usize,
    buf: [u8; 2048],
}

/// How the list on show relates to the one of the repository.
#[derive(Clone, Copy, PartialEq)]
enum Status {
    /// Not asked yet.
    Unknown,
    Updating,
    /// Compared at this time of day.
    Fresh(u8, u8),
    /// Could not be compared.
    Old,
}

/// A page of the list.
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    All,
    Updates,
    Of(Category),
    Extensions,
}

impl Tab {
    const ORDER: [Tab; 9] = [Tab::All, Tab::Updates, Tab::Of(Category::Games), Tab::Of(Category::Media), Tab::Of(Category::Office), Tab::Of(Category::Tools), Tab::Of(Category::Internet),
        Tab::Of(Category::Other), Tab::Extensions];

    fn name(self) -> &'static str {
        match self {
            Tab::All => "All",
            Tab::Updates => "Updates",
            Tab::Of(c) => category_name(c),
            Tab::Extensions => "Extensions",
        }
    }
    fn holds(self, e: &Entry, update: bool) -> bool {
        match self {
            Tab::All => true,
            Tab::Updates => update,
            Tab::Of(c) => e.kind == Kind::App && e.category == c,
            Tab::Extensions => e.kind.is_extension(),
        }
    }
}

fn category_name(c: Category) -> &'static str {
    match c {
        Category::Games => "Games",
        Category::Media => "Media",
        Category::Office => "Office",
        Category::Tools => "Tools",
        Category::Internet => "Internet",
        Category::Other => "Other",
    }
}

/// What an entry is, in a word.
fn sort_name(e: &Entry) -> &'static str {
    match e.kind {
        Kind::App => category_name(e.category),
        Kind::Language => "Interface language",
        Kind::Input => "Text entry, T9",
        Kind::Wallpaper => "Wallpaper",
        Kind::Synth => "Music synthesizer",
    }
}

fn size_text(bytes: u32) -> Text {
    let mut t = Text::new();
    match bytes.div_ceil(1024) {
        kib @ 0..=999 => t.say("{} KB", &[&kib]),
        kib => t.say("{}.{} MB", &[&(kib / 1024), &(kib % 1024 * 10 / 1024)]),
    }
    t
}

enum Wish {
    Refresh,
    Install,
    Stop,
    Remove,
    /// Make the installed language or text entry the one in use.
    Use,
}

pub(crate) struct Caviar {
    /// A page of the store is on show.
    open: bool,
    /// Bytes of the list in `TEXT`, 0 = there is none.
    len: usize,
    /// The icons of the list are in the icon pool.
    icons: bool,
    /// Why there is no list.
    trouble: &'static str,
    /// The app whose page is open, or the selected one.
    id: Line<STR_MAX>,
    /// What each row of the list shows: an entry of the list, or a heading.
    rows: [u8; MAX_ROWS],
    row_count: usize,
    /// The version of each entry of the list that the phone has.
    have: [Option<Version>; MAX_APPS],
    wish: Option<Wish>,
    /// How the installation goes, while there is one.
    step: Option<Step>,
    bar: Option<(Obj, Obj)>,
    /// How far the page of an app scrolls.
    below: i32,
    tab: Tab,
    status: Status,
    /// The line that moves while the list is fetched.
    runner: Option<Obj>,
    /// Whose `Media` is in the arena, as the CRC of `cache_name`, or could not be had.
    media: Option<(u32, bool)>,
    /// The picture on show, and which one of whom is in the arena.
    shot: usize,
    shown: Option<(u32, usize, bool)>,
}

/// What `serve` did, for the shell's loop.
pub(crate) enum Outcome {
    Nothing,
    /// Only the progress moved.
    Progress,
    /// Draw the page again, with a toast unless it is empty.
    Show(&'static str),
    /// Likewise, after looking for apps on the card.
    Rescan(&'static str),
    /// Likewise, after looking for extensions.
    Extensions(&'static str),
}

fn list_bytes(len: usize) -> &'static [u8] {
    // SAFETY: as in `list`.
    unsafe { &(&*core::ptr::addr_of!(TEXT))[..len] }
}

fn list(len: usize) -> Option<List<'static>> {
    // SAFETY: single-threaded; `TEXT` changes only in `serve`, which keeps no list across a change.
    let text: &'static [u8; LIST_MAX] = unsafe { &*core::ptr::addr_of!(TEXT) };
    List::parse(&text[..len])
}

/// What is on the phone of an entry of the list.
#[derive(Clone, Copy)]
struct Have {
    version: Version,
    /// Its place in the menu.
    tile: Option<usize>,
    /// It is a file on the card.
    card: bool,
}

fn installed<H: Host>(host: &H, e: &Entry) -> Option<Have> {
    if e.kind.is_extension() {
        return ext::installed().find(e.id).map(|x| Have { version: x.version, tile: None, card: true });
    }
    host.find_app(e.id).map(|(i, t)| Have { version: t.version(), tile: Some(i), card: t.kind() == Lies::Card })
}

/// The pictures in the arena. They stay until something else is done there: `Caviar::media` and `shown` say what is.
struct Pictures;
impl Pictures {
    fn bytes(at: usize, len: usize) -> &'static [u8] {
        // SAFETY: `BASE` is null or the arena, longer than `PICTURES`; no app runs while the store is on show, and nothing is drawn while
        // `serve` writes there.
        unsafe {
            match BASE {
                b if b.is_null() => &[],
                b => core::slice::from_raw_parts(b.add(at), len),
            }
        }
    }
}
static mut BASE: *const u8 = core::ptr::null();

/// The number in the names of the saved pictures of `e`.
fn cache_name(e: &Entry) -> u32 {
    crc32(crc32(0, e.id.as_bytes()), &e.version.0.to_le_bytes())
}

impl Caviar {
    pub fn new() -> Self {
        Self {
            open: false,
            len: 0,
            icons: false,
            trouble: "",
            id: Line::new(format_args!("")),
            rows: [0; MAX_ROWS],
            row_count: 0,
            have: [None; MAX_APPS],
            wish: None,
            step: None,
            bar: None,
            below: 0,
            tab: Tab::All,
            status: Status::Unknown,
            runner: None,
            media: None,
            shot: 0,
            shown: None,
        }
    }

    fn entry(&self) -> Option<(usize, Entry<'static>)> {
        list(self.len)?.iter().enumerate().find(|(_, e)| *e.id == *self.id)
    }

    /// The rows of the tab: among all, the updates come first.
    fn arrange<H: Host>(&mut self, host: &H, os: Version) {
        self.row_count = 0;
        let Some(list) = list(self.len) else { return };
        let mut ids = [""; MAX_APPS];
        let mut have = [None; MAX_APPS];
        for (i, e) in list.iter().enumerate() {
            ids[i] = e.id;
            if e.kind.is_extension() {
                have[i] = ext::installed().find(e.id).map(|x| x.version);
            }
        }
        host.each_tile(&mut |_, t| {
            if let Some(i) = ids.iter().position(|id| !id.is_empty() && *id == t.id()) {
                have[i] = Some(t.version());
            }
            false
        });
        self.have = have;
        if !self.tabs(os).any(|t| t == self.tab) {
            self.tab = Tab::All;
        }
        let tab = self.tab;
        let update = |i: usize, e: &Entry| e.fits(os) && have[i].is_some_and(|v| v < e.version);
        let updates = if tab == Tab::All { list.iter().enumerate().filter(|(i, e)| update(*i, e)).count() } else { 0 };
        for (heading, first) in [(UPDATES, true), (OTHERS, false)] {
            if updates > 0 && (first || updates < list.len()) {
                self.push(heading);
            }
            for (i, e) in list.iter().enumerate() {
                let up = update(i, &e);
                // without headings everything comes in the second round
                if tab.holds(&e, up) && (up && updates > 0) == first {
                    self.push(i as u8);
                }
            }
        }
    }

    /// The tabs that have something in them.
    fn tabs(&self, os: Version) -> impl Iterator<Item = Tab> + '_ {
        let all = list(self.len);
        Tab::ORDER.into_iter().filter(move |t| {
            *t == Tab::All || all.is_some_and(|l| l.iter().enumerate().any(|(i, e)| t.holds(&e, e.fits(os) && self.have[i].is_some_and(|v| v < e.version))))
        })
    }

    fn push(&mut self, row: u8) {
        if self.row_count < MAX_ROWS {
            self.rows[self.row_count] = row;
            self.row_count += 1;
        }
    }

    /// The row of the app `id`, or the first one.
    fn place(&self) -> usize {
        let at = self.entry().map(|(i, _)| i as u8);
        let rows = &self.rows[..self.row_count];
        rows.iter().position(|&r| Some(r) == at).or(rows.iter().position(|&r| r < UPDATES)).unwrap_or(0)
    }

    /// The icon of entry `i`, if it has one.
    fn icon(&self, i: usize) -> Option<&'static [u8]> {
        let n = icon_bytes(SIDE);
        let px = icon_pool().get(i * n..(i + 1) * n).filter(|_| self.icons)?;
        px[SIDE * SIDE * 2..].iter().any(|&a| a != 0).then_some(px)
    }
}

impl Shell {
    fn os_version(&self) -> Version {
        // the build number may follow
        Version::parse(self.version.split([' ', '-', '+']).next().unwrap_or("")).unwrap_or(Version(0))
    }

    pub(crate) fn caviar_busy(&self) -> bool {
        // SAFETY: as in `list`.
        self.caviar.open && (self.caviar.wish.is_some() || !matches!(unsafe { &*core::ptr::addr_of!(WORK) }, Work::None))
    }

    pub(crate) fn open_caviar<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.caviar.arrange(host, self.os_version());
        let sel = self.caviar.place();
        self.show(ui, host, Screen::Caviar, sel)
    }

    pub(crate) fn caviar_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Caviar");
        let os = self.os_version();
        self.caviar.arrange(host, os);
        self.caviar_status(root);
        let Some(list) = list(self.caviar.len).filter(|l| !l.is_empty()) else {
            let waits = self.caviar.trouble.is_empty();
            let c = root.rect(94, 106, 52, 52).fill(card(), 26);
            c.icon(14, 14, if waits { &icons::DOWNLOAD_24 } else { &icons::ALERT_24 }, if waits { accent() } else { warn() });
            root.label(10, 170, WIDE - 20, Font::Body, ink(), Align::Center, tr(if waits { "Fetching the list of apps" } else { self.caviar.trouble })).wrap();
            keys(root, "", if waits { "" } else { "Try again" }, "Back");
            return;
        };
        let mut names = [""; Tab::ORDER.len()];
        let (mut n, mut chosen) = (0, 0);
        for t in self.caviar.tabs(os) {
            if t == self.caviar.tab {
                chosen = n;
            }
            names[n] = tr(t.name());
            n += 1;
        }
        long_tabs(root, &names[..n], chosen);
        self.count = self.caviar.row_count;
        if self.count > 0 {
            self.sel = self.sel.min(self.count - 1);
            let high = row2_h();
            let l = self.make_list(root, LIST.0, LIST.1, high);
            self.pool = POOL.min(self.count);
            l.rect(0, self.count as i32 * high - 1, 1, 1);
            let first = self.sel.saturating_sub(self.pool / 2).min(self.count - self.pool);
            for i in first..first + self.pool {
                let slot = i % self.pool;
                self.shown[slot] = i;
                self.rows[slot] = Some(l.rect(4, i as i32 * high + 1, WIDE - 12, high - 2));
                self.fill_app(i);
            }
        }
        let _ = list;
        keys(root, "", if self.count > 0 { "Open" } else { "" }, "Back");
    }

    /// Row `i` of the list.
    pub(crate) fn fill_app(&self, i: usize) {
        let Some(r) = self.row_obj(i) else { return };
        r.clear();
        let row = self.caviar.rows[i];
        let Some(e) = list(self.caviar.len).and_then(|l| l.get(row as usize)) else {
            heading(r, mid2(14) + 6, if row == UPDATES { "Available updates" } else { "Everything else" });
            return;
        };
        app_tile(r, 6, mid2(24), e.name, self.caviar.icon(row as usize));
        let (os, have) = (self.os_version(), self.caviar.have[row as usize]);
        let mut sub = Text::new();
        let _ = write!(sub, "{} · {}", tr(sort_name(&e)), size_text(e.size).as_str());
        // what can be done with it, at the end
        let (sign, color) = match have {
            Some(v) if v >= e.version => (&icons::CHECK_10, good()),
            Some(_) if e.fits(os) => (&icons::REFRESH_14, accent()),
            _ if !e.fits(os) || !e.shows_on(W, H) => (&icons::ALERT_10, warn()),
            _ => (&icons::DOWNLOAD_14, ink2()),
        };
        r.label(38, 1, WIDE - 80, Font::Row, ink(), Align::Left, tr(e.name)).ellipsis(17);
        r.label(38, sub_y(), WIDE - 80, Font::RowSub, ink2(), Align::Left, sub.as_str()).ellipsis(14);
        r.icon(WIDE - 26 - sign.side as i32 / 2, mid2(sign.side as i32), sign, color);
    }

    /// At the right end of the title: whether the list is being compared with the repository, or when it was.
    fn caviar_status(&mut self, root: Obj) {
        let (text, sign, color) = match self.caviar.status {
            Status::Unknown => return self.caviar.runner = None,
            Status::Updating => {
                let mut t = Text::new();
                t.say("Updating…", &[]);
                (t, &icons::REFRESH_10, accent())
            }
            Status::Fresh(h, m) => {
                let mut t = Text::new();
                match h {
                    0..24 => {
                        let mut time = Text::new();
                        let _ = write!(time, "{h}:{m:02}");
                        t.say("Updated {}", &[&time.as_str()])
                    }
                    _ => t.say("Up to date", &[]),
                }
                (t, &icons::CHECK_10, good())
            }
            Status::Old => {
                let mut t = Text::new();
                t.say("Not updated", &[]);
                (t, &icons::ALERT_10, warn())
            }
        };
        let w = text_width(Font::Caption, text.as_str().as_bytes());
        root.label(WIDE - 8 - w, 23, w + 1, Font::Caption, ink2(), Align::Left, text.as_str());
        root.icon(WIDE - 8 - w - 14, 25, sign, color);
        // a line that runs along under the title until the list is there
        self.caviar.runner = (self.caviar.status == Status::Updating).then(|| {
            let track = root.rect(0, 41, WIDE, 2).fill(raised(), 0);
            track.rect(0, 0, RUNNER, 2).fill(accent(), 0)
        });
    }

    /// Call often: moves what shows that work goes on.
    pub(crate) fn caviar_motion(&mut self, now: u32) {
        if let Some(r) = self.caviar.runner.filter(|_| self.screen == Screen::Caviar) {
            r.set_pos((now / 5 % (240 + RUNNER as u32)) as i32 - RUNNER, 0);
        }
    }

    pub(crate) fn caviar_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        match k {
            key::UP | key::DOWN if self.count > 0 => {
                let delta = if k == key::UP { -1 } else { 1 };
                self.step(host, delta);
                if self.caviar.rows[self.sel] >= UPDATES {
                    self.step(host, delta);
                }
                if self.sel == 1 && self.caviar.rows[0] >= UPDATES {
                    // the heading above the first app
                    if let Some(l) = self.list {
                        self.scroll = 0;
                        l.scroll_to(0, true);
                    }
                }
            }
            key::SOFT_R => self.show(ui, host, Screen::Menu, self.menu_sel),
            key::LEFT | key::RIGHT => {
                let os = self.os_version();
                let mut tabs = [Tab::All; Tab::ORDER.len()];
                let mut n = 0;
                for t in self.caviar.tabs(os) {
                    tabs[n] = t;
                    n += 1;
                }
                let at = tabs[..n].iter().position(|t| *t == self.caviar.tab).unwrap_or(0);
                self.caviar.tab = tabs[(at + if k == key::LEFT { n - 1 } else { 1 }) % n];
                self.page_turn = if k == key::LEFT { -1 } else { 1 };
                self.caviar.arrange(host, os);
                let first = self.caviar.rows[..self.caviar.row_count].iter().position(|&r| r < UPDATES).unwrap_or(0);
                self.show(ui, host, Screen::Caviar, first)
            }
            key::OK | key::CALL => {
                if let Some(e) = list(self.caviar.len).filter(|_| self.count > 0).and_then(|l| l.get(self.caviar.rows[self.sel] as usize)) {
                    self.caviar.id = Line::new(format_args!("{}", e.id));
                    self.caviar.shot = 0;
                    self.show(ui, host, Screen::CaviarApp, 0)
                } else if !self.caviar.trouble.is_empty() {
                    self.caviar.trouble = "";
                    self.caviar.wish = Some(Wish::Refresh);
                    self.show(ui, host, Screen::Caviar, 0)
                }
            }
            _ => {}
        }
        Action::None
    }

    /// The page of an app: what it is, how it looks, what it wants and for whom it is made.
    pub(crate) fn caviar_app_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.caviar.bar = None;
        let Some((i, e)) = self.caviar.entry() else {
            title(root, "Caviar");
            keys(root, "", "", "Back");
            return;
        };
        title_text(root, tr(sort_name(&e)));
        let (have, os) = (installed(host, &e), self.os_version());
        let busy = self.caviar.step.is_some();
        let high = if busy { 200 } else { 252 };
        let l = root.rect(0, 42, WIDE, high).scrollable();
        let media = self.caviar.media.filter(|m| *m == (cache_name(&e), true)).and_then(|_| Media::new(Pictures::bytes(SHOT, Media::size(e.shots as usize)), e.shots as usize));
        match media.and_then(|m| m.icon()) {
            Some(px) => {
                l.icon_image(48, 48, px).set_pos(8, 4);
            }
            // the small one until the large one is there
            None => {
                l.rect(8, 4, 48, 48).fill(card(), 12);
                app_tile(l, 20, 16, e.name, self.caviar.icon(i));
            }
        }
        l.label(66, 3, WIDE - 78, Font::Headline, ink(), Align::Left, tr(e.name)).ellipsis(20);
        l.label(66, 23, WIDE - 78, Font::Small, info(), Align::Left, if e.author.is_empty() { tr("Unknown author") } else { e.author }).ellipsis(16);
        let mut t = Text::new();
        let _ = write!(t, "{} · {}", e.version, size_text(e.size).as_str());
        l.label(66, 39, WIDE - 78, Font::Caption, ink2(), Align::Left, t.as_str());
        let mut y = 60;
        let wide = 224;
        let mut note = |sign, color, text: &str| {
            l.icon(9, y + 2, sign, color);
            y += l.label(24, y, wide - 16, Font::Small, color, Align::Left, text).wrap() + 5;
        };
        match have {
            Some(h) if h.version >= e.version => note(&icons::CHECK_10, good(), tr("Installed")),
            Some(h) => {
                let mut t = Text::new();
                t.say("Installed: {}", &[&h.version]);
                note(&icons::REFRESH_10, accent(), t.as_str())
            }
            None => {}
        }
        if !e.fits(os) {
            let mut t = Text::new();
            t.say("Needs a newer system: {}", &[&e.min_os]);
            note(&icons::ALERT_10, warn(), t.as_str());
        }
        if !e.shows_on(W, H) {
            note(&icons::ALERT_10, warn(), tr("Made for another display"));
        }
        y += l.label(8, y, wide, Font::Row, ink(), Align::Left, e.about).wrap() + 10;
        if e.shots > 0 {
            // two of the pictures; LEFT and RIGHT show all of them large
            let many = e.shots as i32;
            let x0 = if many == 1 { 63 } else { 4 };
            for n in 0..many.min(2) {
                let f = l.rect(x0 + n * 116, y, WIDE - 126, 154).fill(card(), 0);
                match media.and_then(|m| m.thumb(n as usize)) {
                    Some(px) => {
                        f.image(THUMB.0 as u16, THUMB.1 as u16, px).set_pos(-3, -3);
                    }
                    None => {
                        let failed = self.caviar.media == Some((cache_name(&e), false));
                        f.label(2, 68, WIDE - 130, Font::Caption, ink3(), Align::Center, tr(if failed { "No picture" } else { "Loading..." }));
                    }
                }
            }
            y += 158;
            let mut t = Text::new();
            t.say(crate::lang::plural(e.shots as usize, "{} screenshot", "{} screenshots|few", "{} screenshots"), &[&e.shots]);
            let w = text_width(Font::Caption, t.as_str().as_bytes());
            l.icon((240 - w) / 2 - 14, y + 4, &icons::TRI_L_7, accent());
            l.label((240 - w) / 2, y, w + 1, Font::Caption, ink2(), Align::Left, t.as_str());
            l.icon((240 + w) / 2 + 7, y + 4, &icons::TRI_R_7, accent());
            y += 22;
        }
        if e.permissions != 0 {
            heading(l, y, "ASKS TO");
            y += 18;
            for bit in 0..32 {
                let one = e.permissions & (1 << bit);
                if one != 0 {
                    l.rect(10, y + 6, 4, 4).fill(accent2(), 2);
                    y += l.label(20, y, wide - 12, Font::Small, ink(), Align::Left, tr(sc_abi::perm::describe(one).unwrap_or("Something unknown"))).wrap() + 3;
                }
            }
            y += 6;
        }
        heading(l, y, "DETAILS");
        y += 18;
        let mut langs = Text::new();
        for (n, code) in e.langs.split(',').filter(|c| !c.is_empty()).enumerate() {
            let _ = write!(langs, "{}{}", if n > 0 { ", " } else { "" }, language_name(code));
        }
        let mut screens = Text::new();
        for (n, s) in e.screens.split(',').filter(|c| !c.is_empty()).enumerate() {
            let _ = write!(screens, "{}{}", if n > 0 { ", " } else { "" }, s);
        }
        let mut min_os = Text::new();
        let _ = write!(min_os, "LOSOS {}", e.min_os);
        let any = |t: &Text| t.as_str().is_empty();
        let rows = [
            ("Languages", if any(&langs) { tr("Not stated") } else { langs.as_str() }),
            ("Displays", if any(&screens) { tr("Any") } else { screens.as_str() }),
            ("Kind", tr(if e.kind.is_extension() { "Extension" } else { "App" })),
            ("System", min_os.as_str()),
        ];
        for (label, value) in rows {
            l.label(10, y, 80, Font::Caption, ink2(), Align::Left, tr(label));
            // a long list of languages goes on in the next line
            let v = l.label(84, y - 1, WIDE - 94, Font::Small, ink(), Align::Right, value);
            y += v.wrap().max(16) + 4;
            l.rect(8, y - 2, WIDE - 16, 1).fill(line(), 0);
            y += 2;
        }
        l.rect(0, y + 2, 1, 1);
        self.list = Some(l);
        self.caviar.below = (y + 3 - high).max(0);
        self.scroll = self.scroll.min(self.caviar.below);
        if busy {
            let text = root.label(8, 250, WIDE - 16, Font::Small, ink2(), Align::Center, "");
            let bar = root.rect(16, 272, BAR, 8).fill(raised(), 4).rect(0, 0, 1, 8).fill(accent(), 4);
            self.caviar.bar = Some((bar, text));
            self.caviar_progress();
            keys(root, "", "Stop", "Back");
            return;
        }
        let main = match have {
            Some(h) if h.version >= e.version => match e.kind {
                Kind::App => "Open",
                Kind::Synth => "", // it is there for the apps
                _ => "Use",
            },
            _ if !e.fits(os) || !e.shows_on(W, H) => "",
            Some(_) => "Update",
            None => "Install",
        };
        keys_action(root, if have.is_some_and(|h| h.card) { "Delete" } else { "" }, main, "Back");
    }

    /// A picture of the app on the whole display.
    pub(crate) fn caviar_shot_screen(&mut self, root: Obj) {
        let Some((_, e)) = self.caviar.entry().filter(|(_, e)| e.shots > 0) else { return };
        let n = self.caviar.shot;
        let name = cache_name(&e);
        root.fill(0, 0);
        match self.caviar.shown {
            Some((of, at, true)) if (of, at) == (name, n) => {
                root.image(W, H, Pictures::bytes(0, SHOT));
            }
            state => {
                let media = self.caviar.media.filter(|m| *m == (name, true)).and_then(|_| Media::new(Pictures::bytes(SHOT, Media::size(e.shots as usize)), e.shots as usize));
                if let Some(px) = media.and_then(|m| m.thumb(n)) {
                    root.image(THUMB.0 as u16, THUMB.1 as u16, px).set_pos(60, 60);
                }
                let failed = matches!(state, Some((of, at, false)) if (of, at) == (name, n));
                root.label(0, 236, WIDE, Font::Body, WHITE, Align::Center, tr(if failed { "No picture" } else { "Loading..." }));
            }
        }
        let mut t = Text::new();
        let _ = write!(t, "{} / {}", n + 1, e.shots);
        let c = root.rect(84, 296, 72, 18).fill_opa(0, 170, 9);
        c.icon(6, 5, &icons::TRI_L_7, WHITE);
        c.label(14, 2, 44, Font::Caption, WHITE, Align::Center, t.as_str());
        c.icon(59, 5, &icons::TRI_R_7, WHITE);
    }

    pub(crate) fn caviar_shot_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let shots = self.caviar.entry().map_or(1, |(_, e)| e.shots.max(1) as usize);
        match k {
            key::LEFT | key::RIGHT => {
                self.caviar.shot = (self.caviar.shot + if k == key::LEFT { shots - 1 } else { 1 }) % shots;
                self.show(ui, host, Screen::CaviarShot, 0)
            }
            key::SOFT_R | key::OK | key::SOFT_L => self.show(ui, host, Screen::CaviarApp, 0),
            _ => {}
        }
        Action::None
    }

    /// Bring the progress on the page of the app up to date.
    pub(crate) fn caviar_progress(&mut self) {
        let (Some((bar, text)), Some((_, e))) = (self.caviar.bar, self.caviar.entry()) else { return };
        let mut t = Text::new();
        let got = match self.caviar.step {
            Some(Step::Loading(got)) => {
                t.say("{} of {} KB", &[&(got / 1024), &e.size.div_ceil(1024)]);
                got
            }
            _ => {
                let _ = core::fmt::Write::write_str(&mut t, tr("Checking..."));
                e.size
            }
        };
        text.set_text(t.as_str());
        bar.resize(((got as u64 * BAR as u64 / e.size.max(1) as u64) as i32).clamp(1, BAR), 8);
    }

    pub(crate) fn caviar_app_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let Some((_, e)) = self.caviar.entry() else {
            self.open_caviar(ui, host);
            return Action::None;
        };
        let (have, ext) = (installed(host, &e), e.kind.is_extension());
        match k {
            key::LEFT | key::RIGHT if e.shots > 0 && self.caviar.step.is_none() => {
                self.caviar.shot = if k == key::LEFT { e.shots as usize - 1 } else { 0 };
                self.show(ui, host, Screen::CaviarShot, 0)
            }
            key::UP | key::DOWN => {
                if let Some(l) = self.list {
                    self.scroll = (self.scroll + if k == key::UP { -60 } else { 60 }).clamp(0, self.caviar.below);
                    l.scroll_to(self.scroll, true);
                }
            }
            // leaving the page stops the download, see `serve`
            key::SOFT_R => self.open_caviar(ui, host),
            key::OK | key::SOFT_L if self.caviar.step.is_some() => self.caviar.wish = Some(Wish::Stop),
            key::SOFT_L if have.is_some_and(|h| h.card) => {
                if let Some((_, e)) = self.caviar.entry() {
                    self.removal = Removal::of(e.id, e.kind.is_extension());
                    self.show(ui, host, Screen::CaviarRemove, 0)
                }
            }
            key::OK | key::CALL => match have {
                Some(h) if h.version >= e.version && e.kind == Kind::Wallpaper => self.show(ui, host, Screen::Wallpapers, 0),
                Some(h) if h.version >= e.version && e.kind == Kind::Synth => {}
                Some(h) if h.version >= e.version && ext => self.caviar.wish = Some(Wish::Use),
                Some(Have { version, tile: Some(i), .. }) if version >= e.version => return Action::Launch(i),
                _ if !e.fits(self.os_version()) || !e.shows_on(W, H) || self.caviar.step.is_some() => {}
                _ => self.caviar.wish = Some(Wish::Install),
            },
            _ => {}
        }
        Action::None
    }

    pub(crate) fn caviar_remove_screen(&mut self, root: Obj) {
        let Some((i, e)) = self.caviar.entry() else { return };
        self.removal_page(root, e.name, self.caviar.icon(i));
    }

    pub(crate) fn caviar_remove_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        match self.removal.key(k) {
            Answer::Wait => {}
            Answer::Again => self.show(ui, host, Screen::CaviarRemove, 0),
            Answer::Back => self.show(ui, host, Screen::CaviarApp, 0),
            Answer::Remove => {
                self.caviar.wish = Some(Wish::Remove);
                self.show(ui, host, Screen::CaviarApp, 0)
            }
        }
        Action::None
    }

    /// Draw the page on show again after `serve` changed something.
    pub(crate) fn caviar_again<H: Host>(&mut self, ui: &mut Ui, host: &H, toast: &str) {
        match self.screen {
            Screen::Caviar => self.open_caviar(ui, host),
            Screen::CaviarApp if self.caviar.entry().is_none() => self.open_caviar(ui, host),
            // where it was scrolled to
            s => {
                let at = self.scroll;
                self.show(ui, host, s, self.sel);
                if let Some(l) = self.list.filter(|_| s == Screen::CaviarApp) {
                    self.scroll = at.min(self.caviar.below);
                    l.scroll_to(self.scroll, false);
                }
            }
        }
        if !toast.is_empty() {
            self.toast(ui, toast);
        }
    }
}

/// The language's own name, or its code.
fn language_name(code: &str) -> &str {
    match code {
        "en" => "English",
        "uk" => "Українська",
        "pl" => "Polski",
        "de" => "Deutsch",
        "fr" => "Français",
        "es" => "Español",
        "it" => "Italiano",
        other => other,
    }
}

/// The tabs of the list: when they do not fit, the chosen one and those next to it.
fn long_tabs(root: Obj, names: &[&str], chosen: usize) {
    const ROOM: i32 = 204;
    let w = |n: &str| text_width(Font::Caption, n.as_bytes()) + 14;
    let mut first = 0;
    while first < chosen && names[first..=chosen].iter().map(|n| w(n) + 6).sum::<i32>() > ROOM {
        first += 1;
    }
    let mut x = 8;
    for (i, name) in names.iter().enumerate().skip(first) {
        let wide = w(name);
        if x + wide > ROOM + 6 && i != chosen {
            break;
        }
        let (under, on) = if i == chosen { (fill(), WHITE) } else { (raised(), ink2()) };
        root.rect(x, 46, wide, 16).fill(under, 8).label(7, 1, wide - 13, Font::Caption, on, Align::Left, name);
        x += wide + 6;
    }
    if names.len() > 1 {
        root.icon(WIDE - 24, 50, &icons::TRI_L_7, accent());
        root.icon(WIDE - 14, 50, &icons::TRI_R_7, accent());
    }
}

fn read_all<S: Storage>(st: &mut S, path: &str, buf: &mut [u8]) -> usize {
    let mut n = 0;
    while n < buf.len() {
        match st.read(path, n as u32, &mut buf[n..]) {
            Ok(got) if got > 0 => n += got,
            _ => break,
        }
    }
    n
}

/// Read a list into `TEXT`; its length, or 0 if it is not a whole list.
fn read_list<S: Storage>(st: &mut S, path: &str) -> usize {
    // SAFETY: as in `list`.
    let len = read_all(st, path, unsafe { &mut *core::ptr::addr_of_mut!(TEXT) });
    list(len).map_or(0, |_| len)
}

/// The idle arena: room for the pictures, and after it for something packed.
fn rooms<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) -> (&mut S, &mut [u8], &mut [u8]) {
    let (st, scratch) = sys.storage_and_scratch();
    // SAFETY: any bytes are valid words, and the words are not used meanwhile.
    let all = unsafe { core::slice::from_raw_parts_mut(scratch.as_mut_ptr() as *mut u8, scratch.len() * 4) };
    // SAFETY: single-threaded.
    unsafe { BASE = all.as_ptr() };
    let (pictures, packed) = all.split_at_mut(PICTURES);
    (st, pictures, packed)
}

/// Unpack the saved icons into the icon pool, if they are those of the list.
fn read_icons<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, list: &List) -> bool {
    let (st, _, packed) = rooms(sys);
    let n = read_all(st, &file(ICONS), packed);
    let Some(out) = icon_pool().get_mut(..list.len() * icon_bytes(SIDE)) else { return false };
    n > 0 && crc32(0, &packed[..n]) == list.icons && sc_lzma::unpack(&packed[..n], out) == Some(out.len())
}

/// Unpack what was saved of the pictures of an app to its place in the arena.
fn read_pictures<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, e: &Entry, what: What) -> bool {
    let (st, pictures, packed) = rooms(sys);
    let out = match what {
        What::Shot(_) => &mut pictures[..SHOT],
        _ => &mut pictures[SHOT..SHOT + Media::size(e.shots as usize)],
    };
    let n = read_all(st, &file(&saved_as(e, what)), packed);
    n > 0 && sc_lzma::unpack(&packed[..n], out) == Some(out.len())
}

/// The name on the card of a file with pictures: the end says which.
fn saved_as(e: &Entry, what: What) -> Line<12> {
    let name = cache_name(e);
    match what {
        What::Shot(n) => Line::new(format_args!("{name:08X}.S{}", n + 1)),
        _ => Line::new(format_args!("{name:08X}.MED")),
    }
}

/// Remove saved pictures of apps and versions the list no longer has.
fn clean_pictures<S: Storage>(st: &mut S, list: &List) {
    // a listing cannot remove files: one per round
    for _ in 0..32 {
        let mut found: Option<Line<40>> = None;
        let _ = st.list(DIR, &mut |n, _| {
            let ours = n.is_ascii() && n.len() >= 11 && (n[8..].starts_with(".S") || n[8..].starts_with(".MED"));
            if ours && found.is_none() && !list.iter().any(|e| u32::from_str_radix(&n[..8], 16) == Ok(cache_name(&e))) {
                found = Some(Line::new(format_args!("{DIR}/{n}")));
            }
        });
        if !found.is_some_and(|f| st.remove(&f).is_ok()) {
            break;
        }
    }
}

fn file(name: &str) -> Line<40> {
    Line::new(format_args!("{DIR}/{name}"))
}

/// Put the fetched file in the place of `name`.
fn keep<S: Storage>(st: &mut S, name: &str) -> bool {
    let _ = st.remove(&file(name));
    st.rename(&file(PART), name).is_ok()
}

impl Fetch {
    fn start<P: Platform>(net: &mut P, source: Source, name: &str, what: What) -> Work {
        let url: Line<200> = Line::new(format_args!("{}{name}", source.url));
        if net.http_get(&url, 0) {
            Work::File(Fetch { what, saved: 0, held: 0, buf: [0; 2048] })
        } else {
            Work::None
        }
    }

    /// `Ok` when the whole file is on the card.
    fn step<S: Storage, P: Platform>(&mut self, st: &mut S, net: &mut P) -> Option<Result<(), Problem>> {
        let max = match self.what {
            What::List => LIST_MAX,
            What::Icons => icon_pool().len(),
            What::Media => MEDIA,
            What::Shot(_) => SHOT,
        } as u32;
        let end = match net.http_poll(&mut self.buf[self.held..]) {
            Http::Waiting => return None,
            Http::Data(n) => {
                self.held += n;
                false
            }
            Http::End => true,
            Http::Failed(p) => return Some(Err(p.into())),
        };
        if end || self.held == self.buf.len() {
            let data = &self.buf[..core::mem::take(&mut self.held)];
            let done = if self.saved == 0 { st.write_file(&file(PART), data) } else { st.append(&file(PART), data) };
            self.saved += data.len() as u32;
            if done.is_err() || self.saved > max {
                net.http_stop();
                return Some(Err(if done.is_err() { Problem::Card } else { Problem::Damaged }));
            }
        }
        end.then_some(Ok(()))
    }
}

/// Do a little of what the store has to do; the shell's loop calls it all the time. Work goes on only while its page is on show, so
/// Back, End and an incoming call stop a download, which goes on from there the next time.
#[inline(never)]
pub(crate) fn serve<D: Display, K: Keypad, S: Storage, P: Platform>(
    sys: &mut System<D, K, S, P>, mgr: &AppManager, shell: &mut Shell, source: Source,
) -> Outcome {
    // SAFETY: as in `list`; only this function changes it.
    let work = unsafe { &mut *core::ptr::addr_of_mut!(WORK) };
    let screen = shell.screen;
    let c = &mut shell.caviar;
    let here = matches!(screen, Screen::Caviar | Screen::CaviarApp | Screen::CaviarRemove | Screen::CaviarShot);
    let stop = matches!(c.wish, Some(Wish::Stop));
    // pictures nobody looks at any more make room
    let idle = match work {
        Work::File(f) => match f.what {
            What::Media => screen == Screen::Caviar || matches!(c.wish, Some(Wish::Install)),
            What::Shot(n) => screen != Screen::CaviarShot || n != c.shot,
            _ => false,
        },
        _ => false,
    };
    let leaves = !here || (screen != Screen::CaviarApp && matches!(work, Work::App(_))) || stop || idle;
    if leaves {
        match core::mem::replace(work, Work::None) {
            Work::App(mut job) => job.stop(&mut sys.storage, &mut sys.platform),
            Work::File(_) => sys.platform.http_stop(),
            Work::None => {}
        }
        c.step = None;
    }
    if !here {
        // other pages use the icon pool
        // and the arena
        (c.open, c.icons, c.wish, c.media, c.shown, c.status) = (false, false, None, None, None, Status::Unknown);
        return Outcome::Nothing;
    }
    let (saved, name) = if shell.language == *b"uk\0\0" { ("UK2.TXT", "uk.txt") } else { ("EN2.TXT", "en.txt") };
    if !c.open {
        c.open = true;
        if sys.storage.card_missing() {
            (c.len, c.trouble) = (0, "No card");
            return Outcome::Show("");
        }
        c.len = read_list(&mut sys.storage, &file(saved));
        c.icons = list(c.len).is_some_and(|l| read_icons(sys, &l));
        c.trouble = "";
        // an app's page asks for the list only when it was opened from the list
        c.wish.get_or_insert(Wish::Refresh);
        return Outcome::Show("");
    }
    match c.wish.take() {
        Some(Wish::Stop) => return Outcome::Show(""),
        Some(Wish::Refresh) => {
            sc_hal::card::folders(&mut sys.storage);
            *work = Fetch::start(&mut sys.platform, source, name, What::List);
            if matches!(work, Work::None) {
                return no_list(c, Problem::Network);
            }
            c.status = Status::Updating;
            return if screen == Screen::Caviar { Outcome::Show("") } else { Outcome::Nothing };
        }
        Some(Wish::Install) => {
            if matches!(work, Work::File(_)) {
                sys.platform.http_stop();
            }
            let Some((_, e)) = c.entry() else { return Outcome::Nothing };
            let mut path = [0; PATH_CAP];
            let old = on_card(sys, mgr, &e, &mut path);
            *work = Work::App(Job::new(&e, old, source));
            c.step = Some(Step::Loading(0));
            return Outcome::Show("");
        }
        Some(Wish::Remove) => {
            let Some((_, e)) = c.entry() else { return Outcome::Nothing };
            (c.media, c.shown) = (None, None); // looking for apps takes the arena
            return match crate::runner::uninstall(sys, shell, e.id) {
                true if e.kind.is_extension() => Outcome::Extensions("Deleted"),
                true => Outcome::Rescan("Deleted"),
                false => Outcome::Show("Card error"),
            };
        }
        Some(Wish::Use) => {
            let Some(x) = c.entry().and_then(|(_, e)| ext::installed().find(e.id)) else { return Outcome::Nothing };
            let (kind, mut code) = (x.kind, x.code);
            return Outcome::Show(match kind {
                Kind::Input => {
                    code[3] |= sc_kernel::input::T9;
                    let input = sc_kernel::input::get();
                    input.want(code);
                    input.scan(&mut sys.storage);
                    "Text entry changed"
                }
                Kind::Language if shell.languages.load(&mut sys.storage, code) => {
                    shell.language = code;
                    shell.renew_notices();
                    "Language changed"
                }
                _ => "Damaged language file",
            });
        }
        None => {}
    }
    match work {
        Work::None => want_pictures(sys, c, screen, source, work),
        Work::App(job) => {
            sys.touch();
            let step = job.step(&mut sys.storage, &mut sys.platform);
            let end = match step {
                Step::Loading(_) | Step::Checking => {
                    let moved = c.step != Some(step);
                    c.step = Some(step);
                    return if moved { Outcome::Progress } else { Outcome::Nothing };
                }
                Step::Done => {
                    (c.media, c.shown) = (None, None);
                    let ext = c.entry().is_some_and(|(_, e)| e.kind.is_extension());
                    if ext { Outcome::Extensions("Installed") } else { Outcome::Rescan("Installed") }
                }
                Step::Failed(p) => Outcome::Show(says(p)),
            };
            (*work, c.step) = (Work::None, None);
            end
        }
        Work::File(fetch) => {
            sys.touch();
            let Some(end) = fetch.step(&mut sys.storage, &mut sys.platform) else { return Outcome::Nothing };
            let what = fetch.what;
            *work = Work::None;
            if let What::Media | What::Shot(_) = what {
                let Some((_, e)) = c.entry() else { return Outcome::Nothing };
                let good = end.is_ok() && keep(&mut sys.storage, &saved_as(&e, what)) && read_pictures(sys, &e, what);
                match what {
                    What::Shot(n) => c.shown = Some((cache_name(&e), n, good)),
                    _ => c.media = Some((cache_name(&e), good)),
                }
                return Outcome::Show("");
            }
            if what == What::Icons {
                // without them the tiles are letters
                let known = list(c.len).filter(|_| end.is_ok() && keep(&mut sys.storage, ICONS));
                c.icons = known.is_some_and(|l| read_icons(sys, &l));
                return if c.icons { Outcome::Show("") } else { Outcome::Nothing };
            }
            if screen == Screen::Caviar {
                // the selection stays on its app, wherever that moves
                let row = c.rows.get(shell.sel).filter(|_| c.row_count > 0);
                if let Some(e) = row.and_then(|&r| list(c.len)?.get(r as usize)) {
                    c.id = Line::new(format_args!("{}", e.id));
                }
            }
            let before = (c.len > 0).then(|| crc32(0, list_bytes(c.len)));
            let len = if end.is_ok() { read_list(&mut sys.storage, &file(PART)) } else { 0 };
            if len == 0 {
                c.len = read_list(&mut sys.storage, &file(saved));
                return no_list(c, end.err().unwrap_or(Problem::Damaged));
            }
            c.len = len;
            let time = crate::clock::get(sys.platform.millis()).map_or((24, 0), |t| (t.hour, t.minute));
            c.status = Status::Fresh(time.0, time.1);
            let sum = |len: usize| crc32(0, list_bytes(len));
            let changed = before.is_some_and(|b| b != sum(len));
            keep(&mut sys.storage, saved);
            if let Some(l) = list(len) {
                clean(&mut sys.storage, &l);
                clean_pictures(&mut sys.storage, &l);
                c.icons = read_icons(sys, &l);
                if !c.icons {
                    *work = Fetch::start(&mut sys.platform, source, "icons.bin", What::Icons);
                }
            }
            Outcome::Show(if changed { "The list has changed" } else { "" })
        }
    }
}

/// The file of an installed app or extension.
fn on_card<'p, D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, mgr: &AppManager, e: &Entry, path: &'p mut [u8; PATH_CAP]) -> Option<&'p str> {
    if !e.kind.is_extension() {
        let have = mgr.find(&mut sys.storage, e.id);
        return have.and_then(|(_, t)| t.path(path));
    }
    let file = ext::installed().find(e.id)?.place;
    let to = path.get_mut(..file.path().len())?;
    to.copy_from_slice(file.path().as_bytes());
    core::str::from_utf8(to).ok()
}

/// Nothing else is to be done: get the pictures of the page on show, from the card or from the repository.
fn want_pictures<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, c: &mut Caviar, screen: Screen, source: Source, work: &mut Work) -> Outcome {
    let Some((_, e)) = c.entry() else { return Outcome::Nothing };
    let name = cache_name(&e);
    let what = match screen {
        Screen::CaviarApp | Screen::CaviarShot if c.media.is_none_or(|m| m.0 != name) => What::Media,
        Screen::CaviarShot if c.shown.is_none_or(|s| (s.0, s.1) != (name, c.shot)) => What::Shot(c.shot),
        _ => return Outcome::Nothing,
    };
    let mut good = read_pictures(sys, &e, what);
    if !good {
        let url: Line<120> = match what {
            What::Shot(n) => Line::new(format_args!("media/{}-{}-{}.bin", e.id, e.version, n + 1)),
            _ => Line::new(format_args!("media/{}-{}.bin", e.id, e.version)),
        };
        *work = Fetch::start(&mut sys.platform, source, &url, what);
        good = !matches!(work, Work::None);
        if good {
            return Outcome::Nothing;
        }
    }
    match what {
        What::Shot(n) => c.shown = Some((name, n, good)),
        _ => c.media = Some((name, good)),
    }
    Outcome::Show("")
}

fn says(p: Problem) -> &'static str {
    match p {
        Problem::NoRoom => "Not enough space on the card",
        Problem::Network => "No connection",
        Problem::Date => "Check the date and time",
        Problem::Untrusted => "The server is not trusted",
        Problem::Card => "Card error",
        Problem::Damaged => "The file is damaged",
    }
}

fn no_list(c: &mut Caviar, p: Problem) -> Outcome {
    c.trouble = says(p);
    c.status = Status::Old;
    Outcome::Show(match p {
        _ if c.len == 0 => "",
        Problem::Network => "No connection, the list may be old",
        _ => c.trouble,
    })
}
