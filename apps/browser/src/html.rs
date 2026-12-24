use core::ops::Range;

pub enum Item {
    Text(char),
    Break,
    Link(Range<usize>),
    EndLink,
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
        "nbsp" => ' ',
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

fn href(mut attrs: &str) -> Option<&str> {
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
        if name.eq_ignore_ascii_case("href") {
            return Some(value);
        }
        attrs = rest;
    }
    None
}

pub fn read(input: &str, mut emit: impl FnMut(Item)) {
    let mut rest = input;
    let mut hidden: Option<&str> = None;
    while !rest.is_empty() {
        if let Some(name) = hidden {
            let Some(start) = rest.find("</") else { break };
            rest = &rest[start..];
            let closing = &rest[2..];
            if !closing
                .get(..name.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
                || !closing
                    .as_bytes()
                    .get(name.len())
                    .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
            {
                rest = closing;
                continue;
            }
        }
        if let Some(comment) = rest.strip_prefix("<!--") {
            let Some((_, after)) = comment.split_once("-->") else {
                break;
            };
            rest = after;
        } else if rest.starts_with('<')
            && rest
                .as_bytes()
                .get(1)
                .is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'!' | b'/' | b'?'))
        {
            let Some(end) = tag_end(rest) else { break };
            let tag = &rest[1..end];
            let closing = tag.starts_with('/');
            let tag = tag.strip_prefix('/').unwrap_or(tag);
            let end_name = tag
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .unwrap_or(tag.len());
            let name = &tag[..end_name];
            let is = |candidate: &str| name.eq_ignore_ascii_case(candidate);
            if hidden.is_some() {
                hidden = None;
            } else if !closing && (is("script") || is("style") || is("title")) {
                hidden = Some(name);
            } else if is("a") {
                if closing {
                    emit(Item::EndLink);
                } else if let Some(value) = href(&tag[end_name..]) {
                    let start = value.as_ptr() as usize - input.as_ptr() as usize;
                    emit(Item::Link(start..start + value.len()));
                }
            } else if [
                "p", "br", "div", "li", "hr", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "section",
            ]
            .into_iter()
            .any(is)
            {
                emit(Item::Break);
            }
            rest = &rest[end + 1..];
        } else if let Some((ch, len)) = rest.starts_with('&').then(|| entity(rest)).flatten() {
            emit(Item::Text(ch));
            rest = &rest[len..];
        } else {
            let ch = rest.chars().next().unwrap();
            emit(Item::Text(ch));
            rest = &rest[ch.len_utf8()..];
        }
    }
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
