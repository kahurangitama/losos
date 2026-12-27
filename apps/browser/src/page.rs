//! A page as rows of text.
use crate::html::{self, Item};
use core::{ops::Range, str};

/// Raw page; what is longer is cut off.
pub const SOURCE: usize = 512 * 1024;
const MAX_ROWS: usize = 4000;
const TEXT: usize = 72;
/// Pixels for a row.
const WIDTH: u32 = 222;

#[derive(Clone, Copy)]
pub struct Row {
    text: [u8; TEXT],
    len: usize,
    /// Where the address of the link is in the source; empty = no link.
    target: (u32, u32),
}

impl Row {
    const EMPTY: Self = Self { text: [0; TEXT], len: 0, target: (0, 0) };

    pub fn text(&self) -> &str {
        str::from_utf8(&self.text[..self.len]).unwrap_or("")
    }
    pub fn target(&self) -> Option<Range<usize>> {
        (self.target.0 < self.target.1).then_some(self.target.0 as usize..self.target.1 as usize)
    }
}

/// About as wide as the small font draws it, rather more.
fn width(ch: char) -> u32 {
    match ch {
        'i' | 'l' | 'j' | 'I' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | 'і' | 'ї' | 'І' | 'Ї' | '’' | '‘' => 4,
        ' ' | 'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '-' | '/' | '"' | '1' | 'г' | 'т' => 6,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '—' | '…' | 'ш' | 'щ' | 'ж' | 'ю' | 'ф' | 'м' | 'ы' | 'Ш' | 'Щ' | 'Ж' | 'Ю' | 'Ф' | 'М' | 'Ы' | 'Д' => 11,
        _ if ch.is_uppercase() => 9,
        _ => 7,
    }
}

/// Puts words together to rows. A row has at most one link.
struct Rows<'a> {
    page: &'a mut Page,
    row: Row,
    wide: u32,
    word: Row,
    word_wide: u32,
    space: bool,
    link: (u32, u32),
}

impl Rows<'_> {
    fn end_row(&mut self) {
        if self.row.len > 0 {
            self.page.push(self.row);
        }
        (self.row, self.wide) = (Row::EMPTY, 0);
    }
    fn end_word(&mut self) {
        let word = core::mem::replace(&mut self.word, Row::EMPTY);
        let wide = core::mem::take(&mut self.word_wide);
        if word.len == 0 {
            return;
        }
        let gap = self.space && self.row.len > 0;
        self.space = false;
        let two_links = self.row.target().is_some() && word.target().is_some() && self.row.target != word.target;
        if self.row.len > 0 && (self.wide + wide + 6 * gap as u32 > WIDTH || self.row.len + word.len + gap as usize > TEXT || two_links) {
            self.end_row();
        } else if gap {
            self.row.text[self.row.len] = b' ';
            self.row.len += 1;
            self.wide += 6;
        }
        self.row.text[self.row.len..self.row.len + word.len].copy_from_slice(&word.text[..word.len]);
        self.row.len += word.len;
        self.wide += wide;
        if word.target().is_some() {
            self.row.target = word.target;
        }
    }
    fn char(&mut self, ch: char) {
        if ch.is_whitespace() {
            self.end_word();
            self.space = true;
        } else if !ch.is_control() && !matches!(ch, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{feff}') {
            if self.word.len + ch.len_utf8() > TEXT || self.word_wide + width(ch) > WIDTH {
                self.end_word();
            }
            self.word.target = self.link;
            ch.encode_utf8(&mut self.word.text[self.word.len..]);
            self.word.len += ch.len_utf8();
            self.word_wide += width(ch);
        }
    }
    fn item(&mut self, item: Item) {
        match item {
            Item::Text(ch) => self.char(ch),
            Item::Title(range) => self.page.title = (range.start as u32, range.end as u32),
            Item::Link(range) => {
                self.end_word();
                self.link = (range.start as u32, range.end as u32);
            }
            Item::EndLink => {
                self.end_word();
                self.link = (0, 0);
            }
            Item::Break | Item::Gap | Item::Main => {
                self.end_word();
                self.end_row();
                self.space = false;
                if matches!(item, Item::Gap) {
                    self.page.gap();
                }
                if matches!(item, Item::Main) {
                    self.page.main.get_or_insert(self.page.count);
                }
            }
        }
    }
}

