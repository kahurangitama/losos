#![cfg_attr(not(test), no_std)]
//! Text browser: pages over the phone's own internet connection, and HTML files in `/www` on the card.

mod html;
mod page;
mod url;

use core::{fmt, fmt::Write, str};
use page::{Page, SOURCE};
use sc_sdk::ui::{align, font, Ui};
use sc_sdk::{key, net, Sys, SysApi, EV_KEY_DOWN, EV_QUIT};
use url::{Address, HOME};

const VISIBLE: usize = 14;
const HISTORY: usize = 16;
const TYPED: usize = 200;
/// A site that sends us on more often than this never lets us in.
const MOVES: u8 = 6;

const START: &str = "<title>Browser</title>\
<p>Address opens a site or searches for words.</p>\
<p><a href='https://uk.wikipedia.org/'>Вікіпедія</a><br>\
<a href='https://www.pravda.com.ua/'>Українська правда</a><br>\
<a href='https://www.bbc.com/ukrainian'>BBC Україна</a><br>\
<a href='https://dou.ua/'>DOU</a><br>\
<a href='https://text.npr.org/'>NPR (text only)</a><br>\
<a href='https://news.ycombinator.com/'>Hacker News</a></p>\
<p><a href='/www/'>Pages on the card</a></p>";

struct Line {
    text: [u8; 96],
    len: usize,
}
impl Line {
    fn new(args: fmt::Arguments) -> Self {
        let mut l = Self { text: [0; 96], len: 0 };
        let _ = l.write_fmt(args);
        l
    }
    fn text(&self) -> &str {
        str::from_utf8(&self.text[..self.len]).unwrap_or("")
    }
}
impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let to = self.text.get_mut(self.len..self.len + s.len()).ok_or(fmt::Error)?;
        to.copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    None,
    Loading,
    /// The user stopped it, or it was too long: what is there is shown.
    Part,
    NotALink,
    Problem(i32),
    Say(&'static str),
}

fn problem(code: i32) -> Line {
    let text = match code {
        net::BROKEN => "No connection to the site",
        net::DATE => "Set the date of the phone first",
        net::UNTRUSTED => "The site cannot prove who it is",
        net::BAD_ADDRESS => "Not a good address",
        net::OFF => "Mobile network is off, see Settings",
        net::DENIED => "Browser may not use the internet",
        net::UNSUPPORTED => "This system has no internet for apps",
        -1404 => "No such page (404)",
        -1415 => "Not a text page",
        net::ANSWER => "The site answers in an unknown way",
        c if c < net::ANSWER => return Line::new(format_args!("The site answers: error {}", net::ANSWER - c)),
        _ => "Cannot open page",
    };
    Line::new(format_args!("{text}"))
}

struct Browser {
    source: [u8; SOURCE],
    len: usize,
    page: Page,
    here: Address,
    past: [Address; HISTORY],
    depth: usize,
    moves: u8,
    status: Status,
    /// What the download waits for, `net::STEP_*`.
    step: u32,
}

impl Browser {
    const fn new() -> Self {
        Self { source: [0; SOURCE], len: 0, page: Page::new(), here: Address::EMPTY, past: [Address::EMPTY; HISTORY], depth: 0, moves: 0, status: Status::None, step: 0 }
    }

    fn text(&self) -> &str {
        str::from_utf8(&self.source[..self.len]).unwrap_or("")
    }

    /// Go to `to`; pages of the net come later, with `more`.
    fn open(&mut self, sys: &Sys, to: Address) {
        sys.net_stop();
        self.here = to;
        self.moves = 0;
        self.start(sys);
    }

    fn start(&mut self, sys: &Sys) {
        self.page.clear();
        self.len = 0;
        self.status = Status::None;
        if self.here.home() {
            self.source[..START.len()].copy_from_slice(START.as_bytes());
            self.len = START.len();
            self.show();
        } else if self.here.web() {
            self.status = match sys.net_get(self.here.text()) {
                Ok(()) => Status::Loading,
                Err(e) => Status::Problem(e),
            };
        } else if self.here.folder() {
            self.folder(sys);
        } else {
            while self.len < SOURCE {
                match sys.read_file(self.here.text(), self.len as u32, &mut self.source[self.len..]) {
                    Some(0) => break,
                    Some(n) => self.len += n,
                    None => {
                        self.status = Status::Say("Cannot open page");
                        return;
                    }
                }
            }
            self.show();
        }
    }

