//! Pages in other alphabets than UTF-8.
use core::str;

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
