//! Caviar, the store: the list of apps in the repository, the page of one app, and the work behind them (`serve`, called by
//! the shell's loop). Installing itself is `sc-store`. See `docs/STORE.md`.
use crate::launcher::{app_tile, icon_pool};
use crate::{draw::*, Action, Host, Screen, Shell, MAX_ROWS};
use sc_abi::{crc32, icon_bytes, key, Version, STR_MAX};
use sc_appmgr::{AppManager, Kind, Tile, PATH_CAP};
use sc_hal::{Display, Http, Keypad, Platform, Storage};
use sc_kernel::System;
use sc_nui::{Align, Font, Obj, Ui};
use sc_store::{clean, Entry, Job, Line, List, Problem, Source, Step, LIST_MAX, MAX_APPS};

const DIR: &str = "/STORE";
const PART: &str = "NEW.PRT";
const ICONS: &str = "ICONS.BIN";
/// In `Caviar::rows`: a heading, not an app.
const UPDATES: u8 = 0xFE;
const OTHERS: u8 = 0xFF;
const SIDE: usize = 24;
const BAR: i32 = 208;

/// The list on show, and what is being fetched. Used only by the shell's loop.
static mut TEXT: [u8; LIST_MAX] = [0; LIST_MAX];
static mut WORK: Work = Work::None;

enum Work {
    None,
    File(Fetch),
    App(Job),
}

/// A file of the repository on its way to `DIR/PART`.
struct Fetch {
    icons: bool,
    saved: u32,
    held: usize,
    buf: [u8; 2048],
}

enum Wish {
    Refresh,
    Install,
    Stop,
    Remove,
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
}

fn list(len: usize) -> Option<List<'static>> {
    // SAFETY: single-threaded; `TEXT` changes only in `serve`, which keeps no list across a change.
    let text: &'static [u8; LIST_MAX] = unsafe { &*core::ptr::addr_of!(TEXT) };
    List::parse(&text[..len])
}

