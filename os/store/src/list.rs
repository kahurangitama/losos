//! The list of apps in the store, one text file per language:
//!
//! ```text
//! CAVIAR 1 <CRC-32 of icons.bin, hex>
//! <id> TAB <version> TAB <min_os> TAB <size> TAB <permissions, hex> TAB <name> TAB <what it is>
//! ...
//! end
//! ```
//! More columns may follow in the future and are skipped.

use sc_abi::{perm, Version, STR_MAX};

pub const MAX_APPS: usize = 46;
/// Longest list a phone takes, in bytes.
pub const LIST_MAX: usize = 12 * 1024;
const FIRST: &str = "CAVIAR 1 ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    pub id: &'a str,
    pub version: Version,
    pub min_os: Version,
    pub size: u32,
    pub permissions: u32,
    pub name: &'a str,
    pub about: &'a str,
}

impl<'a> Entry<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let mut col = line.split('\t');
        let mut next = || col.next();
        let e = Entry {
            id: next()?,
            version: Version::parse(next()?)?,
            min_os: Version::parse(next()?)?,
            size: next()?.parse().ok()?,
            permissions: u32::from_str_radix(next()?, 16).ok()?,
            name: next()?,
            about: next()?,
        };
        // the id becomes part of a URL
        let id_ok = e.id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c));
        let ok = id_ok && (1..=STR_MAX).contains(&e.id.len()) && (1..=STR_MAX).contains(&e.name.len()) && e.size > 0;
        ok.then_some(e)
    }

    /// Runs on OS version `os`.
    pub fn fits(&self, os: Version) -> bool {
        self.min_os <= os && self.permissions & !perm::KNOWN == 0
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
            Entry::parse(line)?;
            len += 1;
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
        self.body.lines().filter_map(Entry::parse)
    }

    pub fn get(&self, i: usize) -> Option<Entry<'a>> {
        self.iter().nth(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "CAVIAR 1 00c0ffee\na.b\t1.2.3\t0.4.0\t1000\t2\tCamera\tЗнімає\na.c\t1.0.0\t9.0.0\t5\t0\tX\t\tnew column\nend\n";

    #[test]
    fn reads_a_list() {
        let l = List::parse(GOOD.as_bytes()).unwrap();
        assert_eq!((l.icons, l.len()), (0xc0ffee, 2));
        let e = l.get(0).unwrap();
        assert_eq!((e.id, e.version, e.size, e.name, e.about), ("a.b", Version(0x0102_0003), 1000, "Camera", "Знімає"));
        let os = Version::parse("0.4.0").unwrap();
        assert!(e.fits(os) && !l.get(1).unwrap().fits(os));
        assert!(!Entry { permissions: 1 << 31, ..e }.fits(os), "a permission this OS does not know");
    }

    #[test]
    fn refuses_broken_lists() {
        for n in 0..GOOD.len() {
            assert!(List::parse(&GOOD.as_bytes()[..n]).is_none(), "cut at {n}");
        }
        for (a, b) in [("CAVIAR 1", "CAVIAR 2"), ("a.b\t", "a/../b\t"), ("a.b\t", "\t"), ("a.c\t", "a.b\t"), ("1000", "0"), ("1000", "-1"), ("1.2.3", "1.2")] {
            assert!(List::parse(GOOD.replacen(a, b, 1).as_bytes()).is_none(), "{b}");
        }
        let line = |i| format!("a{i}\t1.0.0\t0.0.0\t5\t0\tX\t\n");
        let many = |n| format!("CAVIAR 1 0\n{}end\n", (0..n).map(line).collect::<String>());
        assert!(List::parse(many(MAX_APPS).as_bytes()).is_some() && List::parse(many(MAX_APPS + 1).as_bytes()).is_none());
        assert!(List::parse(b"CAVIAR 1 0\nend\n").unwrap().is_empty());
    }
}
