//! What there is to read in a letter: its parts, however they are nested and encoded, become plain text. A letter comes in pieces from a
//! slow network, so this reads what is there and tells whether the rest is needed.
use losos_mail::{charset::{self, Charset}, mime, Buf};

/// Parts within parts; deeper ones are left out.
const DEEP: u8 = 5;

/// The text; what does not fit is left out.
pub struct Text<'a> {
    pub buf: &'a mut [u8],
    pub len: usize,
    pub full: bool,
}
impl<'a> Text<'a> {
    pub fn new(buf: &'a mut [u8]) -> Self {
        Text { buf, len: 0, full: false }
    }
    fn push(&mut self, s: &str) {
        match self.buf.get_mut(self.len..self.len + s.len()).filter(|_| !self.full) {
            Some(to) => {
                to.copy_from_slice(s.as_bytes());
                self.len += s.len();
            }
            None => self.full = true,
        }
    }
    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
    /// How many of these the text ends with.
    fn ends(&self, c: u8) -> usize {
        self.buf[..self.len].iter().rev().take_while(|b| **b == c).count()
    }
    fn trim(&mut self) {
        self.len = self.text().trim_end().len();
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Found {
    /// Files that came with it, as far as they were seen.
    pub files: u16,
    /// All of the text is there.
    pub done: bool,
}

/// `fields`: those of the letter, `body`: the first of its bytes, `whole`: there are no more.
pub fn read(fields: &[u8], body: &[u8], whole: bool, out: &mut Text, names: &mut Buf<160>) -> Found {
    let mut w = Walk { out, names, found: Found::default(), deep: 0 };
    let done = w.part(fields, body, whole, true);
    w.out.trim();
    w.found.done = done || whole || w.out.full;
    w.found
}

struct Walk<'a, 'b> {
    out: &'a mut Text<'b>,
    names: &'a mut Buf<160>,
    found: Found,
    deep: u8,
}

/// `; key=value` or `; key="value"` of a field.
pub fn param<'a>(field: &'a [u8], key: &str) -> Option<&'a [u8]> {
    let mut at = 0;
    while let Some(n) = field[at..].iter().position(|&b| b == b';') {
        at += n + 1;
        let rest = field[at..].trim_ascii_start();
        let Some(v) = rest.get(..key.len()).filter(|k| k.eq_ignore_ascii_case(key.as_bytes())).and_then(|_| rest[key.len()..].trim_ascii_start().strip_prefix(b"=")) else { continue };
        let v = v.trim_ascii_start();
        return Some(match v.strip_prefix(b"\"") {
            Some(q) => &q[..q.iter().position(|&b| b == b'"').unwrap_or(q.len())],
            None => v[..v.iter().position(|&b| b == b';').unwrap_or(v.len())].trim_ascii_end(),
        });
    }
    None
}

fn kind(field: &[u8]) -> &[u8] {
    field[..field.iter().position(|&b| b == b';').unwrap_or(field.len())].trim_ascii()
}
fn starts(s: &[u8], with: &str) -> bool {
    s.get(..with.len()).is_some_and(|x| x.eq_ignore_ascii_case(with.as_bytes()))
}

/// The next line that is this boundary, from `at` on: where the text before it ends, where the line ends, whether it is the last one.
fn border(body: &[u8], mark: &[u8], at: usize) -> Option<(usize, usize, bool)> {
    let mut line = at;
    loop {
        let rest = &body[line..];
        let end = rest.iter().position(|&b| b == b'\n').map(|n| line + n + 1);
        if let Some(tail) = rest.strip_prefix(b"--").and_then(|r| r.strip_prefix(mark)) {
            // a line that is not all there may be another one
            let last = tail.starts_with(b"--");
            if last || end.is_some() {
                let before = body[..line].strip_suffix(b"\n").map_or(line, |b| b.strip_suffix(b"\r").unwrap_or(b).len());
                return Some((before.max(at.min(line)), end.unwrap_or(body.len()), last));
            }
        }
        line = end.filter(|&e| e < body.len())?;
    }
}

