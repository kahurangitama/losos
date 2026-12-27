#![cfg_attr(not(test), no_std)]
//! Web browser: pages over the phone's own internet connection, and HTML files in `/www` on the card.
//!
//! `html` reads tags, `css` the simple rules, `layout` puts everything in its place; here is what is fetched, shown and chosen.

mod css;
mod encoding;
mod html;
mod icon;
mod layout;
mod sites;
mod url;
mod view;

use core::{fmt, fmt::Write, mem::MaybeUninit, str};
use icon::{Icon, SIDE};
use layout::{Act, Kind, Page, Sort, State, Widths, TALLEST, WIDEST};
use sc_image::{decode_on, Mode, Scratch};
use sc_sdk::ui::Ui;
use sc_sdk::{key, net, Sys, SysApi, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};
use sites::{Sites, FILE};
use url::{Address, HOME};
use view::{ask, choose, Screen, VIEW};

/// Raw page; what is longer is cut off.
const SOURCE: usize = 256 * 1024;
const HISTORY: usize = 16;
/// A site that sends us on more often than this never lets us in.
const MOVES: u8 = 6;
/// Largest picture file.
const FETCH: usize = 128 * 1024;
const _: () = assert!(FILE <= FETCH);
/// Pictures in memory; those far from the screen give their place away.
const SLOTS: usize = 4;
const PIXELS: usize = (WIDEST * TALLEST) as usize;
const NOBODY: u16 = u16::MAX;
/// Fields with something typed in.
const TYPED: usize = 6;
const LONGEST: usize = 160;
const CONFIG: &str = "/BROWSER.DAT";
/// One press of Down where there is no link.
const STEP: i32 = 72;

static mut UKRAINIAN: bool = false;

pub(crate) fn tr(en: &'static str, uk: &'static str) -> &'static str {
    // SAFETY: single-threaded, set once at the start.
    if unsafe { UKRAINIAN } { uk } else { en }
}

/// A short text put together; what does not fit is left out.
pub(crate) struct Line {
    text: [u8; 200],
    len: usize,
}
impl Line {
    pub fn new(args: fmt::Arguments) -> Self {
        let mut l = Self { text: [0; 200], len: 0 };
        let _ = l.write_fmt(args);
        l
    }
    pub fn text(&self) -> &str {
        str::from_utf8(&self.text[..self.len]).unwrap_or("")
    }
}
impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut n = s.len().min(self.text.len() - self.len);
        while !s.is_char_boundary(n) {
            n -= 1;
        }
        self.text[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

/// What is being fetched.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Job {
    None,
    Page,
    Icon,
    Picture(u16),
}

/// What there is to say about the page.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Status {
    None,
    /// The user stopped it, or it was too long: what is there is shown.
    Part,
    Problem(i32),
    Say(&'static str, &'static str),
}

/// What `Browser::go` met.
#[derive(PartialEq)]
enum Way {
    Open,
    /// Not encrypted, and the user has not been asked yet.
    Bare,
}

struct Typed {
    field: u16,
    text: [u8; LONGEST],
    len: usize,
}

pub(crate) struct Browser {
    source: [u8; SOURCE],
    len: usize,
    /// How much of the source the page on the screen was made of.
    laid: usize,
    pub page: Page,
    widths: Widths,
    /// The page on the screen; `row` is how far it is scrolled.
    pub here: Address,
    past: [Address; HISTORY],
    pub depth: usize,
    moves: u8,
    pub status: Status,
    job: Job,
    /// Where the icon or the picture of the job is.
    from: Address,
    file: [u8; FETCH],
    got: usize,
    scratch: Scratch,
    slots: [[u16; PIXELS]; SLOTS],
    owner: [u16; SLOTS],
    pub sites: Sites,
    /// They have a new icon, which is not on the card yet.
    unsaved: bool,
    /// Of the page, on white.
    icon: Icon,
    pub small: Option<[u16; SIDE * SIDE / 4]>,
    icon_asked: bool,
    typed: [Typed; TYPED],
    /// What is chosen on the page; 0 = nothing.
    pub focus: u16,
    /// On the home screen: 0 the line for the address, then the sites, then the card.
    pub tile: usize,
    /// Servers the user goes to although nothing is encrypted there.
    allowed: [u32; 8],
}

impl Browser {
    /// Everything begins as zeroes (`BROWSER`); this sets what is not 0 then.
    fn begin(&mut self) {
        self.page.clear();
        (self.status, self.job, self.small) = (Status::None, Job::None, None);
        self.owner = [NOBODY; SLOTS];
        self.typed.iter_mut().for_each(|t| t.field = NOBODY);
        (self.depth, self.focus, self.tile, self.unsaved) = (0, 0, 1, false);
        self.allowed = [0; 8];
    }

