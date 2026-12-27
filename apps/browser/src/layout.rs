//! A page as things at places: pieces of text, coloured areas, pictures, boxes to write in.
use crate::css::{hash, Sheet};
use crate::html::{self, cut, place, Attrs, Item};
use core::str;

/// Where the text of a page may stand.
pub const LEFT: i32 = 6;
pub const RIGHT: i32 = 231;
/// Tallest picture: what the screen shows without scrolling.
pub const TALLEST: i32 = 200;
pub const WIDEST: i32 = RIGHT - LEFT;

const RUNS: usize = 9000;
const SHAPES: usize = 1600;
const ACTS: usize = 1500;
const LETTERS: usize = 256 * 1024;
const DEEP: usize = 96;
pub const PICTURES: usize = 200;
pub const FIELDS: usize = 64;
const FORMS: usize = 12;
const MARKS: usize = 400;

/// The look of a piece of text: its colour, and these.
const BOLD: u32 = 1 << 24;
const LINE: u32 = 1 << 25;
const FONT_AT: u32 = 28;
/// The body text, `font::S14`.
const NORMAL: u8 = 1;

/// Measures text; the system does it on the phone.
pub trait Measure {
    /// Width of a line and its height.
    fn size(&self, font: u8, text: &str) -> (i32, i32);
}

#[derive(Clone, Copy)]
pub struct Run {
    pub y: i32,
    pub x: i16,
    pub w: i16,
    at: u32,
    len: u16,
    /// What it does when it is chosen, from 1; 0 = nothing.
    pub act: u16,
    look: u32,
}

impl Run {
    pub fn color(&self) -> u32 {
        self.look & 0xff_ffff
    }
    pub fn bold(&self) -> bool {
        self.look & BOLD != 0
    }
    pub fn underlined(&self) -> bool {
        self.look & LINE != 0
    }
    pub fn font(&self) -> u8 {
        (self.look >> FONT_AT) as u8
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Fill,
    /// The dot before an entry of a list.
    Dot,
    Picture(u16),
    /// A box to write in.
    Field(u16),
    /// A box to tick: whether it is, and whether it is round.
    Tick(bool, bool),
}

#[derive(Clone, Copy)]
pub struct Shape {
    pub y: i32,
    pub h: i32,
    pub x: i16,
    pub w: i16,
    pub color: u32,
    pub kind: Kind,
    pub act: u16,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Link(u32, u32),
    Field(u16),
    /// Send the form of this button.
    Send(u16),
}

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Wanted,
    Shown,
    Failed,
}

/// A picture of the page. Its size stays known when the page is laid out again.
#[derive(Clone, Copy)]
pub struct Picture {
    pub address: (u32, u32),
    /// As the page wants it, or as the file is; 0 = not known yet.
    pub asked: (u16, u16),
    pub real: (u16, u16),
    pub state: State,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Sort {
    Text,
    Hidden,
    Tick,
    Button,
}

#[derive(Clone, Copy)]
pub struct Field {
    pub form: u16,
    pub sort: Sort,
    pub name: (u32, u32),
    pub value: (u32, u32),
    pub on: bool,
}

#[derive(Clone, Copy)]
pub struct Form {
    pub address: (u32, u32),
    /// The answers go into the address. The other way, `post`, we cannot do.
    pub get: bool,
}

pub struct Page {
    runs: [Run; RUNS],
    nruns: usize,
    shapes: [Shape; SHAPES],
    nshapes: usize,
    acts: [Act; ACTS],
    nacts: usize,
    letters: [u8; LETTERS],
    nletters: usize,
    pub pictures: [Picture; PICTURES],
    pub npictures: usize,
    pub fields: [Field; FIELDS],
    pub nfields: usize,
    pub forms: [Form; FORMS],
    nforms: usize,
    marks: [(u32, i32); MARKS],
    nmarks: usize,
    sheet: Sheet,
    title: (u32, u32),
    /// The best small picture for the address bar.
    pub icon: (u32, u32),
    icon_rank: u8,
    /// Where the page itself begins, behind its menus.
    main: Option<i32>,
    pub ground: u32,
    pub high: i32,
    /// Not all of the page is there.
    pub full: bool,
}

#[derive(Clone, Copy)]
struct Style {
    color: u32,
    back: u32,
    font: u8,
    bold: bool,
    line: bool,
    hidden: bool,
    /// Spaces and line ends count.
    pre: bool,
    align: u8,
    act: u16,
    left: i16,
    right: i16,
    /// Of a list: 0 = dots, else the next number.
    count: u16,
}

#[derive(Clone, Copy)]
struct Open {
    tag: u32,
    before: Style,
    /// The coloured area to be closed; `u16::MAX` = none.
    area: u16,
    block: bool,
    margin: u8,
}

const BLACK: u32 = 0x1c1c1e;
const LINK: u32 = 0x0b57d0;
const GREY: u32 = 0x6b7078;

const BASE: Style = Style { color: BLACK, back: 0xffffff, font: NORMAL, bold: false, line: false, hidden: false, pre: false, align: 0, act: 0, left: LEFT as i16, right: RIGHT as i16, count: 0 };

fn light(c: u32) -> i32 {
    ((c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255)) as i32 / 10
}

const fn tag(s: &str) -> u32 {
    let (b, mut h, mut i) = (s.as_bytes(), 0x811c_9dc5u32, 0);
    while i < b.len() {
        h = (h ^ b[i] as u32).wrapping_mul(0x0100_0193);
        i += 1;
    }
    h | 1
}

macro_rules! tags {
    ($($name:ident = $text:literal),* $(,)?) => { $(const $name: u32 = tag($text);)* };
}
tags!(
    A = "a", P = "p", LI = "li", UL = "ul", OL = "ol", DL = "dl", DT = "dt", DD = "dd", TABLE = "table", TR = "tr", TD = "td", TH = "th", H1 = "h1", H2 = "h2", H3 = "h3", H4 = "h4", H5 = "h5",
    H6 = "h6", B = "b", STRONG = "strong", U = "u", INS = "ins", SMALL = "small", BIG = "big", SUB = "sub", SUP = "sup", CODE = "code", PRE = "pre", QUOTE = "blockquote", CENTER = "center",
    FONT = "font", BR = "br", HR = "hr", IMG = "img", INPUT = "input", BUTTON = "button", TEXTAREA = "textarea", SELECT = "select", OPTION = "option", FORM = "form", BODY = "body", TITLE = "title",
    STYLE = "style", LINK_TAG = "link", MAIN = "main", ARTICLE = "article", CAPTION = "caption", FIGURE = "figure", FIGCAPTION = "figcaption", HEAD = "head",
    META = "meta", BASE_TAG = "base", WBR = "wbr", AREA = "area", COL = "col", EMBED = "embed", SOURCE = "source", TRACK = "track", PARAM = "param", FIELDSET = "fieldset",
);

/// Elements that have no end.
const EMPTY: [u32; 14] = [BR, HR, IMG, INPUT, LINK_TAG, META, BASE_TAG, WBR, AREA, COL, EMBED, SOURCE, TRACK, PARAM];
/// Elements that begin a line; `P`, `H1` and so on are named above.
const BLOCKS: [u32; 15] = [
    tag("div"), tag("section"), tag("header"), tag("footer"), tag("nav"), tag("aside"), tag("address"), tag("form"), tag("details"), tag("summary"), tag("fieldset"), tag("dialog"), tag("menu"),
    tag("article"), tag("main"),
];
/// Classes for texts that only a screen reader is to say.
const UNSEEN: [u32; 6] = [tag("visually-hidden"), tag("sr-only"), tag("screen-reader-text"), tag("visuallyhidden"), tag("noprint-hidden"), tag("mw-jump-link")];

/// Widths of single letters in 1/16 pixel, measured once.
pub struct Widths {
    known: [[u16; 0x500]; 4],
    /// Height of a line.
    pub high: [u8; 4],
}

impl Widths {
    #[cfg(test)]
    pub const EMPTY: Self = Self { known: [[0; 0x500]; 4], high: [0; 4] };