impl Walk<'_, '_> {
    /// One part. `closed`: nothing of it is missing. True if its text is all there.
    fn part(&mut self, fields: &[u8], body: &[u8], closed: bool, top: bool) -> bool {
        let field = |name: &[u8], to: &mut Buf<1024>| {
            // one that is too long keeps its beginning
            let _ = mime::header(fields, name, to);
        };
        let (mut sort, mut code, mut place) = (Buf::new(), Buf::new(), Buf::new());
        field(b"Content-Type", &mut sort);
        field(b"Content-Transfer-Encoding", &mut code);
        field(b"Content-Disposition", &mut place);
        let sort = sort.as_slice();
        let k = kind(sort);
        if starts(k, "multipart/") {
            let Some(mark) = param(sort, "boundary").filter(|m| !m.is_empty() && self.deep < DEEP) else { return closed };
            self.deep += 1;
            let done = self.parts(mark, starts(k, "multipart/alternative"), body, closed);
            self.deep -= 1;
            return done;
        }
        let text = k.is_empty() && top || starts(k, "text/");
        if !text || starts(place.as_slice(), "attachment") {
            self.file(sort, place.as_slice());
            return false;
        }
        let from = self.out.len;
        if from > 0 {
            self.out.trim();
            self.out.push("\n\n");
        }
        let set = Charset::named(param(sort, "charset").unwrap_or(b"utf-8"));
        if starts(k, "text/html") {
            let mut html = Html::new(self.out);
            decode(code.as_slice(), body, set, &mut |s| s.chars().for_each(|c| html.letter(c)));
        } else {
            let out = &mut *self.out;
            decode(code.as_slice(), body, set, &mut |s| {
                for c in s.chars() {
                    match c {
                        '\n' if out.ends(b'\n') > 1 => {}
                        '\n' => out.push("\n"),
                        '\t' => out.push("  "),
                        c if c.is_control() || unseen(c) => {}
                        c => out.push(c.encode_utf8(&mut [0; 4])),
                    }
                }
            });
        }
        let blank = self.out.text()[from..].trim().is_empty();
        if blank {
            self.out.len = from;
        }
        closed && !blank
    }

    fn parts(&mut self, mark: &[u8], choice: bool, body: &[u8], closed: bool) -> bool {
        let Some((_, mut at, mut last)) = border(body, mark, 0) else { return false };
        let mut any = false;
        while !last {
            let next = border(body, mark, at);
            let (end, whole) = next.map_or((body.len(), closed), |n| (n.0.max(at), true));
            let part = &body[at..end];
            // its fields end with an empty line
            let head = if part.starts_with(b"\r\n") || part.starts_with(b"\n") { Some(0) } else { part.windows(2).enumerate().find(|(i, w)| w == b"\n\n" || w == b"\n\r" && part.get(i + 2) == Some(&b'\n')).map(|(i, _)| i + 1) };
            if let Some(head) = head {
                let (fields, text) = part.split_at(head);
                let text = text.strip_prefix(b"\r\n").or(text.strip_prefix(b"\n")).unwrap_or(text);
                let had = self.out.len;
                // of a choice the first with text is taken: plain text comes before HTML
                // Once a text is complete the rest is not waited for: the letter may be long, and the network is slow.
                if !(choice && any) && self.part(fields, text, whole, false) {
                    return true;
                }
                any |= self.out.len > had;
            }
            let Some(n) = next else { return false };
            (at, last) = (n.1, n.2);
        }
        any
    }