    pub fn text(&self) -> &str {
        str::from_utf8(&self.source[..self.laid]).unwrap_or("")
    }

    pub fn loading(&self) -> bool {
        self.job == Job::Page
    }

    /// KiB of the page so far.
    pub fn kib(&self) -> usize {
        self.len / 1024
    }

    // ---- the favourites on the card

    fn load_sites(&mut self, sys: &Sys) {
        let n = sys.read_file(CONFIG, 0, &mut self.file).unwrap_or(0);
        if !self.sites.read(&self.file[..n]) {
            self.sites.first();
        }
    }

    /// False if the card does not take it. A download of a picture ends.
    fn keep_sites(&mut self, sys: &Sys) -> bool {
        if matches!(self.job, Job::Icon | Job::Picture(_)) {
            sys.net_stop();
            self.job = Job::None;
        }
        self.unsaved = false;
        let n = self.sites.write(&mut self.file);
        sys.write_file(CONFIG, &self.file[..n])
    }

    // ---- going to pages

    fn allow(&mut self, a: &Address) {
        self.allowed.rotate_right(1);
        self.allowed[0] = css::hash(a.host());
    }

    fn bare(&self, a: &Address) -> bool {
        a.web() && !a.secure() && !self.allowed.contains(&css::hash(a.host()))
    }

    /// Show `to`; pages of the net come later, with `more`.
    fn open(&mut self, sys: &Sys, ui: Ui, to: Address) -> Way {
        sys.net_stop();
        self.job = Job::None;
        if self.unsaved && to.home() {
            self.keep_sites(sys);
        }
        self.moves = 0;
        self.here = to;
        self.start(sys, ui)
    }

    fn start(&mut self, sys: &Sys, ui: Ui) -> Way {
        self.page.clear();
        (self.len, self.laid, self.focus) = (0, 0, 0);
        self.owner = [NOBODY; SLOTS];
        self.typed.iter_mut().for_each(|t| t.field = NOBODY);
        self.status = Status::None;
        (self.small, self.icon_asked) = (None, false);
        if self.bare(&self.here) {
            return Way::Bare;
        }
        if self.here.web() {
            if let Some(s) = self.sites.of_host(self.here.host()) {
                self.icon = s.icon;
                self.shrink();
                self.icon_asked = true;
            }
            match sys.net_get(self.here.text()) {
                Ok(()) => self.job = Job::Page,
                Err(e) => self.status = Status::Problem(e),
            }
        } else if self.here.folder() {
            self.folder(sys);
            self.show(ui, true);
        } else if !self.here.home() {
            while self.len < SOURCE {
                match sys.read_file(self.here.text(), self.len as u32, &mut self.source[self.len..]) {
                    Some(0) => break,
                    Some(n) => self.len += n,
                    None => {
                        self.status = Status::Say("Cannot open the page", "Не вдалося відкрити сторінку");
                        return Way::Open;
                    }
                }
            }
            self.show(ui, true);
        }
        Way::Open
    }

    fn shrink(&mut self) {
        let mut small = [0; SIDE * SIDE / 4];
        icon::half(&self.icon, &mut small);
        self.small = Some(small);
    }

    /// A folder as a page of links.
    fn folder(&mut self, sys: &Sys) {
        let dir = self.here;
        let mut out = Out { to: &mut self.source, len: 0 };
        let _ = out.write_str("<title>/www</title>");
        let mut any = false;
        sys.dir_each(dir.text().trim_end_matches('/'), |name, _, folder| {
            let Ok(name) = str::from_utf8(name) else { return };
            if !(folder || url::is_html(name)) || name.starts_with('.') || name.contains(['/', '\\', ':']) {
                return;
            }
            any = true;
            let _ = out.write_str("<p><a href=\"");
            for b in name.bytes() {
                let _ = if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') { write!(out, "{}", b as char) } else { write!(out, "%{b:02X}") };
            }
            let _ = out.write_str(if folder { "/\">" } else { "\">" });
            for c in name.chars() {
                let _ = match c {
                    '<' => out.write_str("&lt;"),
                    '&' => out.write_str("&amp;"),
                    c => out.write_char(c),
                };
            }
            let _ = out.write_str(if folder { "/</a>" } else { "</a>" });
        });
        if !any {
            let _ = out.write_str(tr("<p>Put HTML files into the folder www on the card.", "<p>Покладіть HTML-файли в папку www на картці."));
        }
        self.len = out.len;
    }

