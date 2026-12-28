//! Alphabets of one byte a letter that mail still comes in.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    /// Western: Latin-1 and Windows-1252.
    Latin,
    Win1251,
    Koi8,
    Iso5,
}

impl Charset {
    /// One nobody knows is read as UTF-8, which at least keeps the English letters.
    pub fn named(name: &[u8]) -> Self {
        let is = |list: &[&str]| list.iter().any(|n| name.eq_ignore_ascii_case(n.as_bytes()));
        if is(&["windows-1251", "cp1251", "win-1251"]) {
            Self::Win1251
        } else if is(&["koi8-u", "koi8-r", "koi8-ru"]) {
            Self::Koi8
        } else if is(&["iso-8859-5"]) {
            Self::Iso5
        } else if is(&["iso-8859-1", "iso-8859-15", "windows-1252", "latin1"]) {
            Self::Latin
        } else {
            Self::Utf8
        }
    }

    /// The letter of a byte. Not for UTF-8.
    pub fn letter(self, b: u8) -> char {
        let code = match (self, b) {
            (_, 0..=0x7f) => b as u16,
            (Self::Win1251, 0x80..=0xbf) => WIN1251[b as usize - 0x80],
            (Self::Win1251, _) => b as u16 - 0xc0 + 0x410,
            (Self::Koi8, 0xc0..) => {
                let c = KOI8[b as usize & 0x1f] as u16;
                if b >= 0xe0 { 0x410 + c } else { 0x430 + c }
            }
            (Self::Koi8, _) => match b {
                0xa3 => 0x451, 0xb3 => 0x401, 0xa4 => 0x454, 0xb4 => 0x404, 0xa6 => 0x456, 0xb6 => 0x406, 0xa7 => 0x457, 0xb7 => 0x407, 0xad => 0x491, 0xbd => 0x490, 0x9a => 0xa0, _ => 0x2022,
            },
            (Self::Iso5, 0xa1..=0xff) if b == 0xad => 0xad,
            (Self::Iso5, 0xa1..=0xff) if b == 0xf0 => 0x2116,
            (Self::Iso5, 0xa1..=0xff) if b == 0xfd => 0xa7,
            (Self::Iso5, 0xa1..=0xff) => b as u16 - 0xa0 + 0x400,
            (_, 0x80..=0x9f) => LATIN[b as usize - 0x80],
            _ => b as u16,
        };
        char::from_u32(code as u32).filter(|c| *c != '\0').unwrap_or('?')
    }
}

/// From 0x80 on.
const WIN1251: [u16; 64] = [
    0x402, 0x403, 0x201a, 0x453, 0x201e, 0x2026, 0x2020, 0x2021, 0x20ac, 0x2030, 0x409, 0x2039, 0x40a, 0x40c, 0x40b, 0x40f, //
    0x452, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0, 0x2122, 0x459, 0x203a, 0x45a, 0x45c, 0x45b, 0x45f, //
    0xa0, 0x40e, 0x45e, 0x408, 0xa4, 0x490, 0xa6, 0xa7, 0x401, 0xa9, 0x404, 0xab, 0xac, 0xad, 0xae, 0x407, //
    0xb0, 0xb1, 0x406, 0x456, 0x491, 0xb5, 0xb6, 0xb7, 0x451, 0x2116, 0x454, 0xbb, 0x458, 0x405, 0x455, 0x457,
];
const LATIN: [u16; 32] = [
    0x20ac, 0, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0, 0x17d, 0, //
    0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0, 0x17e, 0x178,
];
/// The small letters from 0xc0 on, counted from the first of the alphabet.
const KOI8: [u8; 32] = [30, 0, 1, 22, 4, 5, 20, 3, 21, 8, 9, 10, 11, 12, 13, 14, 15, 31, 16, 17, 18, 19, 6, 2, 28, 27, 7, 24, 29, 25, 23, 26];

/// `bytes` as UTF-8, piece by piece; what is no letter becomes `?`. Returns how many bytes at the end may be the beginning of a letter.
pub fn read(set: Charset, bytes: &[u8], emit: &mut dyn FnMut(&str)) -> usize {
    if set != Charset::Utf8 {
        let mut b = [0; 4];
        bytes.iter().for_each(|&x| emit(set.letter(x).encode_utf8(&mut b)));
        return 0;
    }
    let mut left = bytes;
    loop {
        match core::str::from_utf8(left) {
            Ok(s) => {
                emit(s);
                return 0;
            }
            Err(e) => {
                emit(core::str::from_utf8(&left[..e.valid_up_to()]).unwrap_or(""));
                left = &left[e.valid_up_to()..];
                let Some(n) = e.error_len() else { return left.len() };
                emit("?");
                left = &left[n..];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::String;

    fn all(set: &str, b: &[u8]) -> (String, usize) {
        let mut s = String::new();
        let n = read(Charset::named(set.as_bytes()), b, &mut |t| s += t);
        (s, n)
    }

    #[test]
    fn letters_of_all_alphabets() {
        assert_eq!(all("Windows-1251", b"\xca\xe8\xbf\xe2 \xb3 \xb4 \x96"), ("Київ і ґ –".into(), 0));
        assert_eq!(all("koi8-u", b"\xeb\xc9\xa7\xd7 \xa6 \xad \xfd\xc0"), ("Київ і ґ Щю".into(), 0));
        assert_eq!(all("ISO-8859-5", b"\xba\xd8\xf7\xd2 \xf6"), ("Київ і".into(), 0));
        assert_eq!(all("iso-8859-1", b"Caf\xe9 \x80"), ("Café €".into(), 0));
        assert_eq!(all("utf-8", "Київ".as_bytes()), ("Київ".into(), 0));
        assert_eq!(all("x-unknown", b"a\xff\xd0"), ("a?".into(), 1));
    }
}