pub struct Page {
    rows: [Row; MAX_ROWS],
    count: usize,
    title: (u32, u32),
    /// Row where the page itself begins, behind its menus.
    main: Option<usize>,
    /// Not all of the page is in the rows.
    pub cut: bool,
}

impl Page {
    pub const fn new() -> Self {
        Self { rows: [Row::EMPTY; MAX_ROWS], count: 0, title: (0, 0), main: None, cut: false }
    }
    pub fn rows(&self) -> &[Row] {
        &self.rows[..self.count]
    }
    pub fn clear(&mut self) {
        (self.count, self.title, self.main, self.cut) = (0, (0, 0), None, false);
    }
    pub fn main(&self) -> usize {
        self.main.filter(|&row| row < self.count).unwrap_or(0)
    }
    fn push(&mut self, row: Row) {
        match self.rows.get_mut(self.count) {
            Some(slot) => {
                *slot = row;
                self.count += 1;
            }
            None => self.cut = true,
        }
    }
    /// An empty row, but never two.
    fn gap(&mut self) {
        if self.rows().last().is_some_and(|r| r.len > 0) {
            self.push(Row::EMPTY);
        }
    }
    pub fn read(&mut self, source: &str) {
        self.clear();
        let mut rows = Rows { page: self, row: Row::EMPTY, wide: 0, word: Row::EMPTY, word_wide: 0, space: false, link: (0, 0) };
        html::read(source, |item| rows.item(item));
        rows.item(Item::Break);
        while self.rows().last().is_some_and(|r| r.len == 0) {
            self.count -= 1;
        }
    }
    /// A row that is a link to `range` of the source.
    pub fn entry(&mut self, name: &str, range: Range<usize>) {
        let mut row = Row::EMPTY;
        let mut wide = 0;
        for ch in name.chars() {
            wide += width(ch);
            if wide > WIDTH || row.len + ch.len_utf8() > TEXT {
                break;
            }
            ch.encode_utf8(&mut row.text[row.len..]);
            row.len += ch.len_utf8();
        }
        row.target = (range.start as u32, range.end as u32);
        self.push(row);
    }
    pub fn title<'a>(&self, source: &str, to: &'a mut [u8]) -> &'a str {
        let raw = source.get(self.title.0 as usize..self.title.1 as usize).unwrap_or("");
        html::beginning(raw.trim(), to)
    }
}

/// Windows-1251 from 0x80 on; 0 = not used.
const CYRILLIC: [u16; 64] = [
    0x402, 0x403, 0x201a, 0x453, 0x201e, 0x2026, 0x2020, 0x2021, 0x20ac, 0x2030, 0x409, 0x2039, 0x40a, 0x40c, 0x40b, 0x40f, //
    0x452, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0, 0x2122, 0x459, 0x203a, 0x45a, 0x45c, 0x45b, 0x45f, //
    0xa0, 0x40e, 0x45e, 0x408, 0xa4, 0x490, 0xa6, 0xa7, 0x401, 0xa9, 0x404, 0xab, 0xac, 0xad, 0xae, 0x407, //
    0xb0, 0xb1, 0x406, 0x456, 0x491, 0xb5, 0xb6, 0xb7, 0x451, 0x2116, 0x454, 0xbb, 0x458, 0x405, 0x455, 0x457,
];

fn cyrillic(b: u8) -> char {
    let code = match b {
        0..=0x7f => b as u32,
        0x80..=0xbf => CYRILLIC[b as usize - 0x80] as u32,
        0xc0.. => b as u32 - 0xc0 + 0x410,
    };
    char::from_u32(code).filter(|&c| c != '\0').unwrap_or(' ')
}

