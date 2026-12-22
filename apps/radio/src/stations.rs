//! Saved stations, their file, and the searches over the band.

pub const MIN_KHZ: u32 = 87_500;
pub const MAX_KHZ: u32 = 108_000;
pub const STEP_KHZ: u32 = 100;
pub const MAX: usize = 45;
/// Station pictures to choose from.
pub const ICONS: u8 = 7;
const NAME: usize = 28;
const RECORD: usize = 8 + NAME;
/// `RAD2`, the current frequency, the face, the number of stations; then per station: frequency, picture, key, name length, 0,
/// name. Numbers are little endian u32, or bytes.
pub const FILE_MAX: usize = 16 + MAX * RECORD;

/// A short name in UTF-8.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Name {
    b: [u8; NAME],
    n: u8,
}

impl Name {
    pub const EMPTY: Name = Name { b: [0; NAME], n: 0 };
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n as usize]).unwrap_or("")
    }
    /// False if there is no room.
    pub fn push(&mut self, c: char) -> bool {
        let at = self.n as usize;
        let fits = at + c.len_utf8() <= NAME;
        if fits {
            self.n += c.encode_utf8(&mut self.b[at..]).len() as u8;
        }
        fits
    }
    pub fn pop(&mut self) {
        if let Some(c) = self.as_str().chars().last() {
            self.n -= c.len_utf8() as u8;
            self.b[self.n as usize..].fill(0);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Station {
    pub khz: u32,
    pub icon: u8,
    /// The digit key that plays it; 0: none.
    pub key: u8,
    pub name: Name,
}

/// In ascending order of frequency; no two stations have the same key.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stations {
    s: [Station; MAX],
    n: usize,
}

impl Stations {
    pub const fn new() -> Self {
        Stations { s: [Station { khz: 0, icon: 0, key: 0, name: Name::EMPTY }; MAX], n: 0 }
    }
    pub fn list(&self) -> &[Station] {
        &self.s[..self.n]
    }
    fn search(&self, khz: u32) -> Result<usize, usize> {
        self.list().binary_search_by_key(&khz, |s| s.khz)
    }
    pub fn position(&self, khz: u32) -> Option<usize> {
        self.search(khz).ok()
    }
    pub fn get(&self, khz: u32) -> Option<&Station> {
        self.position(khz).map(|i| &self.s[i])
    }
    pub fn by_key(&self, key: u8) -> Option<&Station> {
        self.list().iter().find(|s| s.key == key && key != 0)
    }
    /// The saved station closest to `khz`.
    pub fn nearest(&self, khz: u32) -> Option<&Station> {
        self.list().iter().min_by_key(|s| s.khz.abs_diff(khz))
    }
    /// A new station for this frequency, on the first free key.
    pub fn draft(&self, khz: u32) -> Station {
        let key = (1..=9).find(|&k| self.by_key(k).is_none()).unwrap_or(0);
        Station { khz, icon: (khz / STEP_KHZ % ICONS as u32) as u8, key, name: Name::EMPTY }
    }
    /// Add or replace. A station that had this key gets the key the replaced one had. False if the list is full.
    pub fn put(&mut self, new: Station) -> bool {
        let at = self.search(new.khz);
        if at.is_err() && self.n == MAX {
            return false;
        }
        let old_key = at.map_or(0, |i| self.s[i].key);
        if new.key != 0 {
            let n = self.n;
            if let Some(other) = self.s[..n].iter_mut().find(|s| s.key == new.key) {
                other.key = old_key;
            }
        }
        match at {
            Ok(i) => self.s[i] = new,
            Err(i) => {
                self.s.copy_within(i..self.n, i + 1);
                self.s[i] = new;
                self.n += 1;
            }
        }
        true
    }
    pub fn remove(&mut self, khz: u32) {
        if let Some(at) = self.position(khz) {
            self.s.copy_within(at + 1..self.n, at);
            self.n -= 1;
        }
    }
    pub fn encode(&self, current: u32, dial: bool, out: &mut [u8; FILE_MAX]) -> usize {
        out[..4].copy_from_slice(b"RAD2");
        out[4..8].copy_from_slice(&current.to_le_bytes());
        out[8..12].copy_from_slice(&(dial as u32).to_le_bytes());
        out[12..16].copy_from_slice(&(self.n as u32).to_le_bytes());
        for (o, s) in out[16..].chunks_exact_mut(RECORD).zip(self.list()) {
            o[..4].copy_from_slice(&s.khz.to_le_bytes());
            o[4..8].copy_from_slice(&[s.icon, s.key, s.name.n, 0]);
            o[8..].copy_from_slice(&s.name.b);
        }
        16 + self.n * RECORD
    }
    /// The stations, the last frequency and the face; whatever is not valid is dropped.
    pub fn decode(b: &[u8]) -> Option<(Self, u32, bool)> {
        let word = |i: usize| b.get(i..i + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
        if b.get(..4)? != b"RAD2" {
            return None;
        }
        let mut all = Self::new();
        for r in b.get(16..)?.chunks_exact(RECORD).take((word(12)? as usize).min(MAX)) {
            let khz = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
            let mut name = Name::EMPTY;
            for c in r.get(8..8 + r[6] as usize).and_then(|n| core::str::from_utf8(n).ok()).unwrap_or("").chars() {
                name.push(c);
            }
            if on_grid(khz) {
                all.put(Station { khz, icon: r[4] % ICONS, key: if r[5] > 9 { 0 } else { r[5] }, name });
            }
        }
        Some((all, word(4).filter(|&k| on_grid(k)).unwrap_or(MIN_KHZ), word(8) == Some(1)))
    }
}

pub fn on_grid(khz: u32) -> bool {
    (MIN_KHZ..=MAX_KHZ).contains(&khz) && khz % STEP_KHZ == 0
}

pub fn step(khz: u32, up: bool) -> u32 {
    match (up, khz) {
        (true, MAX_KHZ) => MIN_KHZ,
        (false, MIN_KHZ) => MAX_KHZ,
        (true, k) => k + STEP_KHZ,
        (false, k) => k - STEP_KHZ,
    }
}

/// From where a search that found nothing and stopped at `at` goes on: one step back, as it starts with the step after that.
pub fn resume(at: u32, up: bool) -> u32 {
    let at = at.clamp(MIN_KHZ, MAX_KHZ);
    if at == if up { MAX_KHZ } else { MIN_KHZ } { at } else { step(at, !up) }
}

/// The receiver looks at about 2 MHz per search. Where to go on after one upwards from `from` stopped at `at`; `None`: the band
/// is done. The receiver wraps at the end of the band: no progress means the end, too.
pub fn scan_next(from: u32, at: u32) -> Option<u32> {
    (at > from && at < MAX_KHZ).then_some(at)
}

/// The same for the search for one station, which goes round the band once: `left` kHz are still to be seen.
/// Gives the next start and what is left then.
pub fn seek_next(from: u32, at: u32, up: bool, left: u32) -> Option<(u32, u32)> {
    let band = MAX_KHZ - MIN_KHZ;
    let at = at.clamp(MIN_KHZ, MAX_KHZ);
    let seen = if up { at + band - from } else { from + band - at } % band;
    if seen == 0 || seen >= left {
        return None;
    }
    let next = match (up, at) {
        (true, MAX_KHZ) => MIN_KHZ,
        (false, MIN_KHZ) => MAX_KHZ,
        _ => at,
    };
    Some((next, left - seen))
}

/// A frequency typed digit by digit: 875 is 87.5, 1015 is 101.5; a missing last digit is 0.
#[derive(Clone, Copy, Default)]
pub struct Typed {
    d: [u8; 4],
    n: usize,
}

impl Typed {
    /// Digits before the comma.
    pub fn whole(&self) -> usize {
        if self.d[0] == 1 { 3 } else { 2 }
    }
    pub fn digits(&self) -> &[u8] {
        &self.d[..self.n]
    }
    pub fn full(&self) -> bool {
        self.n == self.whole() + 1
    }
    /// Ignores what cannot be part of a frequency in the band.
    pub fn push(&mut self, d: u8) {
        if self.n == 0 && !matches!(d, 1 | 8 | 9) || self.n == 1 && self.d[0] == 1 && d != 0 || self.n > 0 && self.full() {
            return;
        }
        self.d[self.n] = d;
        self.n += 1;
    }
    /// False if there was nothing to erase.
    pub fn pop(&mut self) -> bool {
        let any = self.n > 0;
        self.n = self.n.saturating_sub(1);
        any
    }
    pub fn khz(&self) -> Option<u32> {
        if self.n < self.whole() {
            return None;
        }
        let v = self.digits().iter().fold(0, |v, &d| v * 10 + d as u32);
        Some(v * if self.full() { 100 } else { 1000 }).filter(|&k| on_grid(k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(s: &Stations, khz: u32, name: &str) -> Station {
        let mut st = s.draft(khz);
        name.chars().for_each(|c| assert!(st.name.push(c)));
        st
    }
    fn khz(s: &Stations) -> Vec<u32> {
        s.list().iter().map(|s| s.khz).collect()
    }

    #[test]
    fn stations_stay_sorted_and_survive_the_file() {
        let mut s = Stations::new();
        for (k, n) in [(101_500, "Нічне місто"), (88_400, "Хвиля FM"), (107_900, "")] {
            assert!(s.put(named(&s, k, n)));
        }
        s.remove(107_900);
        s.remove(90_000);
        assert_eq!(khz(&s), [88_400, 101_500]);
        let mut b = [0; FILE_MAX];
        let n = s.encode(101_500, true, &mut b);
        let (back, at, dial) = Stations::decode(&b[..n]).unwrap();
        assert_eq!((back.list(), at, dial), (s.list(), 101_500, true));
        // a cut file keeps what is whole
        assert_eq!(khz(&Stations::decode(&b[..n - 1]).unwrap().0), [88_400]);
        assert!(Stations::decode(b"RAD2").is_none());
        assert!(Stations::decode(b"junkjunkjunkjunk").is_none());
    }

    #[test]
    fn a_damaged_file_gives_only_valid_stations() {
        let mut b = [0xff; FILE_MAX];
        b[..4].copy_from_slice(b"RAD2");
        assert_eq!(Stations::decode(&b), Some((Stations::new(), MIN_KHZ, false)));
        b[16..20].copy_from_slice(&100_000u32.to_le_bytes());
        let s = Stations::decode(&b).unwrap().0;
        assert_eq!((s.list()[0].key, s.list()[0].name.as_str()), (0, ""));
    }

    #[test]
    fn a_full_list_refuses() {
        let mut s = Stations::new();
        for i in 0..MAX as u32 {
            assert!(s.put(s.draft(MIN_KHZ + i * 100)));
        }
        assert!(!s.put(s.draft(MAX_KHZ)));
        assert_eq!(s.draft(MAX_KHZ).key, 0);
        assert!(s.put(*s.get(MIN_KHZ).unwrap()));
    }

    #[test]
    fn a_taken_key_is_swapped() {
        let mut s = Stations::new();
        for k in [88_000, 90_000, 92_000] {
            s.put(s.draft(k));
        }
        s.put(Station { key: 1, ..*s.get(92_000).unwrap() });
        assert_eq!(s.list().iter().map(|s| s.key).collect::<Vec<_>>(), [3, 2, 1]);
        s.put(Station { key: 2, ..s.draft(95_000) });
        assert_eq!(s.list().iter().map(|s| s.key).collect::<Vec<_>>(), [3, 0, 1, 2]);
    }

    #[test]
    fn names_are_cut_at_whole_letters() {
        let mut n = Name::EMPTY;
        "їїїїїїїїїїїїї".chars().for_each(|c| assert!(n.push(c)));
        assert!(n.push('a') && !n.push('ї') && n.push('b') && !n.push('c'));
        n.pop();
        n.pop();
        n.pop();
        assert_eq!(n.as_str().chars().count(), 12);
    }

    #[test]
    fn the_band_wraps_and_the_searches_end() {
        assert_eq!(step(MAX_KHZ, true), MIN_KHZ);
        assert_eq!(step(MIN_KHZ, false), MAX_KHZ);
        assert_eq!(scan_next(88_000, 91_000), Some(91_000));
        assert_eq!(scan_next(107_000, 87_600), None);
        assert_eq!(scan_next(107_000, MAX_KHZ), None);
        assert_eq!(scan_next(91_000, 91_000), None);
        assert_eq!(resume(103_600, true), 103_500);
        assert_eq!(resume(103_600, false), 103_700);
        assert_eq!((resume(MAX_KHZ, true), resume(MIN_KHZ, false)), (MAX_KHZ, MIN_KHZ));
        for up in [true, false] {
            // 2.1 MHz at a time, whether the receiver stops at the edge or wraps
            for wraps in [true, false] {
                let (mut at, mut left, mut runs) = (100_000, MAX_KHZ - MIN_KHZ, 0);
                loop {
                    let to = if up { at + 2100 } else { at - 2100 };
                    let to = match (to > MAX_KHZ, to < MIN_KHZ, wraps) {
                        (true, _, true) => to - 20_500,
                        (_, true, true) => to + 20_500,
                        _ => to.clamp(MIN_KHZ, MAX_KHZ),
                    };
                    runs += 1;
                    match seek_next(at, resume(to, up), up, left) {
                        Some(n) => (at, left) = n,
                        None => break,
                    }
                }
                assert!((10..=11).contains(&runs), "{runs}");
            }
        }
        assert_eq!(seek_next(100_000, 100_000, true, 5000), None);
    }

    #[test]
    fn typed_frequencies() {
        let t = |s: &str| {
            let mut t = Typed::default();
            s.bytes().for_each(|c| t.push(c - b'0'));
            t
        };
        assert_eq!(t("875").khz(), Some(87_500));
        assert_eq!(t("1015").khz(), Some(101_500));
        assert_eq!(t("102").khz(), Some(102_000));
        assert_eq!(t("1080").khz(), Some(108_000));
        assert_eq!(t("1085").khz(), None);
        assert_eq!(t("87").khz(), None);
        assert_eq!(t("10").khz(), None);
        assert_eq!(t("5921").digits(), [9, 2, 1]);
        assert_eq!(t("120").digits(), [1, 0]);
    }
}