    fn of(&mut self, m: &impl Measure, font: u8, c: char) -> i32 {
        let f = font as usize & 3;
        let mut one = [0; 4];
        let Some(w) = self.known[f].get_mut(c as usize) else { return m.size(font, c.encode_utf8(&mut one)).0 * 16 };
        if *w == 0 {
            // sixteen in a row: the fractions count
            let mut b = [0; 64];
            let n = c.len_utf8();
            for i in 0..16 {
                c.encode_utf8(&mut b[i * n..]);
            }
            *w = m.size(font, str::from_utf8(&b[..16 * n]).unwrap_or("")).0 as u16 | 0x8000;
        }
        (*w & 0x7fff) as i32
    }
}

struct Maker<'a, M: Measure> {
    page: &'a mut Page,
    source: &'a str,
    measure: &'a M,
    widths: &'a mut Widths,
    style: Style,
    stack: [Open; DEEP],
    deep: usize,
    y: i32,
    /// The space the next line keeps to what is above, and whether there is a line yet.
    margin: i32,
    /// The line being made: its first run and shape, and how far it goes, in 1/16 pixel.
    first: (usize, usize),
    x: i32,
    line_high: i32,
    space: bool,
    word: [u8; 256],
    word_len: usize,
    word_wide: i32,
    form: u16,
    first_option: bool,
    /// How much there was when the last cell of a table began.
    cell: (usize, usize, usize),
}