/// Make the first `len` bytes of `source` UTF-8 in place; the new length, and whether something had to go.
pub fn to_utf8(source: &mut [u8], len: usize) -> (usize, bool) {
    let Err(first) = str::from_utf8(&source[..len]) else { return (len, false) };
    if first.error_len().is_none() {
        return (first.valid_up_to(), false); // cut in the middle of a letter
    }
    let head = &source[..len.min(2048)];
    if !head.windows(12).any(|w| w.eq_ignore_ascii_case(b"windows-1251")) {
        // a few wrong bytes in a page that is UTF-8
        let mut at = 0;
        while let Err(e) = str::from_utf8(&source[at..len]) {
            at += e.valid_up_to();
            let n = e.error_len().unwrap_or(len - at);
            source[at..at + n].fill(b'?');
            at += n;
        }
        return (len, false);
    }
    // letters grow: read from the end of the buffer, write from its start
    let end = source.len();
    source.copy_within(..len, end - len);
    let (mut from, mut to) = (end - len, 0);
    while from < end {
        let ch = cyrillic(source[from]);
        from += 1;
        if to + ch.len_utf8() > from {
            return (to, true);
        }
        ch.encode_utf8(&mut source[to..to + ch.len_utf8()]);
        to += ch.len_utf8();
    }
    (to, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str) -> Box<Page> {
        // too large for the stack of a test
        let mut page = unsafe { Box::<Page>::new_zeroed().assume_init() };
        page.read(source);
        page
    }
    fn texts(page: &Page) -> Vec<&str> {
        page.rows().iter().map(Row::text).collect()
    }

    #[test]
    fn visible_text_and_links() {
        let source = "<!-- omit --><title> Чай &amp; ко </title><p>Чай &amp; кава</p><script>if (a < b) x = '</scripture>';</SCRIPT><a title='a > b' HREF='next.html'>Next</a>, more<style>hide</style><ul><li>One<li>Two</ul>Done<p>";
        let page = read(source);
        assert_eq!(texts(&page), ["Чай & кава", "", "Next, more", "", "- One", "- Two", "", "Done"]);
        assert_eq!(&source[page.rows()[2].target().unwrap()], "next.html");
        assert!(page.rows()[0].target().is_none() && page.rows()[4].target().is_none());
        assert_eq!(page.title(source, &mut [0; 40]), "Чай & ко");
        assert_eq!(page.title(source, &mut [0; 5]), "Ча");
    }

    #[test]
    fn the_text_begins_behind_the_menu() {
        assert_eq!(read("<ul><li>a<li>b</ul><main id=x><h1>T</h1><article>t</article></main>").main(), 3);
        assert_eq!((read("a<p>b").main(), read("a<main>").main()), (0, 0));
    }

    #[test]
    fn rows_end_between_words_and_have_one_link() {
        let long = "слово ".repeat(40);
        let page = read(&long);
        assert!(page.rows().len() > 5 && texts(&page).iter().all(|r| r.split(' ').all(|w| w == "слово")), "{:?}", texts(&page));
        assert_eq!(read(&"ы".repeat(100)).rows().iter().map(|r| r.text().chars().count()).sum::<usize>(), 100);
        let page = read("see <a href=a>one</a> <a href=b>two</a>.");
        assert_eq!(texts(&page), ["see one", "two."]);
        // a link over several rows is one link
        let page = read(&format!("<a href=a>{long}</a>"));
        assert!(page.rows().windows(2).all(|w| w[0].target() == w[1].target() && w[0].target().is_some()));
    }

    #[test]
    fn other_encodings() {
        let mut b = [0; 64];
        let page = b"windows-1251 \xca\xe8\xbf\xe2 \xb3 \xb4";
        b[..page.len()].copy_from_slice(page);
        let (n, cut) = to_utf8(&mut b, page.len());
        assert_eq!((str::from_utf8(&b[..n]).unwrap(), cut), ("windows-1251 Київ і ґ", false));
        let mut b = *b"windows-1251 \xca\xe8\xbf\xe2";
        let n = b.len();
        let (n, cut) = to_utf8(&mut b, n);
        assert!(cut && str::from_utf8(&b[..n]).unwrap().starts_with("windows-1251"));
        let mut b = *b"a\xffb\xd0";
        let n = to_utf8(&mut b, 4).0;
        assert_eq!(&b[..n], b"a?b?");
        let mut b = *b"ab\xd0";
        assert_eq!(to_utf8(&mut b, 3), (2, false));
    }
}