    fn folder(&mut self, sys: &Sys) {
        let dir = self.here;
        sys.dir_each(dir.text().trim_end_matches('/'), |name, _, folder| {
            let Ok(name) = str::from_utf8(name) else { return };
            if !(folder || url::is_html(name)) || matches!(name, "" | "." | "..") || name.contains(['/', '\\']) {
                return;
            }
            let end = self.len + name.len();
            let Some(to) = self.source.get_mut(self.len..=end) else { return };
            to[..name.len()].copy_from_slice(name.as_bytes());
            to[name.len()] = if folder { b'/' } else { 0 };
            self.page.entry(name, self.len..end);
            self.len = end + 1;
        });
        if self.page.rows().is_empty() {
            self.status = Status::Say("Put HTML files in /www");
        }
    }

    /// The address behind a row.
    fn target(&self, row: usize) -> Option<Address> {
        let range = self.page.rows().get(row)?.target()?;
        if self.here.folder() {
            // names, not addresses; a `/` behind the name tells a folder
            let folder = self.source.get(range.end) == Some(&b'/');
            let mut to = self.here;
            to.row = 0;
            to.append(self.text().get(range)?)?;
            if folder {
                to.append("/")?;
            }
            return Some(to);
        }
        let mut plain = [0; url::MAX];
        url::follow(&self.here, html::decode_href(self.text().get(range)?, &mut plain)?)
    }

    /// Turn what has come into rows.
    fn show(&mut self) {
        let (len, cut) = page::to_utf8(&mut self.source, self.len);
        self.len = len;
        self.page.read(str::from_utf8(&self.source[..len]).unwrap_or(""));
        if self.status != Status::Part {
            let part = cut || self.page.cut || len == SOURCE;
            self.status = if part { Status::Part } else if self.page.rows().is_empty() { Status::Say("No text on this page") } else { Status::None };
        }
    }

    /// Take what has come from the net. True if the page or its state changed.
    fn more(&mut self, sys: &Sys) -> bool {
        for _ in 0..32 {
            if self.len == SOURCE {
                self.stop(sys);
                return true;
            }
            match sys.net_poll(&mut self.source[self.len..]) {
                Ok(0) => return false,
                Ok(n) => self.len += n,
                Err(net::END) => {
                    self.show();
                    self.to_main();
                    return true;
                }
                Err(net::MOVED) => {
                    let to = str::from_utf8(&self.source[..self.len]).ok().and_then(|to| url::follow(&self.here, to));
                    self.moves += 1;
                    match to {
                        Some(to) if self.moves <= MOVES => {
                            self.here = to;
                            self.start(sys);
                        }
                        _ => self.status = Status::Say("The site leads nowhere"),
                    }
                    return true;
                }
                // most of a page is better than none
                Err(net::BROKEN) if self.len > 0 => {
                    self.stop(sys);
                    return true;
                }
                Err(e) => {
                    self.status = Status::Problem(e);
                    return true;
                }
            }
        }
        false
    }

    /// Begin at the text. Coming back, the row is known.
    fn to_main(&mut self) {
        if self.here.row == 0 {
            self.here.row = self.page.main() / VISIBLE * VISIBLE;
        }
    }

    /// Be content with what is there.
    fn stop(&mut self, sys: &Sys) {
        sys.net_stop();
        self.status = Status::Part;
        self.show();
        self.to_main();
        if self.page.rows().is_empty() {
            self.status = Status::Say("Stopped");
        }
    }

    fn visit(&mut self, sys: &Sys, to: Address) {
        if self.depth == HISTORY {
            self.past.copy_within(1.., 0);
            self.depth -= 1;
        }
        self.past[self.depth] = self.here;
        self.depth += 1;
        self.open(sys, to);
    }