impl<M: Measure> Maker<'_, M> {
    fn high(&mut self, font: u8) -> i32 {
        let h = &mut self.widths.high[font as usize & 3];
        if *h == 0 {
            *h = self.measure.size(font, "Аy").1.clamp(8, 60) as u8;
        }
        *h as i32
    }

    fn look(&self) -> u32 {
        let s = &self.style;
        let mut color = s.color;
        if (light(color) - light(s.back)).abs() < 70 {
            color = if light(s.back) > 128 { BLACK } else { 0xffffff };
        }
        color | s.bold as u32 * BOLD | s.line as u32 * LINE | (s.font as u32) << FONT_AT
    }

    /// The first thing of a line: only now it is known where the line is.
    fn begin(&mut self) {
        if self.line_high == 0 {
            self.y += core::mem::take(&mut self.margin);
            self.x = (self.style.left as i32) << 4;
        }
    }

    fn end_word(&mut self) {
        let (n, wide) = (core::mem::take(&mut self.word_len), core::mem::take(&mut self.word_wide));
        if n == 0 {
            return;
        }
        self.begin();
        let font = self.style.font;
        let gap = if core::mem::take(&mut self.space) && self.x > (self.style.left as i32) << 4 { self.widths.of(self.measure, font, ' ') } else { 0 };
        let mut joined = gap;
        if self.x + gap + wide > (self.style.right as i32) << 4 && self.x > (self.style.left as i32) << 4 {
            self.end_line();
            self.begin();
            joined = -1;
        }
        let high = self.high(font);
        self.line_high = self.line_high.max(high);
        let look = self.look();
        let act = self.style.act;
        let page = &mut *self.page;
        let end = page.nletters + n + 1;
        if end > LETTERS || page.nruns == RUNS {
            page.full = true;
            return;
        }
        let joins = joined >= 0 && self.first.0 < page.nruns && {
            let r = &page.runs[page.nruns - 1];
            r.look == look && r.act == act && r.at as usize + r.len as usize == page.nletters
        };
        if joins {
            if gap > 0 {
                page.letters[page.nletters] = b' ';
                page.nletters += 1;
            }
            let r = &mut page.runs[page.nruns - 1];
            r.len += n as u16 + (gap > 0) as u16;
        } else {
            let x = self.x + joined.max(0);
            page.runs[page.nruns] = Run { y: self.y, x: (x >> 4) as i16, w: 0, at: page.nletters as u32, len: n as u16, act, look };
            page.nruns += 1;
        }
        page.letters[page.nletters..page.nletters + n].copy_from_slice(&self.word[..n]);
        page.nletters += n;
        self.x += joined.max(0) + wide;
    }

    /// Put the line in its place: exact widths, one ground line, left or right or in the middle.
    fn end_line(&mut self) {
        let (runs, shapes) = (self.first.0..self.page.nruns, self.first.1..self.page.nshapes);
        if self.line_high > 0 {
            let (high, y) = (self.line_high, self.y);
            let mut end = (self.style.left as i32) << 4;
            // the widths were guessed, letter by letter: what follows moves by as much as they were wrong
            let (mut i, mut k, mut drift) = (runs.start, shapes.start, 0);
            loop {
                while k < shapes.end && matches!(self.page.shapes[k].kind, Kind::Fill) {
                    k += 1;
                }
                let run = self.page.runs[..runs.end].get(i).map(|r| r.x as i32);
                let shape = self.page.shapes[..shapes.end].get(k).map(|s| s.x as i32);
                let is_run = match (run, shape) {
                    (None, None) => break,
                    (Some(r), Some(s)) => r <= s,
                    (r, _) => r.is_some(),
                };
                let (x, w) = if is_run {
                    let r = self.page.runs[i];
                    let (w, _) = self.measure.size(r.font(), str::from_utf8(&self.page.letters[r.at as usize..r.at as usize + r.len as usize]).unwrap_or(""));
                    let h = self.high(r.font());
                    let r = &mut self.page.runs[i];
                    let x = r.x as i32;
                    // smaller letters stand a little higher than the bottom of the line
                    (r.x, r.w, r.y) = ((x + drift) as i16, w as i16, y + (high - h) - (high - h) / 6);
                    i += 1;
                    (x, w)
                } else {
                    let s = &mut self.page.shapes[k];
                    let x = s.x as i32;
                    if s.kind == Kind::Dot {
                        // in the middle of the first line of the entry, also beside something high
                        s.y = y + high.min(18) / 2 - 1;
                        k += 1;
                        continue;
                    }
                    s.x += drift as i16;
                    s.y = y + high - s.h - if matches!(s.kind, Kind::Tick(..)) { (high - s.h) / 2 } else { 0 };
                    k += 1;
                    (x, s.w as i32)
                };
                end = end.max((x + drift + w) << 4);
                let next = [self.page.runs[..runs.end].get(i).map(|r| r.x as i32), self.page.shapes[..shapes.end].get(k).filter(|s| s.kind != Kind::Fill).map(|s| s.x as i32)];
                if let Some(next) = next.into_iter().flatten().min() {
                    let gap = (next - x - w).clamp(0, 10);
                    drift += x + w + gap - next;
                }
            }
            let free = self.style.right as i32 - (end >> 4);
            let shift = match self.style.align {
                1 => free / 2,
                2 => free,
                _ => 0,
            };
            if shift > 0 {
                self.page.runs[runs].iter_mut().for_each(|r| r.x += shift as i16);
                self.page.shapes[shapes].iter_mut().filter(|s| s.kind != Kind::Fill).for_each(|s| s.x += shift as i16);
            }
            self.y += high + 2;
        }
        self.line_high = 0;
        self.x = (self.style.left as i32) << 4;
        self.first = (self.page.nruns, self.page.nshapes);
        self.space = false;
    }

    /// A new line, at least `margin` below what is above.
    fn block(&mut self, margin: i32) {
        self.end_word();
        // the first thing of an entry stands beside its dot
        if self.only_bullet() {
            return;
        }
        self.end_line();
        self.margin = self.margin.max(margin);
    }

    fn shape(&mut self, s: Shape) -> Option<usize> {
        let page = &mut *self.page;
        if page.nshapes == SHAPES {
            page.full = true;
            return None;
        }
        page.shapes[page.nshapes] = s;
        page.nshapes += 1;
        Some(page.nshapes - 1)
    }

    /// Something of this size in the line, like a large letter. Its left edge.
    fn boxed(&mut self, w: i32, h: i32, kind: Kind, act: u16) {
        self.end_word();
        self.begin();
        let left = (self.style.left as i32) << 4;
        let gap = if core::mem::take(&mut self.space) && self.x > left { 64 } else { 0 };
        if self.x + gap + (w << 4) > (self.style.right as i32) << 4 && self.x > left {
            self.end_line();
            self.begin();
        } else {
            self.x += gap;
        }
        self.line_high = self.line_high.max(h);
        let (x, y) = ((self.x >> 4) as i16, self.y);
        self.shape(Shape { y, h, x, w: w as i16, color: self.style.color, kind, act });
        self.x += w << 4;
    }

    fn char(&mut self, ch: char) {
        if self.style.hidden {
            return;
        }
        if self.style.pre && ch == '\n' {
            self.end_word();
            if self.line_high == 0 {
                self.begin();
                self.line_high = self.high(self.style.font);
            }
            return self.end_line();
        }
        if ch.is_whitespace() && ch != '\u{a0}' {
            self.end_word();
            self.space = true;
            return;
        }
        if ch.is_control() || matches!(ch, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{feff}' | '\u{fe0f}') {
            return;
        }
        let ch = if ch == '\u{a0}' { ' ' } else { ch };
        let w = self.widths.of(self.measure, self.style.font, ch);
        let room = (self.style.right - self.style.left) as i32 * 16;
        if self.word_len + 4 > self.word.len() || self.word_wide + w > room {
            self.end_word();
        }
        ch.encode_utf8(&mut self.word[self.word_len..]);
        self.word_len += ch.len_utf8();
        self.word_wide += w;
    }

    fn text(&mut self, s: &str) {
        s.chars().for_each(|c| self.char(c));
    }

    /// Text of an attribute, with its entities.
    fn attribute(&mut self, s: &str) {
        let mut b = [0; 160];
        let t = html::beginning(s, &mut b);
        self.text(t);
    }

    fn act(&mut self, a: Act) -> u16 {
        if self.page.nacts == ACTS {
            return 0;
        }
        self.page.acts[self.page.nacts] = a;
        self.page.nacts += 1;
        self.page.nacts as u16
    }

    fn close_to(&mut self, depth: usize) {
        while self.deep > depth {
            self.deep -= 1;
            let o = self.stack[self.deep];
            if o.tag == LI && !o.before.hidden {
                self.end_word();
                self.drop_bullet();
            }
            if o.block {
                self.block(o.margin as i32);
            } else {
                self.end_word();
            }
            if o.area != u16::MAX {
                let y = self.y;
                let a = &mut self.page.shapes[o.area as usize];
                a.h = y - a.y + 2;
                self.y += 2;
            }
            self.style = o.before;
            if o.block {
                self.x = (self.style.left as i32) << 4;
            }
        }
    }

    /// Close the nearest open one of `which`, unless one of `wall` is around it.
    fn close(&mut self, which: &[u32], wall: &[u32]) {
        for i in (0..self.deep).rev() {
            let t = self.stack[i].tag;
            if which.contains(&t) {
                return self.close_to(i);
            }
            if wall.contains(&t) {
                return;
            }
        }
    }

    fn open(&mut self, name: &str, attrs: Attrs) {
        let t = hash(name);
        // what the page forgot to close
        match t {
            LI => self.close(&[LI], &[UL, OL]),
            TR => self.close(&[TR], &[TABLE]),
            TD | TH => self.close(&[TD, TH], &[TR, TABLE]),
            DT | DD => self.close(&[DT, DD], &[DL]),
            OPTION => self.close(&[OPTION], &[SELECT]),
            A => self.close(&[A], &[]),
            _ => {}
        }
        let mut margin = match t {
            P | UL | OL | DL | TABLE | FIGURE | FORM | FIELDSET => 7,
            H1 | H2 | QUOTE | PRE => 9,
            H3 | H4 | H5 | H6 => 8,
            DT => 4,
            LI | TR | DD | CAPTION | FIGCAPTION => 2,
            _ => 0,
        };
        let mut block = margin > 0 || t == CENTER || BLOCKS.contains(&t);
        // the first thing in a cell stays in the row
        if block && !matches!(t, TABLE | UL | OL | TR) && self.in_cell() && self.cell == (self.page.nruns, self.page.nshapes, self.word_len) {
            block = false;
        }
        if block {
            self.close(&[P], &[TD, TH, LI, TABLE, QUOTE, FIGURE, BUTTON]);
        }
        let d = self.page.sheet.of(t, attrs);
        let unseen = attrs.get("class").is_some_and(|c| c.split_ascii_whitespace().any(|c| UNSEEN.contains(&hash(c)))) || attrs.has("hidden");
        // of a list to choose from only the first entry is seen
        let other = t == OPTION && !core::mem::replace(&mut self.first_option, false);
        self.first_option |= t == SELECT;
        let hidden = self.style.hidden || d.hidden.unwrap_or(false) || unseen || other;
        if let Some(id) = attrs.get("id").or_else(|| if t == A { attrs.get("name") } else { None }).filter(|_| !hidden && self.page.nmarks < MARKS) {
            self.page.marks[self.page.nmarks] = (hash(id), self.y + self.margin);
            self.page.nmarks += 1;
        }
        // nested lists are close together
        if matches!(t, UL | OL) && self.stack[..self.deep].iter().any(|o| o.tag == LI) {
            margin = 2;
        }
        if block && !hidden {
            self.block(margin);
        } else {
            self.end_word();
        }
        if EMPTY.contains(&t) {
            if !hidden {
                self.single(t, attrs);
            } else if t == INPUT {
                self.input(attrs, true);
            }
            if t == LINK_TAG {
                self.icon(attrs);
            }
            return;
        }
        if self.deep == DEEP {
            return;
        }
        let before = self.style;
        let mut s = before;
        s.hidden = hidden;
        match t {
            H1 => (s.font, s.bold) = (3, true),
            H2 => (s.font, s.bold) = (2, true),
            H3 | H4 | H5 | H6 | B | STRONG | TH | DT => s.bold = true,
            SMALL | SUB | SUP | CODE | CAPTION | FIGCAPTION => s.font = 0,
            BIG => s.font = (s.font + 1).min(3),
            U | INS => s.line = true,
            PRE => (s.pre, s.font) = (true, 0),
            CENTER => s.align = 1,
            TABLE => s.align = 0,
            HEAD => s.hidden = true,
            UL | OL => {
                s.left = (s.left + 14).min(s.right - 100);
                s.count = (t == OL) as u16 * attrs.number("start").unwrap_or(1).clamp(1, 9999) as u16;
            }
            DD => s.left = (s.left + 12).min(s.right - 100),
            QUOTE => (s.left, s.color) = ((s.left + 12).min(s.right - 100), 0x44474d),
            FIGURE => s.color = GREY,
            _ => {}
        }
        if t == A {
            if let Some(href) = attrs.get("href").filter(|_| !hidden) {
                let (a, b) = place(self.source, href);
                s.act = self.act(Act::Link(a, b));
                (s.color, s.line) = (LINK, true);
            }
        }
        if let Some(c) = attrs.get("color").filter(|_| t == FONT).and_then(crate::css::color) {
            s.color = c;
        }
        let own_back = d.back.or_else(|| attrs.get("bgcolor").and_then(crate::css::color));
        s.color = d.color.unwrap_or(s.color);
        s.bold = d.bold.unwrap_or(s.bold);
        s.line &= !d.plain_link;
        s.align = d.align.or_else(|| attrs.get("align").and_then(|a| ["left", "center", "right"].iter().position(|n| n.eq_ignore_ascii_case(a))).map(|a| a as u8).filter(|_| t != TABLE)).unwrap_or(s.align);
        if let Some(size) = d.size {
            // the four sizes there are
            let px = if size & 0x8000 != 0 { (size & 0x7fff) as i32 } else { [12, 14, 16, 18][before.font as usize & 3] * size as i32 / 16 };
            s.font = match px {
                0 => s.font,
                1..=12 => 0,
                13..=16 => NORMAL.max(if matches!(t, H1 | H2) { 2 } else { 0 }),
                17..=20 => 2,
                _ => 3,
            };
        }
        let mut area = u16::MAX;
        if t == BODY {
            self.page.ground = own_back.unwrap_or(0xffffff);
            s.back = self.page.ground;
            if own_back.is_some_and(|b| light(b) < 90) && d.color.is_none() {
                s.color = 0xe8eaed;
            }
        } else if let Some(back) = own_back.or((t == PRE).then_some(0xf1f3f4)).filter(|&b| b != s.back) {
            // of a word or a cell the ground is not drawn, and does not count
            if block && !hidden && t != TR {
                s.back = back;
                self.y += core::mem::take(&mut self.margin);
                let (x, w) = (s.left - 3, s.right - s.left + 6);
                if let Some(i) = self.shape(Shape { y: self.y, h: 0, x, w, color: back, kind: Kind::Fill, act: 0 }) {
                    area = i as u16;
                    self.y += 2;
                }
                self.first.1 = self.page.nshapes;
            }
        }
        if t == QUOTE && !hidden && area == u16::MAX {
            self.y += core::mem::take(&mut self.margin);
            if let Some(i) = self.shape(Shape { y: self.y, h: 0, x: s.left - 9, w: 3, color: 0xc4c7cc, kind: Kind::Fill, act: 0 }) {
                area = i as u16;
            }
            self.first.1 = self.page.nshapes;
        }
        self.stack[self.deep] = Open { tag: t, before, area, block: block && !hidden, margin: margin as u8 };
        self.deep += 1;
        self.style = s;
        if block && !hidden {
            self.x = (s.left as i32) << 4;
        }
        if hidden {
            return;
        }
        match t {
            LI => self.bullet(),
            TEXTAREA => self.write_box(attrs),
            // the cells of a row stand beside each other as far as they fit
            TD | TH => {
                if self.line_high > 0 {
                    self.x += 10 << 4;
                    self.space = false;
                    // not one piece with the cell before
                    self.page.nletters = (self.page.nletters + 1).min(LETTERS);
                }
                self.cell = (self.page.nruns, self.page.nshapes, 0);
            }
            MAIN | ARTICLE => {
                self.page.main.get_or_insert(self.y);
            }
            FORM => {
                let n = self.page.nforms;
                self.form = 0;
                if n < FORMS {
                    let address = attrs.get("action").map_or((0, 0), |a| place(self.source, a));
                    self.page.forms[n] = Form { address, get: !attrs.get("method").is_some_and(|m| m.eq_ignore_ascii_case("post")) };
                    self.page.nforms += 1;
                    self.form = n as u16 + 1;
                }
            }
            BUTTON => {
                let sort = if attrs.get("type").is_some_and(|k| k.eq_ignore_ascii_case("button") || k.eq_ignore_ascii_case("reset")) { None } else { Some(Sort::Button) };
                if let Some(f) = sort.and_then(|s| self.field(attrs, s)) {
                    self.style.act = self.act(Act::Send(f));
                    (self.style.color, self.style.bold) = (LINK, true);
                }
            }
            _ => {}
        }
    }

    fn in_cell(&self) -> bool {
        self.stack[..self.deep].iter().rev().find(|o| matches!(o.tag, TD | TH | TABLE)).is_some_and(|o| o.tag != TABLE)
    }

    fn only_bullet(&self) -> bool {
        let page = &*self.page;
        page.nruns == self.first.0 && page.nshapes == self.first.1 + 1 && page.shapes[page.nshapes - 1].kind == Kind::Dot
    }

    /// An entry with nothing in it has no dot.
    fn drop_bullet(&mut self) {
        if self.only_bullet() {
            self.page.nshapes -= 1;
            self.line_high = 0;
        }
    }

    /// The dot or the number of an entry, in the margin of its list.
    fn bullet(&mut self) {
        self.begin();
        let high = self.high(self.style.font);
        self.line_high = self.line_high.max(high);
        let list = self.stack[..self.deep].iter().rposition(|o| o.tag == LI).unwrap_or(0);
        // the style the entries of the list begin with
        let count = self.stack[list].before.count;
        let (x, y) = (self.style.left, self.y);
        if count == 0 {
            self.shape(Shape { y, h: 4, x: x - 9, w: 4, color: 0x5f6368, kind: Kind::Dot, act: 0 });
            return;
        }
        self.stack[list].before.count = count.saturating_add(1);
        let mut n = [0; 10];
        let digits = sc_sdk::fmt_u32(count as u32, &mut n);
        // it takes the place of the first word; the text follows
        let (font, look) = (self.style.font, (self.look() & !BOLD & !0xff_ffff) | 0x5f6368);
        let w = self.measure.size(font, digits).0;
        let page = &mut *self.page;
        if page.nruns < RUNS && page.nletters + 12 < LETTERS {
            let len = digits.len();
            page.letters[page.nletters..page.nletters + len].copy_from_slice(digits.as_bytes());
            page.letters[page.nletters + len] = b'.';
            page.runs[page.nruns] = Run { y, x: (x - 2).max(w as i16 + 4), w: w as i16, at: page.nletters as u32, len: len as u16 + 1, act: 0, look };
            page.runs[page.nruns].x = (x as i32 - 6 - w).max(1) as i16;
            page.nruns += 1;
            // a gap, so that the text is not taken for a part of the number
            page.nletters += len + 2;
            self.first.0 = page.nruns;
        }
    }

    fn field(&mut self, attrs: Attrs, sort: Sort) -> Option<u16> {
        let n = self.page.nfields;
        if n == FIELDS || self.form == 0 {
            return None;
        }
        let at = |name| attrs.get(name).map_or((0, 0), |v| place(self.source, v));
        self.page.fields[n] = Field { form: self.form - 1, sort, name: at("name"), value: at("value"), on: attrs.has("checked") };
        self.page.nfields += 1;
        Some(n as u16)
    }

    fn input(&mut self, attrs: Attrs, unseen: bool) {
        let kind = attrs.get("type").unwrap_or("text");
        let is = |k: &str| kind.eq_ignore_ascii_case(k);
        if is("hidden") || unseen && !is("submit") {
            self.field(attrs, Sort::Hidden);
        } else if is("submit") || is("image") {
            if let Some(f) = self.field(attrs, Sort::Button).filter(|_| !unseen) {
                let before = self.style;
                self.style.act = self.act(Act::Send(f));
                (self.style.color, self.style.bold) = (LINK, true);
                self.attribute(attrs.get("value").or(attrs.get("alt")).unwrap_or("OK"));
                self.end_word();
                self.style = before;
                self.space = true;
            }
        } else if is("checkbox") || is("radio") {
            self.field(attrs, Sort::Tick);
            self.boxed(11, 11, Kind::Tick(attrs.has("checked"), is("radio")), 0);
            self.space = true;
        } else if !is("button") && !is("reset") && !is("file") {
            self.write_box(attrs);
        }
    }

    fn write_box(&mut self, attrs: Attrs) {
        if let Some(f) = self.field(attrs, Sort::Text) {
            let act = self.act(Act::Field(f));
            let high = self.high(NORMAL) + 6;
            self.space = true;
            self.boxed(((self.style.right - self.style.left) as i32).min(170), high, Kind::Field(f), act);
            self.space = true;
        }
    }

    /// An element without an end.
    fn single(&mut self, t: u32, attrs: Attrs) {
        match t {
            BR => {
                self.end_word();
                if self.line_high == 0 {
                    self.begin();
                    self.line_high = self.high(self.style.font);
                }
                self.end_line();
            }
            HR => {
                self.block(6);
                self.y += core::mem::take(&mut self.margin);
                let (x, w) = (self.style.left, self.style.right - self.style.left);
                self.shape(Shape { y: self.y, h: 1, x, w, color: 0xc4c7cc, kind: Kind::Fill, act: 0 });
                self.first.1 = self.page.nshapes;
                self.y += 1;
                self.margin = 6;
            }
            IMG => self.picture(attrs),
            INPUT => self.input(attrs, false),
            WBR => self.end_word(),
            _ => {}
        }
    }

    fn picture(&mut self, attrs: Attrs) {
        let alt = attrs.get("alt").unwrap_or("");
        let first = |list: &'static str| attrs.get(list).and_then(|s| s.split_ascii_whitespace().next());
        let address = attrs.get("data-src").or(attrs.get("src")).filter(|a| !a.trim_start().starts_with("data:")).or_else(|| first("data-srcset")).or_else(|| first("srcset"));
        let path = address.unwrap_or("").split(['?', '#']).next().unwrap_or("");
        let ends = |e: &str| path.len() >= e.len() && path.as_bytes()[path.len() - e.len()..].eq_ignore_ascii_case(e.as_bytes());
        // many servers have the picture without this ending as well
        let twice = [".jpg.webp", ".jpeg.webp", ".png.webp"].iter().any(|e| ends(e)) && address.is_some_and(|a| a.len() == path.len());
        let ends = |e: &str| if twice { false } else { ends(e) };
        let known = !path.is_empty() && !ends(".svg") && !ends(".webp") && !ends(".avif") && !ends(".gif");
        let asked = (attrs.number("width").unwrap_or(0) as u16, attrs.number("height").unwrap_or(0) as u16);
        // counters and gaps
        if (1..=3).contains(&asked.0) || (1..=3).contains(&asked.1) {
            return;
        }
        let n = self.page.npictures;
        if !known || n == PICTURES {
            return self.instead(alt);
        }
        let mut place = place(self.source, address.unwrap_or(""));
        place.1 -= if twice { 5 } else { 0 };
        let p = &mut self.page.pictures[n];
        if p.address != place {
            *p = Picture { address: place, asked, real: (0, 0), state: State::Wanted };
        }
        let p = *p;
        self.page.npictures += 1;
        if p.state == State::Failed {
            return self.instead(alt);
        }
        let (w, h) = p.shown((self.style.right - self.style.left) as i32);
        self.boxed(w, h, Kind::Picture(n as u16), self.style.act);
    }

    /// The words for a picture that cannot be shown.
    fn instead(&mut self, alt: &str) {
        let before = self.style;
        if self.style.act == 0 {
            self.style.color = GREY;
        }
        self.style.font = 0;
        self.space |= !alt.is_empty();
        self.attribute(alt);
        self.end_word();
        self.space |= !alt.is_empty();
        self.style = before;
    }

    fn icon(&mut self, attrs: Attrs) {
        let Some(href) = attrs.get("href") else { return };
        let rel = attrs.get("rel").unwrap_or("");
        let has = |w: &str| rel.split_ascii_whitespace().any(|r| r.eq_ignore_ascii_case(w));
        let path = href.split(['?', '#']).next().unwrap_or("");
        if !(has("icon") || has("apple-touch-icon")) || path.ends_with(".svg") || href.starts_with("data:") {
            return;
        }
        let small = attrs.get("sizes").is_some_and(|s| s.contains("32x32"));
        let rank = if small { 4 } else if has("icon") && path.ends_with(".png") { 3 } else if has("icon") { 2 } else { 1 };
        if rank > self.page.icon_rank {
            (self.page.icon_rank, self.page.icon) = (rank, place(self.source, href));
        }
    }

    fn item(&mut self, item: Item) {
        match item {
            Item::Text(c) => self.char(c),
            Item::Open(name, attrs) => self.open(name, attrs),
            Item::Close(name) => {
                let t = hash(name);
                if t == P && !self.stack[..self.deep].iter().any(|o| o.tag == P) {
                    return;
                }
                self.close(&[t], if matches!(t, TABLE | BODY) { &[] } else { &[TABLE] });
            }
            Item::Raw(name, range) => {
                let at = (range.start as u32, range.end as u32);
                match hash(name) {
                    TITLE if self.page.title == (0, 0) => self.page.title = at,
                    STYLE => {
                        let css = &self.source[range];
                        self.page.sheet.read(css);
                    }
                    _ => {}
                }
            }
        }
    }
}

