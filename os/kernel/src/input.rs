//! Text entry for every text field, in the shell and in apps: several presses per letter, or T9.
//!
//! English by several presses is built in. Everything else comes from the modules in `/input` on the card (`sc_abi::input`).
//! Only the header of the chosen module is in memory; the words are read from the card at each key press.
use core::ptr::addr_of_mut;
use sc_abi::{key, text_entry, InputHeader, INPUT_HEADER, INPUT_NAME, INPUT_WORD};
use sc_hal::{Error, Storage};

const DIR: &str = "/input/";
/// Modules that are listed.
const MAX: usize = 5;
/// File name, 8.3.
const FILE: usize = 12;
const PATH: usize = DIR.len() + FILE;
/// How long a letter stays open for another press of the same key.
pub const TAP_MS: u32 = 1000;
const CANDIDATES: usize = 8;
/// The module buffer: a slot is read in pieces of this size.
const CHUNK: usize = 1024;

pub type Code = [u8; 4];
/// Marks T9 in the last byte of a method's code.
const T9: u8 = 0x80;
const ENGLISH: Code = *b"en\0\0";
const ENGLISH_KEYS: [&str; 10] = [" 0", ".,?!'\"-:;()@/1", "abc2", "def3", "ghi4", "jkl5", "mno6", "pqrs7", "tuv8", "wxyz9"];

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub enum Case {
    /// Capital at the start of the text or of each word, as the field wants it.
    Auto = text_entry::CASE_AUTO as u8,
    Lower = text_entry::CASE_LOWER as u8,
    Upper = text_entry::CASE_UPPER as u8,
    Digits = text_entry::CASE_DIGITS as u8,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Used {
    /// Not a key for text entry; the text is as it was.
    No,
    Yes,
    /// The dictionary has no word with these keys; the key was not taken.
    NoWord,
}

#[derive(Clone, Copy)]
struct Module {
    code: Code,
    name: [u8; INPUT_NAME],
    file: [u8; FILE],
    words: bool,
}

pub struct Input {
    list: [Module; MAX],
    len: usize,
    /// The method the user chose, also while its module is missing. Zero: never chosen, which is English.
    wanted: Code,
    method: usize,
    head: InputHeader,
    chunk: [u8; CHUNK],
    pub case: Case,
    every_word: bool,
    /// Key, presses so far, deadline, bytes of the letter at the end of the text.
    tap: Option<(u8, usize, u32, usize)>,
    /// The T9 word being entered: its keys, and how many bytes at the end of the text it takes.
    digits: [u8; INPUT_WORD],
    count: usize,
    tail: usize,
    found: [[u8; INPUT_WORD]; CANDIDATES],
    found_len: usize,
    choice: usize,
}

static mut INPUT: Input = Input::new();

/// The text entry of the OS.
pub fn get() -> &'static mut Input {
    // SAFETY: single-threaded; every caller finishes with it before the next call.
    unsafe { &mut *addr_of_mut!(INPUT) }
}

fn text(b: &[u8]) -> &str {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..n]).unwrap_or("")
}

/// Capital of a Latin or Cyrillic letter; core's own tables are too large for the phone.
fn upper(c: char) -> char {
    let u = c as u32;
    let up = match u {
        0x61..=0x7a | 0xe0..=0xf6 | 0xf8..=0xfe | 0x430..=0x44f => u - 0x20,
        0x450..=0x45f => u - 0x50,
        0x100..=0x137 | 0x14a..=0x177 | 0x490..=0x4bf => u & !1,
        _ => u,
    };
    char::from_u32(up).unwrap_or(c)
}

fn last_char(text: &[u8]) -> Option<char> {
    core::str::from_utf8(text).ok()?.chars().next_back()
}

fn path<'b>(file: &[u8; FILE], buf: &'b mut [u8; PATH]) -> &'b str {
    buf[..DIR.len()].copy_from_slice(DIR.as_bytes());
    buf[DIR.len()..].copy_from_slice(file);
    text(buf)
}

fn read_all<S: Storage>(st: &mut S, path: &str, at: u32, buf: &mut [u8]) -> Result<(), Error> {
    let mut n = 0;
    while n < buf.len() {
        match st.read(path, at.wrapping_add(n as u32), &mut buf[n..])? {
            0 => return Err(Error::NotFound),
            k => n += k,
        }
    }
    Ok(())
}

impl Input {
    pub const fn new() -> Self {
        Input {
            list: [Module { code: [0; 4], name: [0; INPUT_NAME], file: [0; FILE], words: false }; MAX],
            len: 0,
            wanted: [0; 4],
            method: 0,
            head: InputHeader::EMPTY,
            chunk: [0; CHUNK],
            case: Case::Auto,
            every_word: false,
            tap: None,
            digits: [0; INPUT_WORD],
            count: 0,
            tail: 0,
            found: [[0; INPUT_WORD]; CANDIDATES],
            found_len: 0,
            choice: 0,
        }
    }