    /// Down: the next link on this screen, or the next screen.
    fn down(&mut self) {
        let (rows, row) = (self.page.rows(), self.here.row);
        let next = (row / VISIBLE + 1) * VISIBLE;
        let here = rows.get(row).and_then(|r| r.target());
        let link = (row + 1..next.min(rows.len())).find(|&i| rows[i].target().is_some_and(|t| Some(t) != here));
        if let Some(to) = link.or((next < rows.len()).then_some(next)) {
            self.here.row = to;
        }
    }

    /// Up: the link before, to its first row, or the last link of the screen before.
    fn up(&mut self) {
        let (rows, row) = (self.page.rows(), self.here.row);
        let top = row / VISIBLE * VISIBLE;
        let last = |from: usize, to: usize, not: Option<core::ops::Range<usize>>| {
            let i = (from..to).rev().find(|&i| rows[i].target().is_some() && rows[i].target() != not)?;
            let link = rows[i].target();
            Some((from..=i).find(|&j| rows[j].target() == link).unwrap_or(i))
        };
        let here = rows.get(row).and_then(|r| r.target());
        self.here.row = match last(top, row, here) {
            Some(i) => i,
            None if top > 0 => last(top - VISIBLE, top, None).unwrap_or(top - VISIBLE),
            None => 0,
        };
    }

    fn draw(&self, ui: Ui) {
        let loading = self.status == Status::Loading;
        let left = if loading { "Stop" } else { "Address" };
        let page = ui.page("Browser", left, if self.depth == 0 { "Exit" } else { "Back" });
        let mut title = [0; 120];
        let title = if loading || self.page.rows().is_empty() || self.here.folder() { "" } else { self.page.title(self.text(), &mut title) };
        let address = self.here.text();
        let name = if !title.is_empty() { title } else { address.strip_prefix("https://").unwrap_or(address) };
        page.label(10, 50, 220, font::S12, 0x93a4b5, align::LEFT, name).ellipsis(16);

        let rows = self.page.rows();
        let start = self.here.row / VISIBLE * VISIBLE;
        let chosen = rows.get(self.here.row).and_then(|r| r.target());
        for (i, row) in rows.iter().skip(start).take(VISIBLE).enumerate() {
            let y = 70 + i as i32 * 14;
            let link = row.target();
            if link.is_some() && link == chosen {
                page.rect(5, y, 230, 14).fill(0x214652, 3);
            }
            let color = if link.is_some() { 0x62e0cf } else { 0xf1f5f9 };
            page.label(10, y, 224, font::S12, color, align::LEFT, row.text());
        }
        let line = match self.status {
            Status::None => Line::new(format_args!("")),
            Status::Loading if self.len == 0 => Line::new(format_args!("{}...", match self.step {
                net::STEP_ASKED | net::STEP_NETWORK => "Entering the mobile internet",
                net::STEP_WAY => "Opening a connection",
                net::STEP_NAME => "Looking for the site",
                net::STEP_CONNECT => "Calling the site",
                net::STEP_SECURE => "Checking the site",
                net::STEP_ANSWER => "Waiting for the page",
                _ => "Connecting",
            })),
            Status::Loading => Line::new(format_args!("Loading, {} KB", self.len / 1024 + 1)),
            Status::Part => Line::new(format_args!("Only a part of the page")),
            Status::NotALink => Line::new(format_args!("This link cannot be opened")),
            Status::Problem(code) => problem(code),
            Status::Say(what) => Line::new(format_args!("{what}")),
        };
        page.label(8, 271, if rows.len() > VISIBLE { 170 } else { 224 }, font::S12, 0x93a4b5, align::LEFT, line.text());
        if rows.len() > VISIBLE {
            let at = Line::new(format_args!("{}/{}", start / VISIBLE + 1, rows.len().div_ceil(VISIBLE)));
            page.label(170, 271, 62, font::S12, 0x93a4b5, align::RIGHT, at.text());
        }
    }
}