impl Picture {
    /// The size on the screen when `room` pixels are free.
    pub fn shown(&self, room: i32) -> (i32, i32) {
        let ((aw, ah), (rw, rh)) = (self.asked, self.real);
        let known = |a: u16, r: u16| if a > 0 { a as i32 } else { r as i32 };
        let (mut w, mut h) = (known(aw, rw), known(ah, rh));
        if rw > 0 && rh > 0 {
            // the page may have asked for one side only
            if aw > 0 && ah == 0 {
                h = w * rh as i32 / rw as i32;
            } else if ah > 0 && aw == 0 {
                w = h * rw as i32 / rh as i32;
            }
        }
        if w == 0 || h == 0 {
            // not known yet: a place for something small
            return if w == 0 && h == 0 { (24, 18) } else { (w.max(24).min(room), h.max(18).min(TALLEST)) };
        }
        if w > room {
            (w, h) = (room, (h * room / w).max(1));
        }
        if h > TALLEST {
            (w, h) = ((w * TALLEST / h).max(1), TALLEST);
        }
        (w, h)
    }
}

const NO_PICTURE: Picture = Picture { address: (0, 0), asked: (0, 0), real: (0, 0), state: State::Wanted };

impl Page {
    /// Forget the page before.
    pub fn clear(&mut self) {
        self.again();
        self.pictures = [NO_PICTURE; PICTURES];
    }