    fn file(&mut self, sort: &[u8], place: &[u8]) {
        // pictures of the letter itself are no files
        if starts(sort, "image/") && !starts(place, "attachment") {
            return;
        }
        self.found.files += 1;
        let Some(name) = param(place, "filename").or(param(sort, "name")) else { return };
        let mut plain = Buf::<96>::new();
        mime::decode_words(name, &mut plain);
        if self.names.len() + plain.len() + 2 <= 160 {
            if !self.names.is_empty() {
                let _ = self.names.extend(b", ");
            }
            let _ = self.names.extend(plain.as_slice());
        }
    }
}

/// Marks without a picture that advertisers fill lines with.
fn unseen(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{fe00}'..='\u{fe0f}')
}

/// Undo the encoding of a part. Nothing is an error: what cannot be read is left out.
fn decode(code: &[u8], body: &[u8], set: Charset, emit: &mut dyn FnMut(&str)) {
    // room for one more than fits a letter's beginning
    let (mut held, mut n) = ([0u8; 64], 0);
    let mut byte = |b: Option<u8>| {
        if let Some(b) = b {
            held[n] = b;
            n += 1;
        }
        if n == held.len() || b.is_none() {
            let left = charset::read(set, &held[..n], emit);
            held.copy_within(n - left..n, 0);
            n = left;
        }
    };
    if starts(code, "base64") {
        let (mut bits, mut have) = (0u32, 0);
        for &b in body {
            let v = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' => break,
                _ => continue,
            };
            bits = bits << 6 | v as u32;
            have += 6;
            if have >= 8 {
                have -= 8;
                byte(Some((bits >> have) as u8));
            }
        }
    } else if starts(code, "quoted-printable") {
        let hex = |b: Option<&u8>| (*b? as char).to_digit(16);
        let mut i = 0;
        while i < body.len() {
            let b = body[i];
            i += 1;
            if b != b'=' {
                byte(Some(b));
            } else if let (Some(h), Some(l)) = (hex(body.get(i)), hex(body.get(i + 1))) {
                byte(Some((h << 4 | l) as u8));
                i += 2;
            } else {
                // the line goes on
                while body.get(i).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r')) {
                    i += 1;
                }
                i += (body.get(i) == Some(&b'\n')) as usize;
            }
        }
    } else {
        body.iter().for_each(|&b| byte(Some(b)));
    }
    byte(None);
}

/// Text out of HTML: no colours, no pictures, no addresses of links.
struct Html<'a, 'b> {
    out: &'a mut Text<'b>,
    state: In,
    name: [u8; 10],
    len: usize,
    /// The element whose contents nobody is to see.
    skip: Option<&'static str>,
    last: [char; 2],
    space: bool,
    start: usize,
}
#[derive(Clone, Copy, PartialEq)]
enum In {
    Text,
    Name,
    /// Within a tag; the quote that is open.
    Tag(Option<char>),
    Comment,
    Entity,
}

impl<'a, 'b> Html<'a, 'b> {
    fn new(out: &'a mut Text<'b>) -> Self {
        let start = out.len;
        Html { out, state: In::Text, name: [0; 10], len: 0, skip: None, last: [' '; 2], space: false, start }
    }

    fn letter(&mut self, c: char) {
        match self.state {
            In::Text => match c {
                '<' => (self.state, self.len) = (In::Name, 0),
                '&' if self.skip.is_none() => (self.state, self.len) = (In::Entity, 0),
                c => self.show(c),
            },
            In::Name if self.len == 0 && !(c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) => {
                self.state = In::Text;
                self.show('<');
                self.letter(c);
            }
            In::Name if c.is_ascii_alphanumeric() || matches!(c, '/' | '!' | '-') && !(c == '/' && self.len > 0) => {
                self.keep(c);
                if &self.name[..self.len] == b"!--" {
                    (self.state, self.last) = (In::Comment, [' '; 2]);
                }
            }
            In::Name => {
                self.tag();
                self.state = if c == '>' { In::Text } else { In::Tag(None) };
            }
            In::Tag(None) => match c {
                '>' => self.state = In::Text,
                '"' | '\'' => self.state = In::Tag(Some(c)),
                _ => {}
            },
            In::Tag(Some(q)) => {
                if c == q {
                    self.state = In::Tag(None);
                }
            }
            In::Comment => {
                if c == '>' && self.last == ['-', '-'] {
                    self.state = In::Text;
                }
                self.last = [self.last[1], c];
            }
            In::Entity => match c {
                ';' => {
                    self.state = In::Text;
                    let c = entity(&self.name[..self.len]);
                    self.show(c);
                }
                c if (c.is_ascii_alphanumeric() || c == '#') && self.len < self.name.len() => self.keep(c),
                c => {
                    // it was no entity
                    self.state = In::Text;
                    self.show('&');
                    let (name, n) = (self.name, self.len);
                    name[..n].iter().for_each(|&b| self.show(b as char));
                    self.letter(c);
                }
            },
        }
    }