    /// Lay out what has come. `whole`: nothing more will.
    fn show(&mut self, ui: Ui, whole: bool) {
        let mut cut = false;
        if whole {
            (self.len, cut) = encoding::to_utf8(&mut self.source, self.len);
        }
        self.laid = match str::from_utf8(&self.source[..self.len]) {
            Ok(_) => self.len,
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            // another alphabet: it is turned when all of it is there
            Err(_) => return,
        };
        self.lay(ui);
        if !whole {
            return;
        }
        if self.status != Status::Part {
            self.status = if cut || self.page.full || self.len == SOURCE {
                Status::Part
            } else if self.page.is_empty() {
                Status::Say("No text on this page", "На цій сторінці немає тексту")
            } else {
                Status::None
            };
        }
    }

    fn lay(&mut self, ui: Ui) {
        let source = str::from_utf8(&self.source[..self.laid]).unwrap_or("");
        self.page.lay(source, &view::OfSystem(ui), &mut self.widths);
        self.scroll(0);
    }

    // ---- the net

    /// Take what has come. True if something changed.
    fn more(&mut self, sys: &Sys, ui: Ui) -> bool {
        for _ in 0..32 {
            let page = self.job == Job::Page;
            let to = if page { &mut self.source[self.len..] } else { &mut self.file[self.got..] };
            if to.is_empty() {
                if page {
                    self.stop(sys, ui);
                } else {
                    sys.net_stop();
                    self.failed();
                }
                return true;
            }
            match sys.net_poll(to) {
                Ok(0) => return false,
                Ok(n) if page => {
                    self.len += n;
                    // something to read while the rest is on its way
                    let next = if self.laid == 0 { 12 * 1024 } else { self.laid * 3 };
                    if self.len >= next {
                        self.show(ui, false);
                        return true;
                    }
                }
                Ok(n) => self.got += n,
                Err(net::END) if page => {
                    self.job = Job::None;
                    self.show(ui, true);
                    self.to_main();
                    return true;
                }
                Err(net::END) => {
                    self.finished(ui);
                    return true;
                }
                Err(net::MOVED) => return self.moved(sys, ui),
                Err(e) if page => {
                    self.job = Job::None;
                    // most of a page is better than none
                    if e == net::BROKEN && self.len > 0 {
                        self.stop(sys, ui);
                    } else {
                        self.status = Status::Problem(e);
                    }
                    return true;
                }
                Err(_) => {
                    self.failed();
                    return true;
                }
            }
        }
        false
    }

    fn moved(&mut self, sys: &Sys, ui: Ui) -> bool {
        self.moves += 1;
        let page = self.job == Job::Page;
        let (base, place) = if page { (&self.here, &self.source[..self.len]) } else { (&self.from, &self.file[..self.got]) };
        let to = str::from_utf8(place).ok().and_then(|to| url::follow(base, to)).filter(|_| self.moves <= MOVES);
        let job = core::mem::replace(&mut self.job, Job::None);
        match to {
            Some(mut to) if page => {
                to.row = self.here.row;
                self.here = to;
                if self.start(sys, ui) == Way::Bare {
                    self.status = Status::Problem(BARE);
                }
            }
            None if page => self.status = Status::Say("The site leads nowhere", "Сайт нікуди не веде"),
            Some(to) => {
                self.job = job;
                if !self.fetch(sys, to) {
                    self.failed();
                }
            }
            None => {
                self.job = job;
                self.failed();
            }
        }
        true
    }

    /// Start to load a picture for `job`. What belongs to an encrypted page must be encrypted too.
    fn fetch(&mut self, sys: &Sys, from: Address) -> bool {
        let from = if self.here.secure() && !from.secure() { from.other_scheme(true) } else { Some(from) };
        self.got = 0;
        from.is_some_and(|f| {
            self.from = f;
            sys.net_picture(f.text()).is_ok()
        })
    }

    /// The next thing the page on the screen lacks: its icon, then the pictures near what is seen.
    fn next_job(&mut self, sys: &Sys) {
        if self.job != Job::None || !self.here.web() || self.page.is_empty() {
            return;
        }
        self.moves = 0;
        if !self.icon_asked {
            self.icon_asked = true;
            let at = self.page.icon;
            let mut plain = [0; url::MAX];
            let named = html::decode_href(html::cut(self.text(), at), &mut plain).filter(|h| !h.is_empty());
            let to = url::follow(&self.here, named.unwrap_or("/favicon.ico"));
            self.job = Job::Icon;
            if to.is_some_and(|to| self.fetch(sys, to)) {
                return;
            }
            self.job = Job::None;
        }
        while self.sites.pictures && self.job == Job::None {
            let (top, end) = (self.here.row as i32 - 40, self.here.row as i32 + 2 * VIEW);
            let missing = self.page.shapes().iter().find_map(|s| match s.kind {
                Kind::Picture(n) if s.y + s.h > top && s.y < end && !self.owner.contains(&n) && self.page.pictures[n as usize].state != State::Failed => Some(n),
                _ => None,
            });
            let Some(n) = missing else { return };
            // no place that nothing near needs
            if self.free_slot().is_none() {
                return;
            }
            let mut plain = [0; url::MAX];
            let to = html::decode_href(html::cut(self.text(), self.page.pictures[n as usize].address), &mut plain).and_then(|h| url::follow(&self.here, h));
            self.job = Job::Picture(n);
            if !to.is_some_and(|to| self.fetch(sys, to)) {
                self.failed();
            }
        }
    }