    /// Method `i`: its module (`None` = built in) and whether it is T9.
    fn at(&self, i: usize) -> Option<(Option<usize>, bool)> {
        let modules = self.list[..self.len].iter().enumerate();
        let of_modules = modules.flat_map(|(k, m)| [(m.code != ENGLISH, false), (m.words, true)].into_iter().filter(|x| x.0).map(move |x| (Some(k), x.1)));
        core::iter::once((None, false)).chain(of_modules).nth(i)
    }

    fn code_at(&self, i: usize) -> Code {
        let Some((Some(k), t9)) = self.at(i) else { return ENGLISH };
        let mut c = self.list[k].code;
        c[3] |= if t9 { T9 } else { 0 };
        c
    }

    /// Number of layouts to choose from; 0 is always English.
    pub fn count(&self) -> usize {
        (0..).take_while(|&i| self.at(i).is_some()).count()
    }

    /// The layout in use.
    pub fn method(&self) -> usize {
        self.method
    }

    /// "English", "Українська T9"...: the name, and whether to add " T9" to it.
    pub fn name(&self, i: usize) -> Option<(&str, bool)> {
        self.at(i).map(|(m, t9)| (m.map_or("English", |k| text(&self.list[k].name)), t9))
    }

    /// What the letter keys write: the letters of key `d` in the chosen layout, the digit last.
    pub fn letters(&self, d: u8) -> &str {
        if self.method == 0 { ENGLISH_KEYS[d as usize] } else { self.head.key(d as usize) }
    }

    /// The letter still being chosen at the end of the text by pressing a key again: the key, the place of the letter
    /// in [`Input::letters`], its length in bytes.
    pub fn tapping(&self, now: u32) -> Option<(u8, usize, usize)> {
        let (d, presses, _, bytes) = self.tap.filter(|t| now.wrapping_sub(t.2) >= u32::MAX / 2)?;
        Some((d, presses % self.letters(d).chars().count().max(1), bytes))
    }

    /// The chosen layout, to be saved and given back to [`Input::want`].
    pub fn code(&self) -> Code {
        self.wanted
    }

    /// Choose the layout with this code at the next [`Input::scan`].
    pub fn want(&mut self, code: Code) {
        self.wanted = code;
    }