    /// Before the same source is laid out once more: the sizes of the pictures stay.
    fn again(&mut self) {
        (self.nruns, self.nshapes, self.nacts, self.nletters, self.npictures, self.nfields, self.nforms, self.nmarks) = (0, 0, 0, 0, 0, 0, 0, 0);
        self.sheet.clear();
        (self.title, self.icon, self.icon_rank, self.main, self.ground, self.high, self.full) = ((0, 0), (0, 0), 0, None, 0xffffff, 0, false);
    }

    pub fn lay(&mut self, source: &str, measure: &impl Measure, widths: &mut Widths) {
        self.again();
        let empty = Open { tag: 0, before: BASE, area: u16::MAX, block: false, margin: 0 };
        let mut m = Maker {
            page: self,
            source,
            measure,
            widths,
            style: BASE,
            stack: [empty; DEEP],
            deep: 0,
            y: 6,
            margin: 0,
            first: (0, 0),
            x: LEFT << 4,
            line_high: 0,
            space: false,
            word: [0; 256],
            word_len: 0,
            word_wide: 0,
            form: 0,
            first_option: false,
            cell: (0, 0, 0),
        };
        // the rules may stand behind what they are for
        html::read(source, |i| m.item(i));
        m.close_to(0);
        m.block(0);
        let high = m.y + 8;
        self.high = if self.nruns == 0 && self.nshapes == 0 { 0 } else { high };
    }