    /// A place for a picture: an empty one, or that of the picture farthest from the screen.
    fn free_slot(&self) -> Option<usize> {
        if let Some(i) = self.owner.iter().position(|&o| o == NOBODY) {
            return Some(i);
        }
        let middle = self.here.row as i32 + VIEW / 2;
        let far = |n: u16| self.page.shapes().iter().find(|s| s.kind == Kind::Picture(n)).map_or(i32::MAX, |s| (s.y + s.h / 2 - middle).abs());
        (0..SLOTS).max_by_key(|&i| far(self.owner[i])).filter(|&i| far(self.owner[i]) > VIEW * 2)
    }

    /// The picture or icon did not come, or is none.
    fn failed(&mut self) {
        if let Job::Picture(n) = core::mem::replace(&mut self.job, Job::None) {
            // its words come when the page is laid out the next time
            self.page.pictures[n as usize].state = State::Failed;
        }
    }

    fn finished(&mut self, ui: Ui) {
        let file = &self.file[..self.got];
        match self.job {
            Job::Icon => {
                self.job = Job::None;
                if icon::decode(file, 0xffff, &mut self.icon, &mut self.scratch) {
                    self.shrink();
                    let here = self.here;
                    self.unsaved |= self.sites.set_icon(here.host(), &self.icon);
                }
            }
            Job::Picture(n) => {
                let Some((w, h)) = sc_image::size(&mut &file[..]) else { return self.failed() };
                let p = &mut self.page.pictures[n as usize];
                let fresh = p.real == (0, 0);
                p.real = (w as u16, h as u16);
                if fresh {
                    self.make_room(ui, n);
                }
                let place = self.page.shapes().iter().find(|s| s.kind == Kind::Picture(n)).map(|s| (s.w as usize, s.h as usize));
                let slot = self.free_slot();
                let (Some((w, h)), Some(slot)) = (place, slot) else { return self.failed() };
                let ground = view::rgb565(self.page.ground);
                self.owner[slot] = NOBODY;
                let mut file = &self.file[..self.got];
                if w * h <= PIXELS && decode_on(&mut file, Mode::Whole, w, h, ground, &mut self.slots[slot][..w * h], &mut self.scratch) {
                    self.owner[slot] = n;
                    self.page.pictures[n as usize].state = State::Shown;
                    self.job = Job::None;
                } else {
                    self.failed();
                }
            }
            _ => {}
        }
    }

    /// The size of a picture is known now: the page may have been laid out with another one.
    fn make_room(&mut self, ui: Ui, n: u16) {
        let top = self.here.row as i32;
        let bottom = |b: &Self| b.page.shapes().iter().find(|s| s.kind == Kind::Picture(n)).map_or(0, |s| s.y + s.h);
        let before = bottom(self);
        if !self.page.make_room(n) {
            self.lay_again(ui);
        } else if before <= top {
            // it is above: what the user reads moved with all the rest
            self.scroll(bottom(self) - before);
        }
    }

    /// Something has another size now: what the user reads stays where it is.
    fn lay_again(&mut self, ui: Ui) {
        let top = self.here.row as i32;
        let first = self.page.runs().iter().position(|r| r.y >= top);
        let (count, y) = (self.page.runs().len(), first.map(|i| self.page.runs()[i].y));
        self.lay(ui);
        if let (Some(i), Some(y)) = (first.filter(|_| self.page.runs().len() == count), y) {
            self.scroll(self.page.runs()[i].y - y);
        }
    }

    /// Begin at the text. Coming back, the place is known.
    fn to_main(&mut self) {
        // only where the menus fill a screen
        if self.here.row == 0 && self.page.main() > VIEW {
            self.scroll(self.page.main() - 4);
        }
    }

    /// Be content with what is there.
    fn stop(&mut self, sys: &Sys, ui: Ui) {
        sys.net_stop();
        self.job = Job::None;
        self.status = Status::Part;
        self.show(ui, true);
        self.to_main();
        if self.page.is_empty() {
            self.status = Status::Say("Stopped", "Зупинено");
        }
    }

    fn remember(&mut self) {
        if self.depth == HISTORY {
            self.past.copy_within(1.., 0);
            self.depth -= 1;
        }
        self.past[self.depth] = self.here;
        self.depth += 1;
    }

    // ---- moving about

    fn lowest(&self) -> i32 {
        (self.page.high - VIEW).max(0)
    }