    fn keep(&mut self, c: char) {
        if self.len < self.name.len() {
            self.name[self.len] = c.to_ascii_lowercase() as u8;
            self.len += 1;
        }
    }

    fn show(&mut self, c: char) {
        if self.skip.is_some() || unseen(c) {
            return;
        }
        if c.is_whitespace() {
            self.space = true;
            return;
        }
        if c.is_control() {
            return;
        }
        if core::mem::take(&mut self.space) && self.out.len > self.start && self.out.ends(b'\n') == 0 {
            self.out.push(" ");
        }
        self.out.push(c.encode_utf8(&mut [0; 4]));
    }

    fn lines(&mut self, n: usize) {
        self.space = false;
        if self.out.len > self.start {
            for _ in self.out.ends(b'\n')..n {
                self.out.push("\n");
            }
        }
    }

    fn tag(&mut self) {
        let name = self.name;
        let name = core::str::from_utf8(&name[..self.len]).unwrap_or("");
        let (end, name) = name.strip_prefix('/').map_or((false, name), |n| (true, n));
        if let Some(s) = self.skip {
            if end && name == s {
                self.skip = None;
            }
            return;
        }
        match name {
            "style" | "script" | "head" | "title" if !end => self.skip = ["style", "script", "head", "title"].into_iter().find(|s| *s == name),
            "br" => {
                self.space = false;
                if self.out.ends(b'\n') < 2 && self.out.len > self.start {
                    self.out.push("\n");
                }
            }
            "p" | "h1" | "h2" | "h3" | "h4" | "table" | "ul" | "ol" | "blockquote" | "hr" => self.lines(2),
            "div" | "tr" | "section" | "center" => self.lines(1),
            "li" if !end => {
                self.lines(1);
                self.out.push("• ");
            }
            "td" | "th" => self.space = true,
            _ => {}
        }
    }
}