/// Let the user type an address or words. `Err` = the app has to end.
fn ask(sys: &Sys, ui: Ui) -> Result<Option<Address>, ()> {
    let (mut text, mut len, mut bad) = ([0; TYPED], 0, false);
    sys.input_open(false);
    loop {
        let page = ui.page("Address or words", if len > 0 { "Delete" } else { "" }, "Back");
        page.rect(8, 56, 224, 96).fill(0x18242e, 4);
        let shown = Line2::new(str::from_utf8(&text[..len]).unwrap_or(""));
        page.label(14, 62, 212, font::S14, 0xf1f5f9, align::LEFT, shown.text());
        let mut name = [0; 48];
        page.label(8, 160, 224, font::S12, 0x93a4b5, align::LEFT, sys.input_name(sys.input_state().0, &mut name).unwrap_or(""));
        let hint = if bad { "Not a good address" } else { "OK opens. Example: dou.ua" };
        page.label(8, 180, 224, font::S12, 0x93a4b5, align::LEFT, hint);
        let Some(event) = sys.poll_event(u32::MAX) else { continue };
        if event.kind == EV_QUIT {
            return Err(());
        }
        if event.kind != EV_KEY_DOWN {
            continue;
        }
        match event.key {
            key::SOFT_R => return Ok(None),
            key::OK => {
                sys.input_open(false);
                match url::typed(str::from_utf8(&text[..len]).unwrap_or("")) {
                    Some(to) => return Ok(Some(to)),
                    None => bad = len > 0,
                }
            }
            k => {
                bad = false;
                // the OS deletes with Left
                sys.input_key(if k == key::SOFT_L { key::LEFT } else { k }, &mut text, &mut len);
            }
        }
    }
}

/// The typed text with a cursor.
struct Line2([u8; TYPED + 1], usize);
impl Line2 {
    fn new(text: &str) -> Self {
        let mut l = Self([0; TYPED + 1], text.len() + 1);
        l.0[..text.len()].copy_from_slice(text.as_bytes());
        l.0[text.len()] = b'_';
        l
    }
    fn text(&self) -> &str {
        str::from_utf8(&self.0[..self.1]).unwrap_or("")
    }
}

static mut BROWSER: Browser = Browser::new();

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else {
        return -1;
    };
    let Some(ui) = sys.ui() else { return -1 };
    // SAFETY: the OS runs one app at a time, and this is its only entry.
    let b = unsafe { &mut *(&raw mut BROWSER) };
    b.depth = 0;
    let Some(home) = Address::new(HOME) else { return -1 };
    b.open(&sys, home);
    // what the screen says about a download that goes on
    let mut drawn = usize::MAX;
    loop {
        b.here.row = b.here.row.min(b.page.rows().len().saturating_sub(1));
        let loading = b.status == Status::Loading;
        let step = if loading { sys.net_step() } else { 0 };
        if !loading || b.len / 4096 != drawn || b.step != step {
            b.step = step;
            b.draw(ui);
            drawn = if loading { b.len / 4096 } else { usize::MAX };
        }
        let Some(event) = sys.poll_event(if loading { 20 } else { u32::MAX }) else {
            if loading && b.more(&sys) {
                drawn = usize::MAX;
            }
            continue;
        };
        if event.kind == EV_QUIT {
            break;
        }
        if event.kind != EV_KEY_DOWN {
            continue;
        }
        if b.status == Status::NotALink {
            b.status = Status::None;
        }
        let visible = VISIBLE;
        match event.key {
            key::SOFT_L | key::OK if loading => {
                b.stop(&sys);
                drawn = usize::MAX;
            }
            key::UP => b.up(),
            key::DOWN => b.down(),
            key::LEFT => b.here.row = (b.here.row / visible).saturating_sub(1) * visible,
            key::RIGHT if (b.here.row / visible + 1) * visible < b.page.rows().len() => b.here.row = (b.here.row / visible + 1) * visible,
            key::SOFT_R if b.depth == 0 => break,
            key::SOFT_R => {
                b.depth -= 1;
                b.open(&sys, b.past[b.depth]);
                drawn = usize::MAX;
            }
            key::SOFT_L => match ask(&sys, ui) {
                Ok(Some(to)) => {
                    b.visit(&sys, to);
                    drawn = usize::MAX;
                }
                Ok(None) => {}
                Err(()) => break,
            },
            key::OK if b.page.rows().get(b.here.row).is_some_and(|r| r.target().is_some()) => match b.target(b.here.row) {
                Some(to) => {
                    b.visit(&sys, to);
                    drawn = usize::MAX;
                }
                None => b.status = Status::NotALink,
            },
            _ => {}
        }
    }
    sys.net_stop();
    0
}