    /// Look for modules on the card and load the chosen one.
    pub fn scan<S: Storage>(&mut self, st: &mut S) {
        self.accept();
        self.len = 0;
        let mut files = [[0u8; FILE]; MAX];
        let mut n = 0;
        let _ = st.list(&DIR[..DIR.len() - 1], &mut |name, _| {
            let b = name.as_bytes();
            if n < MAX && !name.starts_with('.') && b.len() <= FILE && b.len() > 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".inp") {
                files[n][..b.len()].copy_from_slice(b);
                n += 1;
            }
        });
        for file in &files[..n] {
            let Some(h) = Self::header(st, file) else { continue };
            if self.list[..self.len].iter().any(|m| m.code == h.code()) || h.code()[3] & T9 != 0 {
                continue;
            }
            let mut m = Module { code: h.code(), name: [0; INPUT_NAME], file: *file, words: h.words() > 0 };
            m.name[..h.name().len()].copy_from_slice(h.name().as_bytes());
            // English next to the built-in one
            let at = if m.code == ENGLISH { 0 } else { self.len };
            self.list.copy_within(at..self.len, at + 1);
            self.list[at] = m;
            self.len += 1;
        }
        let i = (0..self.count()).find(|&i| self.code_at(i) == self.wanted).unwrap_or(0);
        self.load(st, i);
    }

    fn header<S: Storage>(st: &mut S, file: &[u8; FILE]) -> Option<InputHeader> {
        let mut raw = [0u8; INPUT_HEADER];
        read_all(st, path(file, &mut [0; PATH]), 0, &mut raw).ok()?;
        InputHeader::parse(raw)
    }

    fn load<S: Storage>(&mut self, st: &mut S, i: usize) -> bool {
        self.accept();
        self.method = 0;
        match self.at(i) {
            Some((None, _)) => true,
            Some((Some(k), _)) => match Self::header(st, &self.list[k].file) {
                Some(h) => {
                    (self.head, self.method) = (h, i);
                    true
                }
                None => false,
            },
            None => false,
        }
    }

    /// Change to layout `i`. False (and English) if its module cannot be read.
    pub fn select<S: Storage>(&mut self, st: &mut S, i: usize) -> bool {
        let ok = self.load(st, i);
        self.wanted = self.code_at(self.method);
        ok
    }

    /// Start with a text field. `every_word`: names, with a capital at each word; otherwise only the first letter gets one.
    pub fn open(&mut self, every_word: bool) {
        self.accept();
        self.case = Case::Auto;
        self.every_word = every_word;
    }

    /// The word or letter being entered is final. Call it before the text is used or changed by something else.
    pub fn accept(&mut self) {
        self.tap = None;
        (self.count, self.tail, self.found_len, self.choice) = (0, 0, 0, 0);
    }

    /// The digits of the word being composed.
    pub fn typed(&self) -> &[u8] {
        &self.digits[..self.count]
    }

    /// Which of how many words with the keys pressed is shown; `None` while no T9 word is being entered.
    pub fn choice(&self) -> Option<(usize, usize)> {
        (self.count > 0).then_some((self.choice, self.found_len))
    }

    /// Write word `n` of those offered, in lower case, into `out`; returns its length.
    pub fn word(&self, n: usize, out: &mut [u8; 2 * INPUT_WORD]) -> usize {
        let mut len = 0;
        for c in self.found[n % CANDIDATES][..self.count].iter().filter_map(|&l| self.head.letter(l)).filter(|c| c.len_utf8() <= 2) {
            len += c.encode_utf8(&mut out[len..]).len();
        }
        len
    }

    /// Bytes at the end of the text that belong to the T9 word being entered.
    pub fn composing(&self) -> usize {
        self.tail
    }

    fn capital(&self, before: &[u8]) -> bool {
        match self.case {
            Case::Upper => true,
            Case::Auto => match last_char(before) {
                None => true,
                Some(c) => self.every_word && (c == ' ' || c == '-'),
            },
            _ => false,
        }
    }

    /// Handle key `k` for `buf[..*len]`, which is UTF-8.
    pub fn key<S: Storage>(&mut self, st: &mut S, k: u16, buf: &mut [u8], len: &mut usize, now: u32) -> Used {
        if self.tail > *len {
            self.accept(); // the caller changed the text
        }
        if self.tap.is_some_and(|t| now.wrapping_sub(t.2) < u32::MAX / 2 || t.3 > *len) {
            self.tap = None;
        }
        let t9 = self.at(self.method).is_some_and(|m| m.1) && self.case != Case::Digits;
        match k {
            key::POUND => {
                self.tap = None;
                self.case = match self.case {
                    Case::Auto => Case::Lower,
                    Case::Lower => Case::Upper,
                    Case::Upper => Case::Digits,
                    Case::Digits => Case::Auto,
                };
                if self.count > 0 {
                    if self.case == Case::Digits {
                        self.accept();
                    } else {
                        self.show(buf, len);
                    }
                }
            }
            key::RIGHT => self.accept(),
            key::LEFT => {
                let next = (self.method + 1) % self.count();
                self.select(st, next);
            }
            key::STAR if self.count > 0 => {
                self.choice = (self.choice + 1) % self.found_len.max(1);
                self.show(buf, len);
            }
            key::STAR => self.press(1, buf, len, now),
            key::SOFT_R if self.count > 0 => {
                self.count -= 1;
                self.choice = 0;
                if self.count > 0 && self.look_up(st) {
                    self.show(buf, len);
                } else {
                    *len -= self.tail;
                    self.accept();
                }
            }
            key::SOFT_R => {
                self.tap = None;
                let Some(c) = last_char(&buf[..*len]) else { return Used::No };
                *len -= c.len_utf8();
            }
            _ if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) => {
                let d = (k - key::DIGIT0) as u8;
                if !t9 || d == 0 || (d == 1 && self.count == 0) {
                    self.count = 0;
                    self.tail = 0;
                    if t9 && d == 0 {
                        self.accept();
                        self.put(' ', buf, len); // never cycles: the next 0 is another space
                    } else {
                        self.press(d, buf, len, now);
                    }
                } else if self.count == INPUT_WORD {
                    return Used::NoWord;
                } else {
                    let old = (self.found, self.found_len, self.choice);
                    self.tap = None;
                    self.digits[self.count] = d;
                    self.count += 1;
                    self.choice = 0;
                    if self.look_up(st) && self.show(buf, len) {
                        return Used::Yes;
                    }
                    self.count -= 1;
                    (self.found, self.found_len, self.choice) = old;
                    if d == 1 {
                        // no apostrophe fits here, so the word is complete
                        self.accept();
                        self.press(1, buf, len, now);
                        return Used::Yes;
                    }
                    if self.count == 0 {
                        self.accept();
                    }
                    return Used::NoWord;
                }
            }
            _ => return Used::No,
        }
        Used::Yes
    }

    fn put(&mut self, c: char, buf: &mut [u8], len: &mut usize) -> bool {
        let n = c.len_utf8();
        if *len + n > buf.len() {
            return false;
        }
        c.encode_utf8(&mut buf[*len..]);
        *len += n;
        true
    }

    /// Several presses per letter.
    fn press(&mut self, d: u8, buf: &mut [u8], len: &mut usize, now: u32) {
        if self.case == Case::Digits {
            self.put((b'0' + d) as char, buf, len);
            return;
        }
        let presses = match self.tap.take() {
            Some((key, n, _, bytes)) if key == d => {
                *len -= bytes;
                n + 1
            }
            _ => 0,
        };
        let keys = self.letters(d);
        let Some(c) = keys.chars().nth(presses % keys.chars().count().max(1)) else { return };
        let c = if self.capital(&buf[..*len]) { upper(c) } else { c };
        if self.put(c, buf, len) {
            self.tap = Some((d, presses, now.wrapping_add(TAP_MS), c.len_utf8()));
        }
    }

    /// Put the chosen word at the end of the text. False if it does not fit; the text is then as it was.
    fn show(&mut self, buf: &mut [u8], len: &mut usize) -> bool {
        let word = self.found[self.choice];
        let letters = || word[..self.count].iter().filter_map(|&l| self.head.letter(l));
        let start = *len - self.tail;
        let first = self.capital(&buf[..start]);
        let all = self.case == Case::Upper;
        let cased = letters().enumerate().map(|(i, c)| if all || (i == 0 && first) { upper(c) } else { c });
        if start + letters().map(char::len_utf8).sum::<usize>() > buf.len() {
            return false;
        }
        let mut n = start;
        for c in cased {
            n += c.encode_utf8(&mut buf[n..]).len();
        }
        (*len, self.tail) = (n, n - start);
        true
    }

    /// Fill `found` with the words that have exactly the keys pressed, then with beginnings of longer ones. False if there are none.
    fn look_up<S: Storage>(&mut self, st: &mut S) -> bool {
        let Some((Some(k), true)) = self.at(self.method) else { return false };
        let mut p = [0; PATH];
        let p = path(&self.list[k].file, &mut p);
        let (head, chunk) = (&self.head, &mut self.chunk);
        let want = &self.digits[..self.count];
        let mut ends = [0u8; 8];
        if read_all(st, p, head.index_entry(want), &mut ends).is_err() {
            return false;
        }
        let entry = |i: usize| u32::from_le_bytes([ends[i], ends[i + 1], ends[i + 2], ends[i + 3]]);
        let (mut at, end) = (entry(0), entry(4));
        let mut starts = [[0u8; INPUT_WORD]; CANDIDATES];
        let (mut exact, mut longer) = (0, 0);
        while at < end && exact < CANDIDATES {
            let n = ((end - at) as usize).min(CHUNK);
            if read_all(st, p, head.words_at().wrapping_add(at), &mut chunk[..n]).is_err() {
                break;
            }
            let mut i = 0;
            while i < n && i + 1 + chunk[i] as usize <= n {
                let w = &chunk[i + 1..i + 1 + chunk[i] as usize];
                i += 1 + w.len();
                if w.len() < want.len() || w.len() > INPUT_WORD || !w.iter().zip(want).all(|(&l, &d)| head.digit(l) == d) {
                    continue;
                }
                let start = &w[..want.len()];
                let (list, count) = if w.len() == want.len() { (&mut self.found, &mut exact) } else { (&mut starts, &mut longer) };
                if *count < CANDIDATES && !list[..*count].iter().any(|f| f[..want.len()] == *start) {
                    list[*count][..want.len()].copy_from_slice(start);
                    *count += 1;
                }
            }
            if i == 0 {
                break; // damaged
            }
            at += i as u32;
        }
        for s in &starts[..longer] {
            if exact < CANDIDATES && !self.found[..exact].iter().any(|f| f[..want.len()] == s[..want.len()]) {
                self.found[exact] = *s;
                exact += 1;
            }
        }
        self.found_len = exact;
        exact > 0
    }
}

impl Default for Input {
    fn default() -> Self {
        Self::new()
    }
}

/// For places without a card: only the built-in layout works.
pub struct NoCard;

impl Storage for NoCard {
    fn list(&mut self, _: &str, _: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        Err(Error::NotFound)
    }
    fn read(&mut self, _: &str, _: u32, _: &mut [u8]) -> Result<usize, Error> {
        Err(Error::NotFound)
    }
}
