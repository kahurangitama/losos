//! Contacts read from vCard (`.vcf`) files, and the keypad search over them.
use sc_hal::Storage;

pub const MAX: usize = 256;
pub const NAME: usize = 48;
pub const NUMBER: usize = 24;
/// Enough for [`Contacts::encode`] of a full book.
pub const ENCODED_MAX: usize = 2 + MAX * (2 + NAME + NUMBER);

/// Folders searched for `.vcf` files. `/Phone memory/vCard` is where the stock firmware exports contacts.
const FOLDERS: [&str; 3] = ["/", "/vCard", "/Phone memory/vCard"];
const MAX_FILES: usize = 64;

#[derive(Clone, Copy)]
struct Contact {
    name: [u8; NAME],
    name_len: u8,
    number: [u8; NUMBER],
    number_len: u8,
    /// The key that calls this contact when it is held on Home, 2 to 9: the contact is a favourite. 0: it is not.
    key: u8,
}

const EMPTY: Contact = Contact { name: [0; NAME], name_len: 0, number: [0; NUMBER], number_len: 0, key: 0 };

impl Contact {
    fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..self.name_len as usize]).unwrap_or("?")
    }
}

/// What of a contact matches the typed digits: a part of the text, as (first byte, bytes).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Match {
    Name(usize, usize),
    Number(usize, usize),
}

