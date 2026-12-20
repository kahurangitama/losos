//! What the Gallery remembers: settings, favourites and recently viewed pictures. Pure data, no I/O.

pub const FILE: &str = "/GALLERY.DAT";
pub const MAX_FAV: usize = 256;
pub const MAX_RECENT: usize = 24;
const MAGIC: &[u8; 4] = b"GAL1";

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    /// 0 grid, 1 list
    pub view: u8,
    /// 0 name, 1 size, 2 newest first
    pub sort: u8,
    /// seconds per picture in a slideshow
    pub slide: u8,
    pub info: bool,
}

impl Settings {
    pub const DEFAULT: Settings = Settings { view: 0, sort: 0, slide: 3, info: true };
}

pub struct Store {
    pub settings: Settings,
    pub fav: [u32; MAX_FAV],
    pub nfav: usize,
    /// Most recent first.
    pub recent: [u32; MAX_RECENT],
    pub nrecent: usize,
}

/// FNV-1a over the pieces of a path.
pub fn hash(parts: &[&[u8]]) -> u32 {
    let mut h = 0x811c_9dc5u32;
    for p in parts {
        for &b in *p {
            h = (h ^ b as u32).wrapping_mul(0x0100_0193);
        }
    }
    h
}

impl Store {
    /// All zero, so a `static` of it lives in the zero-filled part of the app image (no bytes in the .sexy file).
    pub const fn zeroed() -> Store {
        Store { settings: Settings { view: 0, sort: 0, slide: 0, info: false }, fav: [0; MAX_FAV], nfav: 0, recent: [0; MAX_RECENT], nrecent: 0 }
    }
    pub const fn new() -> Store {
        Store { settings: Settings::DEFAULT, fav: [0; MAX_FAV], nfav: 0, recent: [0; MAX_RECENT], nrecent: 0 }
    }

    pub fn is_fav(&self, h: u32) -> bool {
        self.fav[..self.nfav].contains(&h)
    }

    /// Flip a favourite; false if the list is full and `h` could not be added.
    pub fn toggle_fav(&mut self, h: u32) -> bool {
        if let Some(i) = self.fav[..self.nfav].iter().position(|&x| x == h) {
            self.fav.copy_within(i + 1..self.nfav, i);
            self.nfav -= 1;
            return true;
        }
        if self.nfav == MAX_FAV {
            return false;
        }
        self.fav[self.nfav] = h;
        self.nfav += 1;
        true
    }

    pub fn set_fav(&mut self, h: u32, on: bool) {
        if self.is_fav(h) != on {
            self.toggle_fav(h);
        }
    }

    pub fn remove(&mut self, h: u32) {
        self.set_fav(h, false);
        if let Some(i) = self.recent[..self.nrecent].iter().position(|&x| x == h) {
            self.recent.copy_within(i + 1..self.nrecent, i);
            self.nrecent -= 1;
        }
    }

    pub fn viewed(&mut self, h: u32) {
        let at = self.recent[..self.nrecent].iter().position(|&x| x == h).unwrap_or_else(|| {
            if self.nrecent < MAX_RECENT {
                self.nrecent += 1;
            }
            self.nrecent - 1
        });
        self.recent.copy_within(0..at, 1);
        self.recent[0] = h;
    }

    #[cfg(test)]
    pub fn recent_rank(&self, h: u32) -> Option<usize> {
        self.recent[..self.nrecent].iter().position(|&x| x == h)
    }

    /// Serialised size is at most `FILE_MAX`.
    pub fn save(&self, out: &mut [u8; FILE_MAX]) -> usize {
        out[..4].copy_from_slice(MAGIC);
        let s = &self.settings;
        out[4..8].copy_from_slice(&[s.view, s.sort, s.slide, s.info as u8]);
        out[8..10].copy_from_slice(&(self.nfav as u16).to_le_bytes());
        out[10..12].copy_from_slice(&(self.nrecent as u16).to_le_bytes());
        let mut at = 12;
        for h in self.fav[..self.nfav].iter().chain(&self.recent[..self.nrecent]) {
            out[at..at + 4].copy_from_slice(&h.to_le_bytes());
            at += 4;
        }
        at
    }