    /// Picture `n` has shown its size: give it the room, without laying out the whole page. What is below moves down. False if something
    /// stands beside it that would have to go elsewhere.
    pub fn make_room(&mut self, n: u16) -> bool {
        let Some(at) = self.shapes().iter().position(|s| s.kind == Kind::Picture(n)) else { return false };
        let s = self.shapes[at];
        let (bottom, beside) = (s.y + s.h, |y: i32, h: i32| y + h > s.y && y < s.y + s.h);
        let alone = !self.runs().iter().any(|r| beside(r.y, 12))
            && !self.shapes().iter().enumerate().any(|(i, o)| i != at && !matches!(o.kind, Kind::Fill | Kind::Dot) && beside(o.y, o.h));
        let middle = (LEFT + RIGHT) / 2;
        let centred = (s.x as i32 + s.w as i32 / 2 - middle).abs() <= 1;
        let (w, h) = self.pictures[n as usize].shown(if centred { WIDEST } else { RIGHT - s.x as i32 });
        if !alone {
            return (w, h) == (s.w as i32, s.h);
        }
        let more = h - s.h;
        for r in self.runs[..self.nruns].iter_mut().filter(|r| r.y >= bottom) {
            r.y += more;
        }
        for (i, o) in self.shapes[..self.nshapes].iter_mut().enumerate() {
            if i == at {
                (o.w, o.h) = (w as i16, h);
                if centred {
                    o.x = (middle - w / 2) as i16;
                }
            } else if o.y >= bottom {
                o.y += more;
            } else if o.kind == Kind::Fill && o.y <= s.y && o.y + o.h >= bottom {
                o.h += more; // the ground it stands on
            }
        }
        self.marks[..self.nmarks].iter_mut().filter(|m| m.1 >= bottom).for_each(|m| m.1 += more);
        self.main = self.main.map(|m| if m >= bottom { m + more } else { m });
        self.high += more;
        true
    }