/// The letters of keys 2 to 9 in an alphabet, in capitals.
pub type Alphabet = [&'static str; 8];
pub const LATIN: Alphabet = ["ABC", "DEF", "GHI", "JKL", "MNO", "PQRS", "TUV", "WXYZ"];
pub const CYRILLIC: Alphabet = ["АБВГҐ", "ДЕЄЖЗ", "ИІЇЙ", "КЛМН", "ОПРС", "ТУФХ", "ЦЧШЩ", "ЬЮЯ"];

pub struct Contacts {
    items: [Contact; MAX],
    count: usize,
}

impl Contacts {
    pub const fn new() -> Self {
        Contacts { items: [EMPTY; MAX], count: 0 }
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn name(&self, i: usize) -> &str {
        self.items[i].name()
    }

    /// Empty if the card has no phone number.
    pub fn number(&self, i: usize) -> &str {
        let c = &self.items[i];
        core::str::from_utf8(&c.number[..c.number_len as usize]).unwrap_or("")
    }

    /// The key that calls contact `i` when it is held on Home; 0 if it is not a favourite.
    pub fn key(&self, i: usize) -> u8 {
        self.items[i].key
    }

    /// Make contact `i` the favourite of `key`, in place of the one before; 0 makes it an ordinary contact.
    pub fn set_key(&mut self, i: usize, key: u8) {
        for c in self.items[..self.count].iter_mut().filter(|c| c.key == key) {
            c.key = 0;
        }
        self.items[i].key = key;
    }

    /// The favourite of `key`.
    pub fn favourite(&self, key: u8) -> Option<usize> {
        (0..self.count).find(|&i| key != 0 && self.key(i) == key)
    }

    /// The first key without a favourite.
    pub fn free_key(&self) -> Option<u8> {
        (2..=9).find(|&k| self.favourite(k).is_none())
    }

    /// The letter contact `i` is listed under, a capital; '#' for a name that does not begin with a letter.
    pub fn initial(&self, i: usize) -> char {
        self.name(i).chars().next().map(upper).filter(|c| c.is_alphabetic()).unwrap_or('#')
    }

    /// The first contact listed under `letter` or after it, or the last one.
    pub fn at_letter(&self, letter: char) -> usize {
        (0..self.count).find(|&i| rank(self.initial(i)) >= rank(letter)).unwrap_or(self.count.saturating_sub(1))
    }

    pub fn clear(&mut self) {
        while !self.is_empty() {
            self.remove(self.len() - 1);
        }
    }

    /// Add a contact. `number` keeps only what can be dialled.
    pub fn add(&mut self, name: &str, number: &str) {
        if self.count == MAX {
            return;
        }
        let mut c = EMPTY;
        for b in number.bytes().filter(|b| matches!(b, b'0'..=b'9' | b'+' | b'*' | b'#')) {
            if (c.number_len as usize) < NUMBER {
                c.number[c.number_len as usize] = b;
                c.number_len += 1;
            }
        }
        let name = if name.trim().is_empty() { core::str::from_utf8(&c.number[..c.number_len as usize]).unwrap_or("") } else { name.trim() };
        let mut n = name.len().min(NAME);
        while !name.is_char_boundary(n) {
            n -= 1;
        }
        if n == 0 {
            return;
        }
        let mut stored = [0; NAME];
        stored[..n].copy_from_slice(&name.as_bytes()[..n]);
        c.name = stored;
        c.name_len = n as u8;
        self.items[self.count] = c;
        self.count += 1;
    }

    pub fn is_full(&self) -> bool {
        self.count == MAX
    }

    pub fn remove(&mut self, i: usize) {
        self.items.copy_within(i + 1..self.count, i);
        self.count -= 1;
    }

    /// Add a contact, or replace contact `at`, keeping the list sorted. Returns where it ended up, or `None` if there
    /// is no room or nothing to store.
    pub fn put(&mut self, at: Option<usize>, name: &str, number: &str) -> Option<usize> {
        let usable = !name.trim().is_empty() || number.bytes().any(|b| b.is_ascii_digit());
        if !usable || (at.is_none() && self.is_full()) {
            return None;
        }
        let key = at.map_or(0, |i| self.key(i));
        if let Some(i) = at {
            self.remove(i);
        }
        self.add(name, number);
        self.items[self.count - 1].key = key;
        let new = self.items[self.count - 1];
        self.sort();
        self.position(&new)
    }

    fn position(&self, c: &Contact) -> Option<usize> {
        self.items[..self.count]
            .iter()
            .position(|x| x.name[..x.name_len as usize] == c.name[..c.name_len as usize] && x.number[..x.number_len as usize] == c.number[..c.number_len as usize])
    }

    /// Add the contacts of `other` that are not here yet. Returns how many were added.
    pub fn merge(&mut self, other: &Contacts) -> usize {
        let before = self.count;
        for c in &other.items[..other.count] {
            if self.count < MAX && self.position(c).is_none() {
                self.items[self.count] = *c;
                if self.favourite(c.key).is_some() {
                    self.items[self.count].key = 0;
                }
                self.count += 1;
            }
        }
        let added = self.count - before;
        self.sort();
        added
    }

    /// Serialize the book into `out` (at least [`ENCODED_MAX`] bytes) and return the length. The lengths need six bits;
    /// the two above them hold the key of a favourite, its high half with the name.
    pub fn encode(&self, out: &mut [u8]) -> usize {
        out[..2].copy_from_slice(&(self.count as u16).to_le_bytes());
        let mut n = 2;
        for i in 0..self.count {
            let key = self.key(i);
            for (field, half) in [(self.name(i), key >> 2), (self.number(i), key & 3)] {
                out[n] = field.len() as u8 | half << 6;
                out[n + 1..n + 1 + field.len()].copy_from_slice(field.as_bytes());
                n += 1 + field.len();
            }
        }
        n
    }

    /// Replace the contents with a book written by [`Contacts::encode`]. False (and empty) if `data` is not one.
    pub fn decode(&mut self, data: &[u8]) -> bool {
        self.count = 0;
        let ok = (|| {
            let count = u16::from_le_bytes([*data.first()?, *data.get(1)?]) as usize;
            if count > MAX {
                return None;
            }
            let mut rest = &data[2..];
            for _ in 0..count {
                let mut field = || {
                    let (&len, tail) = rest.split_first()?;
                    let (s, tail) = tail.split_at_checked(len as usize & 63)?;
                    rest = tail;
                    Some((core::str::from_utf8(s).ok()?, len >> 6))
                };
                let ((name, high), (number, low)) = (field()?, field()?);
                self.add(name, number);
                let key = high << 2 | low;
                if self.count > 0 && (2..=9).contains(&key) {
                    self.set_key(self.count - 1, key);
                }
            }
            (self.count == count && rest.is_empty()).then_some(())
        })()
        .is_some();
        if !ok {
            self.count = 0;
        }
        self.sort();
        ok
    }

    fn sort(&mut self) {
        self.items[..self.count].sort_unstable_by(|a, b| a.name().chars().map(rank).cmp(b.name().chars().map(rank)));
    }

    /// Replace the contents with every contact found in the vCard files on `st`.
    pub fn load<S: Storage>(&mut self, st: &mut S) {
        self.count = 0;
        for dir in FOLDERS {
            // Collect the names first: reading a file while listing would disturb the listing.
            let mut names = [[0u8; 64]; MAX_FILES];
            let mut lens = [0usize; MAX_FILES];
            let mut n = 0;
            let _ = st.list_long(dir, &mut |name, _, is_dir| {
                let b = name.as_bytes();
                let vcf = b.len() > 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".vcf");
                if !is_dir && vcf && b[0] != b'.' && b.len() <= 64 && n < MAX_FILES {
                    names[n][..b.len()].copy_from_slice(b);
                    lens[n] = b.len();
                    n += 1;
                }
            });
            for k in 0..n {
                let mut path = [0u8; 96];
                let d = dir.trim_end_matches('/').as_bytes();
                let end = d.len() + 1 + lens[k];
                path[..d.len()].copy_from_slice(d);
                path[d.len()] = b'/';
                path[d.len() + 1..end].copy_from_slice(&names[k][..lens[k]]);
                let Ok(path) = core::str::from_utf8(&path[..end]) else { continue };
                let mut p = Parser::new();
                let mut buf = [0u8; 512];
                let mut off = 0u32;
                while let Ok(got @ 1..) = st.read(path, off, &mut buf) {
                    p.feed(&buf[..got], self);
                    off += got as u32;
                }
                p.finish(self);
            }
        }
        self.sort();
    }

    /// How contact `i` matches what was typed on the keypad. Digits match the start of a word of the name the T9 way
    /// (5 = j, k or l; к, л, м or н) or any part of the number.
    pub fn find(&self, i: usize, typed: &[u8]) -> Option<Match> {
        let name = self.name(i);
        let mut before = ' ';
        for (at, c) in name.char_indices() {
            let starts = before == ' ' && c != ' ';
            before = c;
            if !starts {
                continue;
            }
            let mut letters = name[at..].chars();
            if typed.iter().all(|&d| letters.next().and_then(t9) == Some(d)) {
                return Some(Match::Name(at, name.len() - at - letters.as_str().len()));
            }
        }
        self.number(i).as_bytes().windows(typed.len().max(1)).position(|w| w == typed).map(|at| Match::Number(at, typed.len()))
    }

    pub fn matches(&self, i: usize, typed: &[u8]) -> bool {
        typed.is_empty() || self.find(i, typed).is_some()
    }

    /// The contact a dialled number belongs to, once enough of it is typed to be meaningful.
    pub fn find_number(&self, typed: &[u8]) -> Option<usize> {
        if typed.len() < 3 {
            return None;
        }
        (0..self.count).find(|&i| self.number(i).as_bytes().windows(typed.len()).any(|w| w == typed))
    }
}

impl Default for Contacts {
    fn default() -> Self {
        Self::new()
    }
}

/// The capital of a letter of the languages of the phone.
pub fn upper(c: char) -> char {
    let n = c as u32;
    let up = match n {
        0x61..=0x7a | 0xe0..=0xf6 | 0xf8..=0xfe | 0x430..=0x44f => n - 0x20,
        0x450..=0x45f => n - 0x50,
        0x491 => 0x490,
        _ => n,
    };
    char::from_u32(up).unwrap_or(c)
}

/// The small letter of a capital of [`Alphabet`].
pub fn lower(c: char) -> char {
    match c {
        'A'..='Z' | 'А'..='Я' => char::from_u32(c as u32 + 0x20),
        'Є' | 'І' | 'Ї' => char::from_u32(c as u32 + 0x50),
        'Ґ' => Some('ґ'),
        _ => None,
    }
    .unwrap_or(c)
}

/// The place of a character in the order of names: Latin before Cyrillic, which goes by the Ukrainian alphabet.
fn rank(c: char) -> u32 {
    let c = upper(c);
    let mut n = 0x400;
    for l in CYRILLIC.iter().flat_map(|key| key.chars()) {
        n += 1;
        if l == c {
            return n;
        }
    }
    // the letters of other languages after them
    if ('\u{400}'..'\u{530}').contains(&c) { c as u32 + 0x100 } else { c as u32 }
}

fn t9(c: char) -> Option<u8> {
    let c = match upper(c) {
        'Ё' => 'Е',
        'Ы' | 'Ъ' => 'Щ',
        'Э' => 'Ь',
        c => c,
    };
    if c.is_ascii_digit() {
        return Some(c as u8);
    }
    (0..8).find(|&k| LATIN[k].contains(c) || CYRILLIC[k].contains(c)).map(|k| b'2' + k as u8)
}

const LINE: usize = 256;

/// Streaming vCard 2.1/3.0 reader. Takes `FN` (or `N`) and the first `TEL` of each card.
struct Parser {
    line: [u8; LINE],
    len: usize,
    /// a line break was seen; whether the line has ended depends on the next byte (folding)
    broke: bool,
    name: [u8; 96],
    name_len: usize,
    have_fn: bool,
    tel: [u8; 48],
    tel_len: usize,
}

impl Parser {
    fn new() -> Self {
        Parser { line: [0; LINE], len: 0, broke: false, name: [0; 96], name_len: 0, have_fn: false, tel: [0; 48], tel_len: 0 }
    }

    fn feed(&mut self, bytes: &[u8], out: &mut Contacts) {
        for &b in bytes {
            if b == b'\r' {
                continue;
            }
            if self.broke {
                self.broke = false;
                if b == b' ' || b == b'\t' {
                    continue; // a folded line carries on
                }
                self.line_done(out);
            }
            if b == b'\n' {
                // quoted-printable soft line break
                if self.len > 0 && self.line[self.len - 1] == b'=' && contains(&self.line[..self.len], b"QUOTED-PRINTABLE") {
                    self.len -= 1;
                } else {
                    self.broke = true;
                }
            } else if self.len < LINE {
                self.line[self.len] = b;
                self.len += 1;
            }
        }
    }

    fn finish(&mut self, out: &mut Contacts) {
        self.line_done(out);
    }

    fn line_done(&mut self, out: &mut Contacts) {
        let line = &self.line[..core::mem::take(&mut self.len)];
        let Some(colon) = line.iter().position(|&c| c == b':') else { return };
        let (head, value) = (&line[..colon], &line[colon + 1..]);
        let prop = head.split(|&c| c == b';').next().unwrap_or(head);
        // "item1.TEL" -> "TEL"
        let prop = prop.rsplit(|&c| c == b'.').next().unwrap_or(prop);
        let is = |p: &[u8]| prop.eq_ignore_ascii_case(p);
        if is(b"BEGIN") {
            (self.name_len, self.tel_len, self.have_fn) = (0, 0, false);
        } else if is(b"END") {
            if self.name_len > 0 || self.tel_len > 0 {
                let name = valid_utf8(&self.name[..self.name_len]);
                out.add(name, valid_utf8(&self.tel[..self.tel_len]));
            }
            (self.name_len, self.tel_len, self.have_fn) = (0, 0, false);
        } else if is(b"TEL") && self.tel_len == 0 {
            self.tel_len = value.len().min(self.tel.len());
            self.tel[..self.tel_len].copy_from_slice(&value[..self.tel_len]);
        } else if is(b"FN") || (is(b"N") && !self.have_fn) {
            let qp = contains(head, b"QUOTED-PRINTABLE");
            let mut n = 0;
            let mut i = 0;
            while i < value.len() && n < self.name.len() {
                let mut c = value[i];
                if qp && c == b'=' && i + 2 < value.len() {
                    if let (Some(h), Some(l)) = ((value[i + 1] as char).to_digit(16), (value[i + 2] as char).to_digit(16)) {
                        c = (h * 16 + l) as u8;
                        i += 2;
                    }
                } else if c == b'\\' && i + 1 < value.len() {
                    i += 1;
                    c = value[i];
                } else if c == b';' {
                    c = b' '; // separates the parts of N
                }
                if !(c == b' ' && (n == 0 || self.name[n - 1] == b' ')) {
                    self.name[n] = c;
                    n += 1;
                }
                i += 1;
            }
            self.name_len = n;
            self.have_fn = is(b"FN") && n > 0;
        }
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle))
}