    fn scroll(&mut self, by: i32) {
        self.here.row = (self.here.row as i32 + by).clamp(0, self.lowest()) as usize;
    }

    fn seen(&self, n: u16) -> bool {
        let top = self.here.row as i32;
        self.page.reach(n).is_some_and(|(a, b)| b > top + 4 && a < top + VIEW - 4)
    }

    /// Down or up: the next link in sight, or a bit of the page.
    fn step(&mut self, down: bool) {
        let top = self.here.row as i32;
        let acts = self.page.acts();
        let sight = |b: &Self, n: u16| b.page.reach(n).filter(|r| r.1 > top && r.0 < top + VIEW);
        let next = if self.focus != 0 && self.seen(self.focus) {
            let n = if down { self.focus + 1 } else { self.focus - 1 };
            (1..=acts).contains(&n).then_some(n)
        } else if down {
            (1..=acts).find(|&n| sight(self, n).is_some())
        } else {
            (1..=acts).rev().find(|&n| sight(self, n).is_some())
        };
        match next.and_then(|n| Some((n, self.page.reach(n)?))) {
            // it may take a small move to see all of it
            Some((n, (a, b))) if a >= top - STEP && b <= top + VIEW + STEP => {
                self.focus = n;
                if a < top {
                    self.scroll(a - top - 8);
                } else if b > top + VIEW - 4 {
                    self.scroll(b - (top + VIEW) + 10);
                }
            }
            _ => {
                self.scroll(if down { STEP } else { -STEP });
                let seen = self.focus != 0 && self.seen(self.focus);
                if !seen {
                    self.focus = 0;
                }
            }
        }
    }

    // ---- forms

    /// What stands in a field: typed, or from the page.
    pub fn answer<'a>(&'a self, field: u16, plain: &'a mut [u8; LONGEST]) -> &'a str {
        match self.typed.iter().find(|t| t.field == field) {
            Some(t) => str::from_utf8(&t.text[..t.len]).unwrap_or(""),
            None => html::beginning(html::cut(self.text(), self.page.fields[field as usize].value), plain),
        }
    }

    /// The address a form leads to when it is sent with this button.
    fn send(&self, button: u16) -> Option<Address> {
        let form = self.page.fields.get(button as usize)?.form;
        let f = self.page.forms.get(form as usize).filter(|f| f.get)?;
        let mut plain = [0; url::MAX];
        let action = html::decode_href(html::cut(self.text(), f.address), &mut plain)?;
        let base = if action.is_empty() { self.here } else { url::follow(&self.here, action)? };
        let mut to = url::without_query(&base);
        for (i, field) in self.page.fields[..self.page.nfields].iter().enumerate().filter(|(_, x)| x.form == form) {
            let used = match field.sort {
                Sort::Text | Sort::Hidden => true,
                Sort::Tick => field.on,
                Sort::Button => i == button as usize,
            };
            let mut name = [0; LONGEST];
            let name = html::beginning(html::cut(self.text(), field.name), &mut name);
            if used && !name.is_empty() {
                url::add_answer(&mut to, name, self.answer(i as u16, &mut [0; LONGEST]))?;
            }
        }
        Some(to)
    }

    /// The button that sends the form of a field, or the field itself if there is none.
    fn button_of(&self, field: u16) -> u16 {
        let form = self.page.fields[field as usize].form;
        self.page.fields[..self.page.nfields].iter().position(|f| f.form == form && f.sort == Sort::Button).map_or(field, |i| i as u16)
    }

    pub fn picture(&self, n: u16) -> Option<&[u16]> {
        self.owner.iter().position(|&o| o == n).map(|i| &self.slots[i][..])
    }
}

/// `Status::Problem`: a site sent us to a page without encryption.
pub(crate) const BARE: i32 = -99_999;

/// Writes into the source; what does not fit is left out.
struct Out<'a> {
    to: &'a mut [u8],
    len: usize,
}
impl Write for Out<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.to.get_mut(self.len..self.len + s.len()).ok_or(fmt::Error)?.copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}

/// The OS asked the app to end.
pub(crate) struct Quit;

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Address,
    Home,
    Again,
    Keep,
    Forget,
    Pictures,
    Open,
    Rename,
    Before,
    After,
}

struct App<'a> {
    sys: &'a Sys<'a>,
    ui: Ui,
    b: &'static mut Browser,
    screen: Screen,
}