    pub fn is_empty(&self) -> bool {
        self.high == 0
    }
    /// The first line worth reading, behind the menus of the page.
    pub fn main(&self) -> i32 {
        self.main.unwrap_or(0)
    }
    pub fn text(&self, r: &Run) -> &str {
        str::from_utf8(&self.letters[r.at as usize..r.at as usize + r.len as usize]).unwrap_or("")
    }
    pub fn title<'a>(&self, source: &str, to: &'a mut [u8]) -> &'a str {
        html::beginning(cut(source, self.title).trim(), to)
    }
    pub fn act(&self, n: u16) -> Option<Act> {
        self.acts[..self.nacts].get((n as usize).checked_sub(1)?).copied()
    }
    pub fn runs(&self) -> &[Run] {
        &self.runs[..self.nruns]
    }
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes[..self.nshapes]
    }
    /// Where the part of the page with this name begins.
    pub fn mark(&self, name: &str) -> Option<i32> {
        let h = hash(name);
        self.marks[..self.nmarks].iter().find(|m| m.0 == h).map(|m| m.1)
    }
    /// The lines `n` takes: from where to where.
    pub fn reach(&self, n: u16) -> Option<(i32, i32)> {
        let runs = self.runs().iter().filter(|r| r.act == n).map(|r| (r.y, r.y + 16));
        let all = runs.chain(self.shapes().iter().filter(|s| s.act == n).map(|s| (s.y, s.y + s.h)));
        all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }
    pub fn acts(&self) -> u16 {
        self.nacts as u16
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Every letter as wide as half its height.
    pub struct Even;
    impl Measure for Even {
        fn size(&self, font: u8, text: &str) -> (i32, i32) {
            let h = [15, 18, 20, 23][font as usize & 3];
            (text.chars().count() as i32 * [6, 7, 8, 9][font as usize & 3], h)
        }
    }

    pub fn lay(source: &str) -> Box<Page> {
        // too large for the stack of a test
        let mut p = unsafe { Box::<Page>::new_zeroed().assume_init() };
        p.clear();
        p.lay(source, &Even, &mut { Widths::EMPTY });
        p
    }
    /// The lines of the page, pieces of one line with `|` between them.
    fn lines(p: &Page) -> Vec<String> {
        let mut v: Vec<(i32, String)> = vec![];
        for r in p.runs() {
            match v.last_mut() {
                Some((y, s)) if (*y - r.y).abs() < 8 => *s += &format!("|{}", p.text(r)),
                _ => v.push((r.y, p.text(r).into())),
            }
        }
        v.into_iter().map(|l| l.1).collect()
    }

    #[test]
    fn text_links_and_looks() {
        let source = "<title> Чай &amp; ко </title><style>.x{display:none}.r{color:red}</style><p>Чай &amp; <b>кава</b></p><script>if (a < b) x = '</scripture>';</SCRIPT>\
            <a title='a > b' HREF='next.html'>Next</a>, more<i class=x>gone</i><ul><li>One<li class=r>Two<ol><li>in</ol></ul>Done<p>";
        let p = lay(source);
        assert_eq!(lines(&p), ["Чай &|кава", "Next|, more", "One", "Two", "1.|in", "Done"]);
        let empty = lay("<ul><li><li> <a href=x></a><li>a</ul>");
        assert_eq!((lines(&empty).len(), empty.shapes().len()), (1, 1));
        let table = lay("<center><table><tr><td>1.<td><center><img src=x.svg></center><td><div>two</div><tr><td>3</table></center>");
        assert_eq!(lines(&table), ["1.|two", "3"]);
        assert_eq!(table.runs()[0].x as i32, LEFT);
        let next = p.runs().iter().find(|r| p.text(r) == "Next").unwrap();
        assert!(next.underlined() && next.color() == LINK);
        assert_eq!(p.act(next.act).map(|a| if let Act::Link(a, b) = a { &source[a as usize..b as usize] } else { "" }), Some("next.html"));
        let find = |t: &str| *p.runs().iter().find(|r| p.text(r) == t).unwrap();
        assert!(find("кава").bold() && !find("Чай &").bold());
        assert_eq!((find("Two").color(), find("One").color(), find("One").act), (0xff0000, BLACK, 0));
        assert!(find("One").x > find("Done").x && find("in").x > find("One").x);
        assert_eq!(p.shapes().iter().filter(|s| s.kind == Kind::Dot).count(), 2);
        assert_eq!(p.title(source, &mut [0; 40]), "Чай & ко");
    }

    #[test]
    fn lines_end_between_words_and_inside_the_page() {
        let long = "слово ".repeat(60);
        let p = lay(&format!("<p>{long}<a href=a>{long}</a><p style='text-align:center'>mid<h1>{}</h1><blockquote>{long}", "щ".repeat(90)));
        assert!(p.runs().iter().all(|r| r.x as i32 >= LEFT && r.x as i32 + r.w as i32 <= RIGHT + 1), "{:?}", p.runs().iter().map(|r| (r.x, r.w)).collect::<Vec<_>>());
        assert!(p.runs().windows(2).all(|w| w[1].y + 20 > w[0].y));
        let letters: usize = p.runs().iter().map(|r| p.text(r).matches("слово").count()).sum();
        assert_eq!(letters, 180);
        assert_eq!(p.runs().iter().map(|r| p.text(r).matches('щ').count()).sum::<usize>(), 90);
        let mid = p.runs().iter().find(|r| p.text(r) == "mid").unwrap();
        assert!((mid.x as i32 + mid.w as i32 / 2 - (LEFT + RIGHT) / 2).abs() <= 1);
        let (from, to) = p.reach(1).unwrap();
        assert!(to - from > 100, "a link over several lines");
        assert!(p.high > p.runs().last().unwrap().y);
    }

    #[test]
    fn pictures_and_forms() {
        let source = "<link rel=icon href=/a.ico><link rel='shortcut icon' href=/b.png><img src=a.jpg width=640 height=320 alt=x><img src=t.png width=1 height=1><img src=v.svg alt='a drawing'>\
            <form action='/s'><input type=hidden name=h value=1><input name=q value='x y'><input type=submit value='Go &amp; look'></form>\
            <form method=post><textarea name=t></textarea><button>Send</button></form><a href='#e'>e</a><p id=e>end";
        let mut p = lay(source);
        assert_eq!(cut(source, p.icon), "/b.png");
        assert_eq!(p.npictures, 1);
        let s = *p.shapes().iter().find(|s| matches!(s.kind, Kind::Picture(0))).unwrap();
        assert_eq!((s.w as i32, s.h), (WIDEST, WIDEST / 2));
        assert_eq!(lines(&p), ["a drawing", "Go &", "look", "Send", "e", "end"]);
        assert_eq!((p.nfields, p.forms[0].get, p.forms[1].get), (5, true, false));
        assert_eq!((cut(source, p.fields[1].value), p.fields[1].form, p.fields[3].form), ("x y", 0, 1));
        let acts: Vec<_> = (1..=p.acts()).map(|n| p.act(n).unwrap()).collect();
        assert_eq!(acts[..4], [Act::Field(1), Act::Send(2), Act::Field(3), Act::Send(4)]);
        assert!(p.mark("e").is_some_and(|y| y > 200));
        // the file has other sides than the page said
        p.pictures[0].real = (100, 400);
        p.pictures[0].asked = (0, 0);
        p.lay(source, &Even, &mut { Widths::EMPTY });
        let s = p.shapes().iter().find(|s| matches!(s.kind, Kind::Picture(0))).unwrap();
        assert_eq!((s.w, s.h), (50, TALLEST));
        p.pictures[0].state = State::Failed;
        p.lay(source, &Even, &mut { Widths::EMPTY });
        assert_eq!(lines(&p)[0], "x a drawing");
    }

    #[test]
    fn a_picture_gets_its_room_as_if_the_page_were_laid_out_again() {
        for source in [
            "<p>a<p id=x><img src=a.jpg><p>b<div style='background:#eee'><p>c<img src=b.jpg><br>d</div><p id=y>e",
            "<center><img src=a.jpg></center>b<blockquote><img src=b.jpg></blockquote>c",
        ] {
            let mut p = lay(source);
            for (n, real, whole) in [(0, (300, 150), true), (1, (100, 90), !source.contains("c<img"))] {
                p.pictures[n as usize].real = real;
                assert_eq!(p.make_room(n), whole, "{n} {source}");
            }
            let of = |p: &Page| (p.runs().iter().map(|r| (r.x, r.y)).collect::<Vec<_>>(), p.shapes().iter().map(|s| (s.x, s.y, s.w, s.h)).collect::<Vec<_>>(), p.high, p.mark("y"));
            if source.contains("c<img") {
                continue;
            }
            let moved = of(&p);
            p.lay(source, &Even, &mut { Widths::EMPTY });
            assert_eq!(moved, of(&p), "{source}");
        }
    }

    #[test]
    fn text_can_be_read_on_every_ground() {
        let p = lay("<body bgcolor=#000000 text=white><p>a<div style='background:#ffffff;color:#fefefe'>b</div>");
        assert_eq!(p.ground, 0);
        let c: Vec<_> = p.runs().iter().map(|r| light(r.color())).collect();
        assert!(c[0] > 150 && c[1] < 100, "{c:?}");
        let area = p.shapes().iter().find(|s| s.kind == Kind::Fill).unwrap();
        assert!(area.h > 15 && area.y <= p.runs()[1].y);
    }

    #[test]
    fn whatever_comes_it_ends() {
        let page = "<div><table><tr><td>a<td>b</table></p></li></div></x><ul></b><li><pre>\n a\n</pre><h1><h2><a href=1><a href=2>x<select><option>o</select><img src=q><b><i></b></i>";
        for i in (0..page.len()).filter(|&i| page.is_char_boundary(i)) {
            lay(&page[..i]);
            lay(&page[i..]);
        }
        let deep = lay(&"<div><b>x".repeat(500));
        assert_eq!(deep.runs().iter().map(|r| deep.text(r).matches('x').count()).sum::<usize>(), 500);
        // more than there is room for
        assert!(lay(&"<p><a href=x>y</a> z ".repeat(9000)).full);
    }
}