    pub fn load(&mut self, data: &[u8]) -> bool {
        if data.len() < 12 || &data[..4] != MAGIC {
            return false;
        }
        let (nf, nr) = (u16::from_le_bytes([data[8], data[9]]) as usize, u16::from_le_bytes([data[10], data[11]]) as usize);
        if nf > MAX_FAV || nr > MAX_RECENT || data.len() < 12 + 4 * (nf + nr) {
            return false;
        }
        let (view, sort, slide, info) = (data[4], data[5], data[6], data[7]);
        if view > 1 || sort > 2 || !matches!(slide, 3 | 5 | 10) {
            return false;
        }
        self.settings = Settings { view, sort, slide, info: info != 0 };
        let word = |i: usize| u32::from_le_bytes(data[12 + 4 * i..16 + 4 * i].try_into().unwrap());
        for i in 0..nf {
            self.fav[i] = word(i);
        }
        for i in 0..nr {
            self.recent[i] = word(nf + i);
        }
        (self.nfav, self.nrecent) = (nf, nr);
        true
    }
}

pub const FILE_MAX: usize = 12 + 4 * (MAX_FAV + MAX_RECENT);

/// "1 248" style number into `buf`.
pub fn count(mut n: u32, buf: &mut [u8; 16]) -> &str {
    let mut digits = [0u8; 10];
    let mut k = 0;
    loop {
        digits[k] = b'0' + (n % 10) as u8;
        k += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    let mut at = 0;
    for i in (0..k).rev() {
        buf[at] = digits[i];
        at += 1;
        if i > 0 && i % 3 == 0 {
            buf[at] = b' ';
            at += 1;
        }
    }
    core::str::from_utf8(&buf[..at]).unwrap_or("")
}

/// "110 KB" / "2.3 MB".
pub fn size_text(bytes: u32, buf: &mut [u8; 16]) -> &str {
    let mut at = 0;
    let mut put = |s: &[u8]| {
        buf[at..at + s.len()].copy_from_slice(s);
        at += s.len();
    };
    let mut tmp = [0u8; 16];
    if bytes >= 1 << 20 {
        let tenths = (bytes as u64 * 10 / (1 << 20)) as u32;
        put(count(tenths / 10, &mut tmp).as_bytes());
        put(b".");
        put(&[b'0' + (tenths % 10) as u8]);
        put(b" MB");
    } else {
        put(count((bytes + 1023) / 1024, &mut tmp).as_bytes());
        put(b" KB");
    }
    core::str::from_utf8(&buf[..at]).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favourites_toggle_and_survive_a_round_trip() {
        let mut s = Store::new();
        s.settings = Settings { view: 1, sort: 2, slide: 10, info: false };
        let (a, b) = (hash(&[b"/DCIM", b"/", b"a.jpg"]), hash(&[b"b.png"]));
        assert!(s.toggle_fav(a) && s.toggle_fav(b));
        assert!(s.is_fav(a));
        s.toggle_fav(a);
        assert!(!s.is_fav(a) && s.is_fav(b));
        s.viewed(a);
        s.viewed(b);
        s.viewed(a);
        assert_eq!((s.recent[0], s.recent[1], s.nrecent), (a, b, 2));
        let mut buf = [0u8; FILE_MAX];
        let n = s.save(&mut buf);
        let mut t = Store::new();
        assert!(t.load(&buf[..n]));
        assert_eq!(t.settings, s.settings);
        assert_eq!((t.nfav, t.nrecent, t.recent[0]), (1, 2, a));
        assert!(t.is_fav(b));
    }

    #[test]
    fn bad_files_are_refused() {
        let mut s = Store::new();
        assert!(!s.load(b""));
        assert!(!s.load(b"XXXX00000000"));
        let mut buf = [0u8; FILE_MAX];
        let n = Store::new().save(&mut buf);
        buf[5] = 9; // sort out of range
        assert!(!s.load(&buf[..n]));
    }

    #[test]
    fn recent_is_capped_and_remove_cleans_both() {
        let mut s = Store::new();
        for i in 0..40 {
            s.viewed(i);
        }
        assert_eq!((s.nrecent, s.recent[0], s.recent[MAX_RECENT - 1]), (MAX_RECENT, 39, 16));
        s.toggle_fav(39);
        s.remove(39);
        assert!(!s.is_fav(39) && s.recent_rank(39).is_none() && s.recent[0] == 38);
    }

    #[test]
    fn number_formats() {
        let mut b = [0u8; 16];
        assert_eq!(count(0, &mut b), "0");
        assert_eq!(count(1248, &mut b), "1 248");
        assert_eq!(count(1234567, &mut b), "1 234 567");
        assert_eq!(size_text(110_000, &mut b), "108 KB");
        assert_eq!(size_text(2_400_000, &mut b), "2.2 MB");
    }
}
