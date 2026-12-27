//! HTML as a stream of letters and tags.
use core::ops::Range;

pub enum Item<'a> {
    Text(char),
    Open(&'a str, Attrs<'a>),
    Close(&'a str),
    /// What stands in an element whose contents are not HTML: `title`, `style`, `textarea`. Where it is in the source.
    Raw(&'a str, Range<usize>),
}

#[derive(Clone, Copy)]
pub struct Attrs<'a>(&'a str);

impl<'a> Attrs<'a> {
    #[cfg(test)]
    pub fn new(text: &'a str) -> Self {
        Self(text)
    }
    pub fn get(self, name: &str) -> Option<&'a str> {
        attr(self.0, name)
    }
    pub fn has(self, name: &str) -> bool {
        self.get(name).is_some() || self.0.split([' ', '\n', '\t', '/']).any(|a| a.eq_ignore_ascii_case(name))
    }
    pub fn number(self, name: &str) -> Option<i32> {
        let v = self.get(name)?.trim().trim_end_matches("px");
        v.parse().ok().filter(|v| (0..10_000).contains(v))
    }
}

/// Where a part of `source` is in it.
pub fn place(source: &str, part: &str) -> (u32, u32) {
    let from = (part.as_ptr() as usize).wrapping_sub(source.as_ptr() as usize);
    if from <= source.len() { (from as u32, (from + part.len()) as u32) } else { (0, 0) }
}

pub fn cut(source: &str, at: (u32, u32)) -> &str {
    source.get(at.0 as usize..at.1 as usize).unwrap_or("")
}

fn entity(input: &str) -> Option<(char, usize)> {
    let end = input
        .as_bytes()
        .iter()
        .take(14)
        .position(|&byte| byte == b';')?;
    let name = &input[1..end];
    let ch = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" | "ensp" | "emsp" | "thinsp" => ' ',
        "ndash" => '–',
        "mdash" => '—',
        "minus" => '-',
        "laquo" => '«',
        "raquo" => '»',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bdquo" => '„',
        "hellip" => '…',
        "bull" | "middot" => '·',
        "copy" => '©',
        "deg" => '°',
        "euro" => '€',
        "times" => '×',
        "prime" => '\'',
        "larr" => '<',
        "rarr" | "rsaquo" => '>',
        "lsaquo" => '<',
        "sect" => '§',
        "reg" => '®',
        "trade" => '™',
        "shy" | "zwnj" | "zwj" => '\u{ad}',
        _ => {
            let number = name.strip_prefix('#')?;
            let value = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(value)?
        }
    };
    Some((ch, end + 1))
}

fn tag_end(input: &str) -> Option<usize> {
    let mut quote = None;
    for (i, byte) in input.bytes().enumerate() {
        match quote {
            Some(mark) if mark == byte => quote = None,
            None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
            None if byte == b'>' => return Some(i),
            _ => {}
        }
    }
    None
}

fn attr<'a>(mut attrs: &'a str, wanted: &str) -> Option<&'a str> {
    while !attrs.is_empty() {
        attrs = attrs.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        let end = attrs
            .find(|c: char| c.is_ascii_whitespace() || c == '=')
            .unwrap_or(attrs.len());
        let name = &attrs[..end];
        attrs = attrs[end..].trim_start();
        let Some(rest) = attrs.strip_prefix('=') else {
            continue;
        };
        attrs = rest.trim_start();
        let (value, rest) = match attrs.as_bytes().first() {
            Some(&(quote @ (b'"' | b'\''))) => attrs[1..].split_once(char::from(quote))?,
            _ => attrs.split_at(attrs.find(char::is_whitespace).unwrap_or(attrs.len())),
        };
        if name.eq_ignore_ascii_case(wanted) {
            return Some(value);
        }
        attrs = rest;
    }
    None
}

/// Elements whose contents are not shown, or are not HTML.
const CLOSED: [&str; 13] = ["script", "style", "title", "svg", "template", "textarea", "iframe", "object", "video", "audio", "canvas", "math", "noembed"];

pub fn read<'a>(input: &'a str, mut emit: impl FnMut(Item<'a>)) {
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(comment) = rest.strip_prefix("<!--") {
            let Some((_, after)) = comment.split_once("-->") else { break };
            rest = after;
            continue;
        }
        let is_tag = rest.starts_with('<') && rest.as_bytes().get(1).is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'!' | b'/' | b'?'));
        if is_tag {
            let Some(end) = tag_end(rest) else { break };
            let tag = &rest[1..end];
            rest = &rest[end + 1..];
            if let Some(name) = tag.strip_prefix('/') {
                emit(Item::Close(name.split(|c: char| c.is_ascii_whitespace() || c == '/').next().unwrap_or("")));
                continue;
            }
            if tag.starts_with(['!', '?']) {
                continue;
            }
            let (name, attrs) = tag.split_at(tag.find(|c: char| c.is_ascii_whitespace() || c == '/').unwrap_or(tag.len()));
            let closed = CLOSED.iter().any(|c| c.eq_ignore_ascii_case(name)) && !tag.ends_with('/');
            emit(Item::Open(name, Attrs(attrs)));
            if closed {
                let from = input.len() - rest.len();
                let len = raw_end(rest, name);
                emit(Item::Raw(name, from..from + len));
                rest = &rest[len..];
                rest = rest.find('>').filter(|_| !rest.is_empty()).map_or("", |i| &rest[i + 1..]);
                emit(Item::Close(name));
            }
        } else if let Some((ch, len)) = rest.starts_with('&').then(|| entity(rest)).flatten() {
            emit(Item::Text(ch));
            rest = &rest[len..];
        } else {
            let Some(ch) = rest.chars().next() else { break };
            emit(Item::Text(ch));
            rest = &rest[ch.len_utf8()..];
        }
    }
}

/// How far the contents of an element go: to `</name`.
fn raw_end(text: &str, name: &str) -> usize {
    let mut at = 0;
    while let Some(i) = text[at..].find("</") {
        let after = &text[at + i + 2..];
        let same = after.get(..name.len()).is_some_and(|s| s.eq_ignore_ascii_case(name));
        if same && after.as_bytes().get(name.len()).is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/')) {
            return at + i;
        }
        at += i + 2;
    }
    text.len()
}

pub fn decode_href<'a>(mut input: &str, output: &'a mut [u8]) -> Option<&'a str> {
    let mut len = 0;
    while !input.is_empty() {
        let (ch, used) = match input.starts_with('&').then(|| entity(input)).flatten() {
            Some(decoded) => decoded,
            None => {
                let ch = input.chars().next()?;
                (ch, ch.len_utf8())
            }
        };
        let bytes = output.get_mut(len..len + ch.len_utf8())?;
        ch.encode_utf8(bytes);
        len += bytes.len();
        input = &input[used..];
    }
    core::str::from_utf8(&output[..len]).ok()
}

/// As much of `input` as fits into `output`, without entities, line ends as spaces.
pub fn beginning<'a>(mut input: &str, output: &'a mut [u8]) -> &'a str {
    let mut len = 0;
    while !input.is_empty() {
        let (ch, used) = match input.starts_with('&').then(|| entity(input)).flatten() {
            Some(decoded) => decoded,
            None => input.chars().next().map_or((' ', 1), |ch| (ch, ch.len_utf8())),
        };
        let ch = if ch.is_control() { ' ' } else { ch };
        let Some(to) = output.get_mut(len..len + ch.len_utf8()) else { break };
        ch.encode_utf8(to);
        len += to.len();
        input = &input[used..];
    }
    core::str::from_utf8(&output[..len]).unwrap_or("")
}