fn installed<H: Host>(host: &H, id: &str) -> Option<(usize, Version, Tile)> {
    host.find_app(id).map(|(i, t)| (i, t.version(), t))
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
        }
    }

    fn entry(&self) -> Option<(usize, Entry<'static>)> {
        list(self.len)?.iter().enumerate().find(|(_, e)| *e.id == *self.id)
    }

    /// Updates first, then the rest, each in the order of the list.
    fn arrange<H: Host>(&mut self, host: &H, os: Version) {
        self.row_count = 0;
        let Some(list) = list(self.len) else { return };
        let mut ids = [""; MAX_APPS];
        for (at, e) in ids.iter_mut().zip(list.iter()) {
            *at = e.id;
        }
        let mut have = [None; MAX_APPS];
        host.each_tile(&mut |_, t| {
            if let Some(i) = ids.iter().position(|id| !id.is_empty() && *id == t.id()) {
                have[i] = Some(t.version());
            }
            false
        });
        self.have = have;
        let update = |i: usize, e: &Entry| e.fits(os) && have[i].is_some_and(|v| v < e.version);
        let updates = list.iter().enumerate().filter(|(i, e)| update(*i, e)).count();
        for (heading, wanted) in [(UPDATES, true), (OTHERS, false)] {
            if updates > 0 && (wanted || updates < list.len()) {
                self.push(heading);
            }
            for (i, _) in list.iter().enumerate().filter(|(i, e)| update(*i, e) == wanted) {
                self.push(i as u8);
            }
        }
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
        self.caviar.arrange(host, self.os_version());
        let Some(list) = list(self.caviar.len).filter(|l| !l.is_empty()) else {
            let waits = self.caviar.trouble.is_empty();
            root.label(10, 140, 220, Font::S14, ink2(), Align::Center, tr(if waits { "Loading..." } else { self.caviar.trouble })).wrap();
            softkeys(root, if waits { "" } else { "Try again" }, "Back");
            return;
        };
        self.count = self.caviar.row_count;
        let l = self.make_list(root, 42, 252, row_h());
        for slot in 0..self.count {
            let y = slot as i32 * row_h();
            let Some(e) = list.get(self.caviar.rows[slot] as usize) else {
                heading(l, y + 9, if self.caviar.rows[slot] == UPDATES { "Available updates" } else { "Other apps" });
                continue;
            };
            let r = l.rect(4, y + 1, 232, row_h() - 2);
            app_tile(r, 6, 1, e.name, self.caviar.icon(self.caviar.rows[slot] as usize));
            r.label(38, 5, 170, Font::Row, ink(), Align::Left, tr(e.name)).ellipsis(17);
            let mut t = Text::new();
            match self.caviar.have.get(self.caviar.rows[slot] as usize).copied().flatten() {
                Some(v) if v >= e.version => row_value(r, tr("Installed"), false),
                _ => {
                    t.say(tr("{} KB"), &[&e.size.div_ceil(1024)]);
                    row_value(r, t.as_str(), false)
                }
            };
            self.rows[slot] = Some(r);
        }
        softkeys(root, "Open", "Back");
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
            key::OK | key::SOFT_L | key::CALL => {
                if let Some(e) = list(self.caviar.len).filter(|_| self.count > 0).and_then(|l| l.get(self.caviar.rows[self.sel] as usize)) {
                    self.caviar.id = Line::new(format_args!("{}", e.id));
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

    pub(crate) fn caviar_app_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Caviar");
        self.caviar.bar = None;
        let Some((i, e)) = self.caviar.entry() else {
            softkeys(root, "", "Back");
            return;
        };
        let have = installed(host, e.id);
        let busy = self.caviar.step.is_some();
        let high = if busy { 200 } else { 244 };
        let b = root.rect(8, 44, 224, high).fill(card(), 10);
        let l = b.rect(0, 4, 224, high - 8).scrollable();
        app_tile(l, 10, 6, e.name, self.caviar.icon(i));
        l.label(44, 2, 172, Font::S16, ink(), Align::Left, tr(e.name)).ellipsis(20);
        let mut t = Text::new();
        t.say(tr("Version {}, {} KB"), &[&e.version, &e.size.div_ceil(1024)]);
        l.label(44, 22, 172, Font::Small, ink2(), Align::Left, t.as_str());
        let mut y = 44;
        if let Some((_, v, _)) = have.filter(|(_, v, _)| *v < e.version) {
            let mut t = Text::new();
            t.say(tr("Installed: {}"), &[&v]);
            l.label(10, y, 204, Font::Small, ink2(), Align::Left, t.as_str());
            y += 18;
        }
        if !e.fits(self.os_version()) {
            let mut t = Text::new();
            t.say(tr("Needs a newer system: {}"), &[&e.min_os]);
            y += l.label(10, y, 204, Font::S14, info(), Align::Left, t.as_str()).wrap() + 6;
        }
        y += l.label(10, y, 204, Font::S14, ink(), Align::Left, e.about).wrap() + 10;
        if e.permissions != 0 {
            l.label(10, y, 204, Font::Small, ink2(), Align::Left, tr("wants to:"));
            y += 18;
            for bit in 0..32 {
                let one = e.permissions & (1 << bit);
                if one != 0 {
                    let what = sc_abi::perm::describe(one).unwrap_or("Something unknown");
                    y += l.label(10, y, 204, Font::S14, ink(), Align::Left, tr(what)).wrap() + 4;
                }
            }
        }
        l.rect(0, y + 4, 1, 1);
        self.list = Some(l);
        self.caviar.below = (y + 5 - (high - 8)).max(0);
        if busy {
            let text = root.label(8, 250, 224, Font::Small, ink2(), Align::Center, "");
            let bar = root.rect(16, 272, BAR, 8).fill(raised(), 4).rect(0, 0, 1, 8).fill(accent(), 4);
            self.caviar.bar = Some((bar, text));
            self.caviar_progress();
            softkeys(root, "Cancel", "Back");
            return;
        }
        let main = match have {
            Some((_, v, _)) if v >= e.version => "Open",
            _ if !e.fits(self.os_version()) => "",
            Some(_) => "Update",
            None => "Install",
        };
        keys(root, if have.is_some_and(|(.., t)| t.kind() == Kind::Card) { "Delete" } else { "" }, main, "Back");
    }

    /// Bring the progress on the page of the app up to date.
    pub(crate) fn caviar_progress(&mut self) {
        let (Some((bar, text)), Some((_, e))) = (self.caviar.bar, self.caviar.entry()) else { return };
        let mut t = Text::new();
        let got = match self.caviar.step {
            Some(Step::Loading(got)) => {
                t.say(tr("{} of {} KB"), &[&(got / 1024), &e.size.div_ceil(1024)]);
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
        let have = installed(host, e.id);
        match k {
            key::UP | key::DOWN => {
                if let Some(l) = self.list {
                    self.scroll = (self.scroll + if k == key::UP { -60 } else { 60 }).clamp(0, self.caviar.below);
                    l.scroll_to(self.scroll, true);
                }
            }
            // leaving the page stops the download, see `serve`
            key::SOFT_R => self.open_caviar(ui, host),
            key::OK | key::SOFT_L if self.caviar.step.is_some() => self.caviar.wish = Some(Wish::Stop),
            key::SOFT_L if have.is_some_and(|(.., t)| t.kind() == Kind::Card) => self.show(ui, host, Screen::CaviarRemove, 0),
            key::OK | key::CALL => match have {
                Some((i, v, _)) if v >= e.version => return Action::Launch(i),
                _ if !e.fits(self.os_version()) || self.caviar.step.is_some() => {}
                _ => self.caviar.wish = Some(Wish::Install),
            },
            _ => {}
        }
        Action::None
    }

    pub(crate) fn caviar_remove_screen(&mut self, root: Obj) {
        title(root, "Delete app?");
        if let Some((_, e)) = self.caviar.entry() {
            root.label(10, 96, 220, Font::S18, ink(), Align::Center, tr(e.name)).ellipsis(24);
        }
        root.label(10, 136, 220, Font::S14, ink2(), Align::Center, tr("The app's data stays on the card.")).wrap();
        keys_danger(root, "", "Delete", "Back");
    }

    pub(crate) fn caviar_remove_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        match k {
            key::OK => {
                self.caviar.wish = Some(Wish::Remove);
                self.show(ui, host, Screen::CaviarApp, 0)
            }
            key::SOFT_R => self.show(ui, host, Screen::CaviarApp, 0),
            _ => {}
        }
        Action::None
    }

    /// Draw the page on show again after `serve` changed something.
    pub(crate) fn caviar_again<H: Host>(&mut self, ui: &mut Ui, host: &H, toast: &str) {
        match self.screen {
            Screen::Caviar => self.open_caviar(ui, host),
            Screen::CaviarApp if self.caviar.entry().is_none() => self.open_caviar(ui, host),
            s => self.show(ui, host, s, self.sel),
        }
        if !toast.is_empty() {
            self.toast(ui, toast);
        }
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

/// Unpack the saved icons into the icon pool, if they are those of the list.
fn read_icons<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, list: &List) -> bool {
    let (st, scratch) = sys.storage_and_scratch();
    // SAFETY: any bytes are valid words, and the words are not used meanwhile.
    let packed = unsafe { core::slice::from_raw_parts_mut(scratch.as_mut_ptr() as *mut u8, scratch.len() * 4) };
    let n = read_all(st, &file(ICONS), packed);
    let Some(out) = icon_pool().get_mut(..list.len() * icon_bytes(SIDE)) else { return false };
    n > 0 && crc32(0, &packed[..n]) == list.icons && sc_lzma::unpack(&packed[..n], out) == Some(out.len())
}

fn file(name: &str) -> Line<20> {
    Line::new(format_args!("{DIR}/{name}"))
}

/// Put the fetched file in the place of `name`.
fn keep<S: Storage>(st: &mut S, name: &str) -> bool {
    let _ = st.remove(&file(name));
    st.rename(&file(PART), name).is_ok()
}

impl Fetch {
    fn start<P: Platform>(net: &mut P, source: Source, name: &str) -> Work {
        let url: Line<200> = Line::new(format_args!("{}{name}", source.url));
        if net.http_get(&url, 0) {
            Work::File(Fetch { icons: name.ends_with(".bin"), saved: 0, held: 0, buf: [0; 2048] })
        } else {
            Work::None
        }
    }

    /// `Ok` when the whole file is on the card.
    fn step<S: Storage, P: Platform>(&mut self, st: &mut S, net: &mut P) -> Option<Result<(), Problem>> {
        let max = if self.icons { icon_pool().len() } else { LIST_MAX } as u32;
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
    let here = matches!(screen, Screen::Caviar | Screen::CaviarApp | Screen::CaviarRemove);
    let stop = matches!(c.wish, Some(Wish::Stop));
    let leaves = !here || (screen != Screen::CaviarApp && matches!(work, Work::App(_))) || stop;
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
        (c.open, c.icons, c.wish) = (false, false, None);
        return Outcome::Nothing;
    }
    let (saved, name) = if shell.language == *b"uk\0\0" { ("UK.TXT", "uk.txt") } else { ("EN.TXT", "en.txt") };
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
            let _ = sys.storage.mkdir(DIR);
            *work = Fetch::start(&mut sys.platform, source, name);
            if matches!(work, Work::None) {
                return no_list(c, Problem::Network);
            }
        }
        Some(Wish::Install) => {
            if matches!(work, Work::File(_)) {
                sys.platform.http_stop();
            }
            let Some((_, e)) = c.entry() else { return Outcome::Nothing };
            let mut path = [0; PATH_CAP];
            let have = mgr.find(&mut sys.storage, e.id);
            let old = have.as_ref().and_then(|(_, t)| t.path(&mut path));
            *work = Work::App(Job::new(&e, old, source));
            c.step = Some(Step::Loading(0));
            return Outcome::Show("");
        }
        Some(Wish::Remove) => {
            let mut path = [0; PATH_CAP];
            let have = mgr.find(&mut sys.storage, &c.id);
            let old = have.as_ref().and_then(|(_, t)| t.path(&mut path));
            return if old.is_some_and(|p| sys.storage.remove(p).is_ok()) { Outcome::Rescan("Deleted") } else { Outcome::Show("Card error") };
        }
        None => {}
    }
    match work {
        Work::None => Outcome::Nothing,
        Work::App(job) => {
            sys.touch();
            let step = job.step(&mut sys.storage, &mut sys.platform);
            let end = match step {
                Step::Loading(_) | Step::Checking => {
                    let moved = c.step != Some(step);
                    c.step = Some(step);
                    return if moved { Outcome::Progress } else { Outcome::Nothing };
                }
                Step::Done => Outcome::Rescan("Installed"),
                Step::Failed(p) => Outcome::Show(says(p)),
            };
            (*work, c.step) = (Work::None, None);
            end
        }
        Work::File(fetch) => {
            sys.touch();
            let Some(end) = fetch.step(&mut sys.storage, &mut sys.platform) else { return Outcome::Nothing };
            let icons = fetch.icons;
            *work = Work::None;
            if icons {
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
            let len = if end.is_ok() { read_list(&mut sys.storage, &file(PART)) } else { 0 };
            if len == 0 {
                c.len = read_list(&mut sys.storage, &file(saved));
                return no_list(c, end.err().unwrap_or(Problem::Damaged));
            }
            c.len = len;
            keep(&mut sys.storage, saved);
            if let Some(l) = list(len) {
                clean(&mut sys.storage, &l);
                c.icons = read_icons(sys, &l);
                if !c.icons {
                    *work = Fetch::start(&mut sys.platform, source, "icons.bin");
                }
            }
            Outcome::Show("")
        }
    }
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
    Outcome::Show(match p {
        _ if c.len == 0 => "",
        Problem::Network => "No connection, the list may be old",
        _ => c.trouble,
    })
}