/// The longest valid UTF-8 prefix (a value may have been cut in the middle of a character).
fn valid_utf8(b: &[u8]) -> &str {
    match core::str::from_utf8(b) {
        Ok(s) => s,
        Err(e) => core::str::from_utf8(&b[..e.valid_up_to()]).unwrap_or(""),
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::boxed::Box;

    fn parse(text: &str, chunk: usize) -> Box<Contacts> {
        let mut c = Box::new(Contacts::new());
        let mut p = Parser::new();
        for part in text.as_bytes().chunks(chunk) {
            p.feed(part, &mut c);
        }
        p.finish(&mut c);
        c.sort();
        c
    }

    const CARDS: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Doe;John;;;\r\nFN:John Doe\r\nTEL;TYPE=CELL:+380 (50) 123-45-67\r\nTEL:111\r\nEND:VCARD\r\n\
BEGIN:VCARD\nVERSION:2.1\nN:Smith;Anna\nTEL;CELL:0671112233\nEND:VCARD\n\
BEGIN:VCARD\nFN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:Ren=C3=A9 Du=\nbois\nitem1.TEL:555-0199\nEND:VCARD\n\
BEGIN:VCARD\nFN:Very Long\n  Folded Name\nEND:VCARD";

    #[test]
    fn parses_cards_however_they_are_chunked() {
        for chunk in [1, 7, 512] {
            let c = parse(CARDS, chunk);
            let got: std::vec::Vec<_> = (0..c.len()).map(|i| (c.name(i), c.number(i))).collect();
            assert_eq!(
                got,
                [("John Doe", "+380501234567"), ("René Dubois", "5550199"), ("Smith Anna", "0671112233"), ("Very Long Folded Name", "")],
                "chunk {chunk}"
            );
        }
    }

    #[test]
    fn t9_search() {
        let c = parse(CARDS, 512);
        let hits = |q: &str| (0..c.len()).filter(|&i| c.matches(i, q.as_bytes())).map(|i| c.name(i)).collect::<std::vec::Vec<_>>();
        assert_eq!(hits("5646"), ["John Doe"]);
        assert_eq!(hits("363"), ["John Doe"]); // second word
        assert_eq!(hits("2662"), ["Smith Anna"]);
        assert_eq!(hits("0199"), ["René Dubois"]); // part of a number
        assert!(hits("999999").is_empty());
    }

    #[test]
    fn ukrainian_names() {
        let mut c = Box::new(Contacts::new());
        for (name, number) in [("Ірина Бондар", "+380685903371"), ("Яна", "1"), ("Йосип", "2"), ("ґанна", "3"), ("Галина Мороз", "+380661529044"), ("Дмитро", "4"), ("Zed", "5"), ("Петро Захарчук", "+380983705661")] {
            c.put(None, name, number);
        }
        let names: std::vec::Vec<_> = (0..c.len()).map(|i| c.name(i)).collect();
        assert_eq!(names, ["Zed", "Галина Мороз", "ґанна", "Дмитро", "Ірина Бондар", "Йосип", "Петро Захарчук", "Яна"]);
        assert_eq!((c.initial(2), c.at_letter('Д'), c.at_letter('Е'), c.at_letter('Ю')), ('Ґ', 3, 4, 7));
        let hit = |i, q: &str| c.find(i, q.as_bytes());
        assert_eq!(hit(1, "566"), Some(Match::Name("Галина ".len(), "Мор".len())));
        assert_eq!(hit(6, "566"), Some(Match::Number(9, 3)));
        assert_eq!(hit(4, "566"), None);
    }

    #[test]
    fn favourites() {
        let mut c = parse(CARDS, 512);
        c.set_key(0, 9);
        c.set_key(2, 2);
        c.set_key(1, 9); // takes it over
        assert_eq!((c.key(0), c.favourite(9), c.favourite(2), c.favourite(0), c.free_key()), (0, Some(1), Some(2), None, Some(3)));
        let mut buf = std::vec![0; ENCODED_MAX];
        let n = c.encode(&mut buf);
        let mut d = Box::new(Contacts::new());
        assert!(d.decode(&buf[..n]));
        assert_eq!((d.key(1), d.key(2), d.name(1)), (9, 2, "René Dubois"));
        assert_eq!(d.put(Some(1), "Zoe", "1").map(|i| (i, d.key(i))), Some((3, 9)));
        // both have a favourite of key 9
        assert_eq!(d.merge(&c), 1);
        assert_eq!(d.position(&c.items[1]).map(|i| d.key(i)), Some(0));
    }

    #[test]
    fn add_edit_delete() {
        let mut c = parse(CARDS, 512);
        assert_eq!(c.put(None, "Bob", "123"), Some(0));
        assert_eq!(c.put(Some(0), "Zed", "123"), Some(4));
        assert_eq!(c.len(), 5);
        c.remove(4);
        assert_eq!(c.len(), 4);
        assert_eq!(c.put(None, "  ", ""), None);
        assert_eq!(c.put(Some(0), "", ""), None);
        assert_eq!(c.name(0), "John Doe");
    }

    #[test]
    fn encode_decode_and_merge() {
        let c = parse(CARDS, 512);
        let mut buf = std::vec![0; ENCODED_MAX];
        let n = c.encode(&mut buf);
        let mut d = Box::new(Contacts::new());
        assert!(d.decode(&buf[..n]));
        assert_eq!(d.len(), c.len());
        for i in 0..c.len() {
            assert_eq!((d.name(i), d.number(i)), (c.name(i), c.number(i)));
        }
        assert_eq!(d.merge(&c), 0);
        d.remove(1);
        assert_eq!(d.merge(&c), 1);
        for cut in 0..n {
            assert!(!d.decode(&buf[..cut]), "accepted a book cut at {cut}");
            assert!(d.is_empty());
        }
    }

    #[test]
    fn finds_the_owner_of_a_number() {
        let c = parse(CARDS, 512);
        assert_eq!(c.find_number(b"067111").map(|i| c.name(i)), Some("Smith Anna"));
        assert_eq!(c.find_number(b"06"), None);
    }
}