impl App<'_> {
    /// Go to `to`, asking first if nothing is encrypted there.
    fn go(&mut self, to: Address, remember: bool) -> Result<(), Quit> {
        let mut to = to;
        if self.b.bare(&to) {
            match view::warn(self.sys, self.ui, &to)? {
                view::Bare::Back => return Ok(()),
                view::Bare::Secure => match to.other_scheme(true) {
                    Some(a) => to = a,
                    None => return Ok(()),
                },
                view::Bare::Open => self.b.allow(&to),
            }
        }
        if remember {
            self.b.remember();
        }
        self.b.open(self.sys, self.ui, to);
        Ok(())
    }

    /// After a site sent us to a page without encryption.
    fn sent_on(&mut self) -> Result<(), Quit> {
        let to = self.b.here;
        self.b.status = Status::None;
        match view::warn(self.sys, self.ui, &to)? {
            view::Bare::Open => {
                self.b.allow(&to);
                self.b.open(self.sys, self.ui, to);
            }
            view::Bare::Secure => {
                if let Some(a) = to.other_scheme(true) {
                    self.b.open(self.sys, self.ui, a);
                }
            }
            view::Bare::Back => self.back(),
        }
        Ok(())
    }

    fn back(&mut self) {
        if self.b.depth > 0 {
            self.b.depth -= 1;
            let to = self.b.past[self.b.depth];
            // where the user has been, they may go again
            if to.web() && !to.secure() {
                self.b.allow(&to);
            }
            self.b.open(self.sys, self.ui, to);
        }
    }

    fn home(&mut self) {
        if let Some(h) = Address::new(HOME) {
            self.b.depth = 0;
            self.b.open(self.sys, self.ui, h);
        }
    }

    fn type_address(&mut self) -> Result<(), Quit> {
        let mut text = [0; LONGEST];
        let old = if self.b.here.web() { self.b.here.text() } else { "" };
        let mut b = [0; url::MAX];
        b[..old.len()].copy_from_slice(old.as_bytes());
        let old = str::from_utf8(&b[..old.len()]).unwrap_or("");
        let mut to = None;
        let done = ask(self.sys, self.ui, tr("Address or search", "Адреса або пошук"), if old.len() < LONGEST { old } else { "" }, &mut text, &mut |t| {
            to = url::typed(t);
            if to.is_none() { Some(tr("Not a good address", "Адреса неправильна")) } else { None }
        })?;
        match to.filter(|_| done.is_some()) {
            Some(to) => self.go(to, true),
            None => Ok(()),
        }
    }

    fn saved(&mut self, yes: &'static str, uk: &'static str) {
        let ok = self.b.keep_sites(self.sys);
        self.screen.toast(if ok { tr(yes, uk) } else { tr("Not saved: check the card", "Не збережено: перевірте картку") });
    }

    fn keep(&mut self) {
        let mut name = [0; 48];
        let title = self.b.page.title(self.b.text(), &mut name);
        let host = self.b.here.host();
        let name = if title.is_empty() { host.strip_prefix("www.").unwrap_or(host) } else { title };
        if self.b.sites.add(self.b.here.text(), name).is_none() {
            return self.screen.toast(tr("No room for more", "Більше не вміщується"));
        }
        if self.b.small.is_some() {
            let (host, icon) = (self.b.here, self.b.icon);
            self.b.sites.set_icon(host.host(), &icon);
        }
        self.saved("Added to favourites", "Додано в обране");
    }

    fn menu(&mut self) -> Result<(), Quit> {
        let home = self.b.here.home();
        let site = self.b.tile.checked_sub(1).filter(|&i| home && i < self.b.sites.all().len());
        let known = self.b.sites.find(self.b.here.text());
        let web = self.b.here.web();
        let all = [
            (Item::Open, tr("Open", "Відкрити"), site.is_some()),
            (Item::Rename, tr("Rename", "Перейменувати"), site.is_some()),
            (Item::Before, tr("Move forward", "Пересунути вперед"), site.is_some_and(|i| i > 0)),
            (Item::After, tr("Move back", "Пересунути назад"), site.is_some_and(|i| i + 1 < self.b.sites.all().len())),
            (Item::Address, tr("Address or search", "Адреса або пошук"), true),
            (Item::Keep, tr("Add to favourites", "Додати в обране"), web && known.is_none()),
            (Item::Forget, tr("Remove from favourites", "Прибрати з обраного"), web && known.is_some() || site.is_some()),
            (Item::Home, tr("Home", "Головна"), !home),
            (Item::Again, tr("Load again", "Оновити"), !home),
            (Item::Pictures, if self.b.sites.pictures { tr("Pictures: on", "Картинки: увімкнено") } else { tr("Pictures: off", "Картинки: вимкнено") }, true),
        ];
        let mut items = [(Item::Open, ""); 10];
        let mut n = 0;
        for (item, text, _) in all.into_iter().filter(|a| a.2) {
            items[n] = (item, text);
            n += 1;
        }
        let Some(chosen) = choose(self.sys, self.ui, tr("Options", "Опції"), &items[..n])? else { return Ok(()) };
        match chosen {
            Item::Open => return self.open_tile(),
            Item::Address => return self.type_address(),
            Item::Home => self.home(),
            Item::Again => {
                let here = self.b.here;
                return self.go(here, false);
            }
            Item::Keep => self.keep(),
            Item::Forget => {
                if let Some(i) = site.or(known) {
                    self.b.sites.remove(i);
                    self.b.tile = self.b.tile.min(self.b.sites.all().len());
                    self.saved("Removed", "Прибрано");
                }
            }
            Item::Pictures => {
                self.b.sites.pictures ^= true;
                self.saved("Saved", "Збережено");
            }
            Item::Rename => {
                let Some(i) = site else { return Ok(()) };
                let mut old = [0; 48];
                let n = self.b.sites.all()[i].name().len();
                old[..n].copy_from_slice(self.b.sites.all()[i].name().as_bytes());
                let mut text = [0; LONGEST];
                let empty = tr("The name is empty", "Назва порожня");
                let new = ask(self.sys, self.ui, tr("Name", "Назва"), str::from_utf8(&old[..n]).unwrap_or(""), &mut text, &mut |t| t.is_empty().then_some(empty))?;
                if let Some(new) = new {
                    self.b.sites.rename(i, new);
                    self.saved("Saved", "Збережено");
                }
            }
            Item::Before | Item::After => {
                let Some(i) = site else { return Ok(()) };
                let to = if chosen == Item::Before { i - 1 } else { i + 1 };
                self.b.sites.swap(i, to);
                self.b.tile = to + 1;
                self.saved("Saved", "Збережено");
            }
        }
        Ok(())
    }

    fn open_tile(&mut self) -> Result<(), Quit> {
        let to = match self.b.tile {
            0 => return self.type_address(),
            i => self.b.sites.all().get(i - 1).map_or(url::ROOT, |s| s.address()),
        };
        match Address::new(to) {
            Some(to) => self.go(to, true),
            None => Ok(()),
        }
    }

    fn home_key(&mut self, k: u16) -> Result<(), Quit> {
        let n = self.b.sites.all().len() + 1;
        let t = self.b.tile;
        self.b.tile = match (k, t) {
            (key::DOWN, 0) => 1,
            (key::DOWN, _) if t + 3 <= n => t + 3,
            // the row below may be shorter
            (key::DOWN, _) if (t - 1) / 3 < (n - 1) / 3 => n,
            (key::UP, 0..=3) => 0,
            (key::UP, _) => t - 3,
            (key::RIGHT, _) => (t + 1).min(n),
            (key::LEFT, _) => t.saturating_sub(1),
            (key::OK, _) => return self.open_tile(),
            (key::DIGIT0..=25, _) if (1..=n).contains(&((k - key::DIGIT0) as usize)) => {
                self.b.tile = (k - key::DIGIT0) as usize;
                return self.open_tile();
            }
            _ => t,
        };
        Ok(())
    }

    fn activate(&mut self) -> Result<(), Quit> {
        const CANNOT: (&str, &str) = ("This link cannot be opened", "Це посилання не відкривається");
        let b = &mut *self.b;
        let Some(act) = b.page.act(b.focus).filter(|_| b.seen(b.focus)) else { return Ok(()) };
        match act {
            Act::Link(from, to) => {
                let mut plain = [0; url::MAX];
                let href = html::decode_href(html::cut(b.text(), (from, to)), &mut plain).unwrap_or("");
                // a place on this page
                if let Some(name) = href.trim().strip_prefix('#') {
                    let y = if name.is_empty() || name == "top" { Some(0) } else { b.page.mark(name) };
                    match y {
                        Some(y) => b.here.row = (y - 4).clamp(0, b.lowest()) as usize,
                        None => self.screen.toast(tr(CANNOT.0, CANNOT.1)),
                    }
                    return Ok(());
                }
                match url::follow(&b.here, href) {
                    Some(to) => return self.go(to, true),
                    None => self.screen.toast(tr(CANNOT.0, CANNOT.1)),
                }
            }
            Act::Field(n) => {
                let mut old = [0; LONGEST];
                let mut plain = [0; LONGEST];
                let now = b.answer(n, &mut plain);
                let len = now.len();
                old[..len].copy_from_slice(now.as_bytes());
                let mut text = [0; LONGEST];
                let Some(new) = ask(self.sys, self.ui, tr("Text", "Текст"), str::from_utf8(&old[..len]).unwrap_or(""), &mut text, &mut |_| None)? else { return Ok(()) };
                let at = b.typed.iter().position(|t| t.field == n).or_else(|| b.typed.iter().position(|t| t.field == NOBODY)).unwrap_or(0);
                let t = &mut b.typed[at];
                (t.field, t.len) = (n, new.len());
                t.text[..new.len()].copy_from_slice(new.as_bytes());
                // most forms ask for one thing: it is sent at once
                let button = b.button_of(n);
                let form = b.page.fields[n as usize].form;
                let texts = b.page.fields[..b.page.nfields].iter().filter(|f| f.form == form && f.sort == Sort::Text).count();
                if texts == 1 && !new.is_empty() {
                    if let Some(to) = b.send(button) {
                        return self.go(to, true);
                    }
                }
            }
            Act::Send(button) => match b.send(button) {
                Some(to) => return self.go(to, true),
                None => self.screen.toast(tr("This form cannot be sent", "Цю форму не можна надіслати")),
            },
        }
        Ok(())
    }

    /// `Ok(false)`: the user leaves.
    fn key(&mut self, k: u16) -> Result<bool, Quit> {
        let home = self.b.here.home();
        match k {
            key::SOFT_L if self.b.loading() => self.b.stop(self.sys, self.ui),
            key::SOFT_L => self.menu()?,
            key::SOFT_R if self.b.depth == 0 && home => return Ok(false),
            key::SOFT_R if self.b.depth == 0 => self.home(),
            key::SOFT_R => self.back(),
            _ if home => self.home_key(k)?,
            key::UP => self.b.step(false),
            key::DOWN => self.b.step(true),
            key::LEFT => self.b.scroll(-(VIEW - 30)),
            key::RIGHT => self.b.scroll(VIEW - 30),
            key::OK if self.b.page.is_empty() && !self.b.loading() => {
                let here = self.b.here;
                self.go(here, false)?;
            }
            key::OK => self.activate()?,
            key::STAR if self.b.here.web() && !self.b.page.is_empty() => {
                if self.b.sites.find(self.b.here.text()).is_none() {
                    self.keep();
                } else {
                    self.screen.toast(tr("Already in favourites", "Уже в обраному"));
                }
            }
            key::POUND => self.type_address()?,
            _ => {}
        }
        Ok(true)
    }

    fn run(&mut self) -> Result<(), Quit> {
        // what the screen says about a download that goes on
        let (mut dirty, mut said) = (true, (0, 0));
        // a held arrow and how long until it repeats
        let mut held: Option<(u16, u32)> = None;
        loop {
            let busy = self.b.job != Job::None;
            let now = if self.b.loading() { (self.sys.net_step(), self.b.len / 4096) } else { (0, 0) };
            if dirty || now != said {
                self.screen.draw(self.sys, self.ui, self.b, now.0);
                (dirty, said) = (false, now);
            }
            let wait = if busy { 20 } else { held.map_or(self.screen.toast_left(self.sys), |h| h.1) };
            let event = self.screen.event.take().or_else(|| self.sys.poll_event(wait));
            let k = match event {
                Some(e) if e.kind == EV_QUIT => return Err(Quit),
                Some(e) if e.kind == EV_KEY_UP => {
                    held = held.filter(|h| h.0 != e.key);
                    continue;
                }
                Some(e) if e.kind == EV_KEY_DOWN => {
                    held = matches!(e.key, key::UP | key::DOWN).then_some((e.key, if busy { 0 } else { 400 }));
                    e.key
                }
                Some(_) => continue,
                None => {
                    if busy && self.b.more(self.sys, self.ui) {
                        dirty = true;
                    }
                    if self.b.status == Status::Problem(BARE) {
                        self.sent_on()?;
                        dirty = true;
                    }
                    self.b.next_job(self.sys);
                    dirty |= self.screen.toast_over(self.sys);
                    match held {
                        Some((k, _)) if !busy => {
                            held = Some((k, 60));
                            k
                        }
                        _ => continue,
                    }
                }
            };
            if !self.key(k)? {
                return Ok(());
            }
            self.b.next_job(self.sys);
            dirty = true;
        }
    }
}

/// A system that is tried from RAM has only 1.4 MB for an app, and 90 KB of that are the code.
const _: () = assert!(size_of::<Browser>() <= 1_290_000);
/// Not in the file of the app but in memory that the system clears: it is large.
static mut BROWSER: MaybeUninit<Browser> = MaybeUninit::zeroed();

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else {
        return -1;
    };
    let Some(ui) = sys.ui().filter(|ui| ui.text_size(1, "a").is_some()) else { return -1 };
    // SAFETY: the OS runs one app at a time, and this is its only entry. All fields are numbers, arrays of them and enums whose first variant
    // is 0; `begin` gives the others their value before they are read.
    let b = unsafe {
        UKRAINIAN = sys.language() == *b"uk\0\0";
        (*(&raw mut BROWSER)).assume_init_mut()
    };
    b.begin();
    b.load_sites(&sys);
    let mut app = App { sys: &sys, ui, b, screen: Screen::new() };
    app.home();
    let _ = app.run();
    sys.net_stop();
    if app.b.unsaved {
        app.b.job = Job::None;
        app.b.keep_sites(&sys);
    }
    0
}