fn entity(name: &[u8]) -> char {
    let name = core::str::from_utf8(name).unwrap_or("");
    if let Some(n) = name.strip_prefix('#') {
        let code = n.strip_prefix('x').map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
        return code.and_then(char::from_u32).unwrap_or(' ');
    }
    const NAMES: [(&str, char); 22] = [
        ("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'), ("apos", '\''), ("nbsp", ' '), ("laquo", '«'), ("raquo", '»'), ("mdash", '—'), ("ndash", '–'), ("hellip", '…'),
        ("copy", '©'), ("reg", '®'), ("trade", '™'), ("euro", '€'), ("bull", '•'), ("middot", '·'), ("rsquo", '’'), ("lsquo", '‘'), ("ldquo", '“'), ("rdquo", '”'), ("deg", '°'),
    ];
    NAMES.iter().find(|n| n.0 == name).map_or('\u{200b}', |n| n.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(fields: &str, body: &[u8], whole: bool) -> (String, Found, String) {
        let (mut buf, mut names) = ([0; 4000], Buf::new());
        let mut t = Text::new(&mut buf);
        let f = read(fields.as_bytes(), body, whole, &mut t, &mut names);
        (t.text().to_string(), f, names.text().unwrap().to_string())
    }

    #[test]
    fn plain_letters() {
        assert_eq!(all("", "Привіт\r\n\r\n\r\n\r\nсвіт\r\n".as_bytes(), true).0, "Привіт\n\nсвіт");
        assert_eq!(all("Content-Type: text/plain; charset=\"windows-1251\"\r\nContent-Transfer-Encoding: base64\r\n\r\n", b"yui/\r\n4g==\r\n", true).0, "Київ");
        assert_eq!(all("Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: Quoted-Printable\r\n\r\n", b"=D0=9A=D0=B8=D1=97=D0=\r\n=B2 1=3D1 =ZZ", true).0, "Київ 1=1 ZZ");
        let f = all("", b"half", false).1;
        assert!(!f.done);
    }

    const TWO: &str = "Content-Type: multipart/alternative;\r\n boundary=\"b1\"\r\n\r\n";

    #[test]
    fn of_a_choice_the_plain_text_is_taken_and_the_rest_not_waited_for() {
        let body = b"junk\r\n--b1\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHello --b1 there\r\n--b1\r\nContent-Type: text/html\r\n\r\n<p>Hel";
        assert_eq!(all(TWO, body, false), ("Hello --b1 there".into(), Found { files: 0, done: true }, "".into()));
        // not yet whole
        for n in 0..79 {
            let f = all(TWO, &body[..n], false);
            assert!(!f.1.done, "{n}: {f:?}");
        }
        // the plain one is empty
        let body = b"--b1\r\nContent-Type: text/plain\r\n\r\n \r\n--b1\r\nContent-Type: text/html\r\n\r\n<b>Only</b> here\r\n--b1--\r\n";
        assert_eq!(all(TWO, body, false).0, "Only here");
    }

    #[test]
    fn nested_parts_and_files() {
        let head = "Content-Type: multipart/mixed; boundary=out\r\n\r\n";
        let body = "--out\r\nContent-Type: application/pdf; name=\"=?utf-8?B?0KDQsNGF0YPQvdC+0LoucGRm?=\"\r\nContent-Disposition: attachment\r\n\r\nJVBERi0=\r\n--out\r\nContent-Type: multipart/related; boundary=in\r\n\r\n--in\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<html><head><title>T</title><style>p{a:b}</style></head><body><!-- x > --><p>Рахунок&nbsp;&mdash; <a href=\"a>b\">тут</a></p><ul><li>1<li>2</ul>&#8202;5 &lt; 6 & 7</body>\r\n--in\r\nContent-Type: image/png\r\n\r\nxx\r\n--in--\r\n--out--\r\n";
        let (t, f, names) = all(head, body.as_bytes(), true);
        assert_eq!(t, "Рахунок — тут\n\n• 1\n• 2\n\n5 < 6 & 7");
        assert_eq!((f, names.as_str()), (Found { files: 1, done: true }, "Рахунок.pdf"));
        assert!(all(head, body.as_bytes(), false).1.done);
    }

    #[test]
    fn nonsense_does_no_harm() {
        let seed = format!("{TWO}--b1\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: base64\r\n\r\nPGI+\u{457}<!--&#x;\r\n--b1--");
        let mut x = 5u32;
        for _ in 0..4000 {
            let mut b = seed.clone().into_bytes();
            for _ in 0..4 {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let n = b.len();
                b[(x >> 8) as usize % n] = (x >> 3) as u8;
            }
            let cut = x as usize % b.len();
            let _ = all(&String::from_utf8_lossy(&b), &b[cut..], x & 1 == 0);
        }
    }

    #[test]
    fn a_long_letter_ends_where_the_room_does() {
        let (mut buf, mut names) = ([0; 9], Buf::new());
        let mut t = Text::new(&mut buf);
        let f = read(b"", "Київ і світ".as_bytes(), false, &mut t, &mut names);
        assert!(t.full && f.done && t.text() == "Київ");
    }
}
