//! The list of apps and extensions in the store, one text file per language:
//!
//! ```text
//! CAVIAR 2 <CRC-32 of icons.bin, hex>
//! <id> TAB <version> TAB <min_os> TAB <size> TAB <permissions, hex> TAB <kind> TAB <category> TAB <languages> TAB <displays>
//!      TAB <number of pictures> TAB <author> TAB <name> TAB <what it is>
//! ...
//! end
//! ```
//! Kind and category are numbers (`sc_abi::Kind`, `Category`); languages are like `en,uk`, displays like `240x320,128x160`, both may
//! be empty. More columns may follow in the future and are skipped, and so is a row of a kind this OS does not know.
//! Version 1 had no columns between permissions and name; older systems read it from a folder of its own.

use sc_abi::{perm, Category, Kind, Version, STR_MAX};

pub const MAX_APPS: usize = 46;
/// Longest list a phone takes, in bytes.
pub const LIST_MAX: usize = 16 * 1024;
/// Pictures of one app.
pub const MAX_SHOTS: usize = 4;
const FIRST: &str = "CAVIAR 2 ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    pub id: &'a str,
    pub version: Version,
    pub min_os: Version,
    pub size: u32,
    pub permissions: u32,
    pub kind: Kind,
    pub category: Category,
    /// Codes with commas between them, the main one first; empty: it does not tell.
    pub langs: &'a str,
    /// Likewise the sizes of the displays it is made for.
    pub screens: &'a str,
    /// How many pictures of it there are.
    pub shots: u8,
    pub author: &'a str,
    pub name: &'a str,
    pub about: &'a str,
}

impl<'a> Entry<'a> {
    /// `None` for a bad line, `Some(None)` for a kind of a later OS.
    fn parse(line: &'a str) -> Option<Option<Self>> {
        let mut col = line.split('\t');
        let mut next = || col.next();
        let e = Entry {
            id: next()?,
            version: Version::parse(next()?)?,
            min_os: Version::parse(next()?)?,
            size: next()?.parse().ok()?,
            permissions: u32::from_str_radix(next()?, 16).ok()?,
            kind: match Kind::from_u8(next()?.parse().ok()?) {
                Some(k) => k,
                None => return Some(None),
            },
            category: Category::from_u8(next()?.parse().ok()?),
            langs: next()?,
            screens: next()?,
            shots: next()?.parse::<u8>().ok()?.min(MAX_SHOTS as u8),
            author: next()?,
            name: next()?,
            about: next()?,
        };
        // the id becomes part of a URL
        let id_ok = e.id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c));
        let ok = id_ok && (1..=STR_MAX).contains(&e.id.len()) && (1..=STR_MAX).contains(&e.name.len()) && e.size > 0;
        ok.then_some(Some(e))
    }

    /// Runs on OS version `os`.
    pub fn fits(&self, os: Version) -> bool {
        self.min_os <= os && self.permissions & !perm::KNOWN == 0
    }

    /// Is made for a display of this size, or does not tell.
    pub fn shows_on(&self, width: u16, height: u16) -> bool {
        let same = |s: &str| s.split_once('x').is_some_and(|(w, h)| (w.parse(), h.parse()) == (Ok(width), Ok(height)));
        self.screens.is_empty() || self.screens.split(',').any(same)
    }
}

#[derive(Clone, Copy)]
pub struct List<'a> {
    /// CRC-32 of the file with the icons, which are in the order of the apps.
    pub icons: u32,
    body: &'a str,
    len: usize,
}

impl<'a> List<'a> {
    /// `None` if anything in it is wrong or its end is missing.
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        let text = core::str::from_utf8(bytes).ok()?;
        let (first, rest) = text.split_once('\n')?;
        let icons = u32::from_str_radix(first.strip_prefix(FIRST)?, 16).ok()?;
        let body = rest.strip_suffix("end\n")?;
        let mut len = 0;
        for line in body.lines() {
            len += Entry::parse(line)?.is_some() as usize;
        }
        let list = Self { icons, body, len };
        let twice = list.iter().enumerate().any(|(i, e)| list.iter().skip(i + 1).any(|o| o.id == e.id));
        (len <= MAX_APPS && !twice).then_some(list)
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = Entry<'a>> + 'a {
        self.body.lines().filter_map(|l| Entry::parse(l).flatten())
    }

    pub fn get(&self, i: usize) -> Option<Entry<'a>> {
        self.iter().nth(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "CAVIAR 2 00c0ffee\na.b\t1.2.3\t0.4.0\t1000\t2\t0\t2\ten,uk\t240x320,128x160\t3\tMe\tCamera\tЗнімає\na.c\t1.0.0\t9.0.0\t5\t0\t1\t0\t\t\t0\t\tX\t\tnew column\nend\n";

    #[test]
    fn reads_a_list() {
        let l = List::parse(GOOD.as_bytes()).unwrap();
        assert_eq!((l.icons, l.len()), (0xc0ffee, 2));
        let e = l.get(0).unwrap();
        assert_eq!((e.id, e.version, e.size, e.name, e.about), ("a.b", Version(0x0102_0003), 1000, "Camera", "Знімає"));
        assert_eq!((e.kind, e.category, e.langs, e.shots, e.author), (Kind::App, Category::Media, "en,uk", 3, "Me"));
        assert!(e.shows_on(128, 160) && !e.shows_on(320, 240) && l.get(1).unwrap().shows_on(1, 1));
        assert_eq!(l.get(1).unwrap().kind, Kind::Language);
        let os = Version::parse("0.4.0").unwrap();
        assert!(e.fits(os) && !l.get(1).unwrap().fits(os));
        assert!(!Entry { permissions: 1 << 31, ..e }.fits(os), "a permission this OS does not know");
    }

    #[test]
    fn refuses_broken_lists() {
        for n in 0..GOOD.len() {
            assert!(List::parse(&GOOD.as_bytes()[..n]).is_none(), "cut at {n}");
        }
        for (a, b) in [("CAVIAR 2", "CAVIAR 3"), ("a.b\t", "a/../b\t"), ("a.b\t", "\t"), ("a.c\t", "a.b\t"), ("1000", "0"), ("1000", "-1"), ("1.2.3", "1.2")] {
            assert!(List::parse(GOOD.replacen(a, b, 1).as_bytes()).is_none(), "{b}");
        }
        let line = |i| format!("a{i}\t1.0.0\t0.0.0\t5\t0\t0\t0\t\t\t0\t\tX\t\n");
        let many = |n| format!("CAVIAR 2 0\n{}end\n", (0..n).map(line).collect::<String>());
        assert!(List::parse(many(MAX_APPS).as_bytes()).is_some() && List::parse(many(MAX_APPS + 1).as_bytes()).is_none());
        assert!(List::parse(b"CAVIAR 2 0\nend\n").unwrap().is_empty());
        // what a later OS adds is not shown, and does not spoil the rest
        let later = GOOD.replacen("\t0\t2\ten", "\t9\t2\ten", 1);
        let l = List::parse(later.as_bytes()).unwrap();
        assert_eq!((l.len(), l.get(0).unwrap().id), (1, "a.c"));
    }
}
