//! The user's favourite sites, as they lie on the card.
use crate::icon::{Icon, SIDE};
use crate::url::Address;
use core::str;

pub const MOST: usize = 24;
const ADDRESS: usize = 200;
const NAME: usize = 48;
const RECORD: usize = ADDRESS + NAME + 4 + SIDE * SIDE * 2;
const HEAD: usize = 8;
const MAGIC: [u8; 4] = *b"BRW1";
/// Longest file.
pub const FILE: usize = HEAD + MOST * RECORD;

#[derive(Clone, Copy)]
pub struct Site {
    address: ([u8; ADDRESS], u8),
    name: ([u8; NAME], u8),
    pub has_icon: bool,
    pub icon: Icon,
}

#[cfg(test)]
const NONE: Site = Site { address: ([0; ADDRESS], 0), name: ([0; NAME], 0), has_icon: false, icon: [0; SIDE * SIDE] };

/// As much of `s` as fits.
fn put<const N: usize>(to: &mut ([u8; N], u8), s: &str) {
    let mut n = s.len().min(N);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    to.0[..n].copy_from_slice(&s.as_bytes()[..n]);
    to.1 = n as u8;
}

impl Site {
    pub fn address(&self) -> &str {
        str::from_utf8(&self.address.0[..self.address.1 as usize]).unwrap_or("")
    }
    pub fn name(&self) -> &str {
        str::from_utf8(&self.name.0[..self.name.1 as usize]).unwrap_or("")
    }
}

pub struct Sites {
    all: [Site; MOST],
    len: usize,
    /// Load the pictures of pages.
    pub pictures: bool,
}

impl Sites {
    #[cfg(test)]
    pub const EMPTY: Self = Self { all: [NONE; MOST], len: 0, pictures: true };

    pub fn first(&mut self) {
        (self.len, self.pictures) = (0, true);
        for (address, name) in [
            ("https://uk.wikipedia.org/", "Вікіпедія"),
            ("https://www.pravda.com.ua/", "Правда"),
            ("https://www.bbc.com/ukrainian", "BBC"),
            ("https://dou.ua/", "DOU"),
            ("https://text.npr.org/", "NPR"),
            ("https://news.ycombinator.com/", "Hacker News"),
        ] {
            self.add(address, name);
        }
    }

    pub fn all(&self) -> &[Site] {
        &self.all[..self.len]
    }

    pub fn find(&self, address: &str) -> Option<usize> {
        self.all().iter().position(|s| s.address() == address)
    }

    /// One of the same server, for its icon.
    pub fn of_host(&self, host: &str) -> Option<&Site> {
        self.all().iter().find(|s| s.has_icon && Address::new(s.address()).is_some_and(|a| a.host() == host))
    }

    /// The place of the new one. `None`: no room, or the address is too long.
    pub fn add(&mut self, address: &str, name: &str) -> Option<usize> {
        if self.len == MOST || address.len() > ADDRESS {
            return None;
        }
        let s = &mut self.all[self.len];
        put(&mut s.address, address);
        put(&mut s.name, name);
        s.has_icon = false;
        self.len += 1;
        Some(self.len - 1)
    }

    pub fn rename(&mut self, i: usize, name: &str) {
        put(&mut self.all[i].name, name)
    }

    pub fn remove(&mut self, i: usize) {
        self.all.copy_within(i + 1..self.len, i);
        self.len -= 1;
    }

    pub fn swap(&mut self, a: usize, b: usize) {
        if a < self.len && b < self.len {
            self.all.swap(a, b);
        }
    }

    /// Give the sites of this server their icon. True if that is new.
    pub fn set_icon(&mut self, host: &str, icon: &Icon) -> bool {
        let mut any = false;
        for s in &mut self.all[..self.len] {
            if Address::new(s.address()).is_some_and(|a| a.host() == host) && !(s.has_icon && s.icon == *icon) {
                (s.has_icon, s.icon, any) = (true, *icon, true);
            }
        }
        any
    }

    pub fn write(&self, to: &mut [u8]) -> usize {
        to[..4].copy_from_slice(&MAGIC);
        to[4..HEAD].copy_from_slice(&[self.len as u8, self.pictures as u8, 0, 0]);
        for (s, r) in self.all().iter().zip(to[HEAD..].chunks_exact_mut(RECORD)) {
            r[..ADDRESS].copy_from_slice(&s.address.0);
            r[ADDRESS..ADDRESS + NAME].copy_from_slice(&s.name.0);
            r[ADDRESS + NAME..ADDRESS + NAME + 4].copy_from_slice(&[s.address.1, s.name.1, s.has_icon as u8, 0]);
            r[ADDRESS + NAME + 4..].chunks_exact_mut(2).zip(&s.icon).for_each(|(b, p)| b.copy_from_slice(&p.to_le_bytes()));
        }
        HEAD + self.len * RECORD
    }

    /// False if it is no whole file.
    pub fn read(&mut self, from: &[u8]) -> bool {
        let Some((head, rest)) = from.split_first_chunk::<HEAD>() else { return false };
        let n = head[4] as usize;
        if head[..4] != MAGIC || n > MOST || rest.len() != n * RECORD {
            return false;
        }
        for (s, r) in self.all.iter_mut().zip(rest.chunks_exact(RECORD)) {
            s.address.0.copy_from_slice(&r[..ADDRESS]);
            s.name.0.copy_from_slice(&r[ADDRESS..ADDRESS + NAME]);
            let m = &r[ADDRESS + NAME..];
            (s.address.1, s.name.1, s.has_icon) = (m[0].min(ADDRESS as u8), m[1].min(NAME as u8), m[2] == 1);
            s.icon.iter_mut().zip(m[4..].chunks_exact(2)).for_each(|(p, b)| *p = u16::from_le_bytes([b[0], b[1]]));
        }
        (self.len, self.pictures) = (n, head[5] == 1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_on_the_card() {
        let mut a = Box::new(Sites::EMPTY);
        a.first();
        let n = a.add("http://a.test/x", "Дуже довга назва сторінки, яка не вміститься").unwrap();
        assert!(a.name_is(n, "Дуже довга назва сторінки"));
        assert!(a.set_icon("a.test", &[7; SIDE * SIDE]) && !a.set_icon("a.test", &[7; SIDE * SIDE]));
        a.pictures = false;
        a.remove(0);
        a.swap(0, n - 1);
        let mut file = vec![0; FILE];
        let len = a.write(&mut file);
        let mut b = Box::new(Sites::EMPTY);
        assert!(!b.read(&file[..len - 1]) && b.read(&file[..len]));
        assert_eq!((b.all().len(), b.pictures, b.all()[0].address()), (6, false, "http://a.test/x"));
        assert!(b.of_host("a.test").is_some_and(|s| s.icon[5] == 7) && b.of_host("dou.ua").is_none());
        assert_eq!((b.find("https://dou.ua/"), b.find("https://uk.wikipedia.org/")), (Some(2), None));
        assert!(b.add(&"x".repeat(201), "").is_none());
        while b.add("https://b.test/", "b").is_some() {}
        assert_eq!(b.all().len(), MOST);
    }

    impl Sites {
        fn name_is(&self, i: usize, start: &str) -> bool {
            self.all[i].name().starts_with(start) && self.all[i].name().len() <= NAME
        }
    }
}
