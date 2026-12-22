//! The files. The first 1024 bytes are an ID3v2 tag (MP3) or the chunks before the samples (WAV); marks, start time, length and
//! waveform are in there, so other players and computers see a normal file. The head is rewritten when the recording ends.
use core::fmt::Write;

pub const HEAD: usize = 1024;
pub const MARKS: usize = 16;
pub const PEAKS: usize = 200;
/// Of a recording's name, without ".mp3".
pub const NAME_CHARS: usize = 40;
/// Enough of the head for [`Info::peek`].
pub const PEEK: usize = 96;
const MAGIC: &[u8] = b"LOSOSREC1";
const OWNER: &[u8] = b"sc6531e.recorder\0";
const BODY_MP3: usize = 20 + OWNER.len();
const BODY_WAV: usize = 12 + 24 + 8;
const FIXED: usize = MAGIC.len() + 15;

/// Text of up to `N` bytes; what does not fit is left out.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Text<const N: usize> {
    b: [u8; N],
    n: usize,
}
impl<const N: usize> Text<N> {
    pub const EMPTY: Self = Text { b: [0; N], n: 0 };
    pub fn new(a: core::fmt::Arguments) -> Self {
        let mut t = Self::EMPTY;
        let _ = t.write_fmt(a);
        t
    }
    pub fn s(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}
impl<const N: usize> Write for Text<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.chars() {
            let l = c.len_utf8();
            c.encode_utf8(self.b.get_mut(self.n..self.n + l).ok_or(core::fmt::Error)?);
            self.n += l;
        }
        Ok(())
    }
}
pub type Txt = Text<96>;
#[macro_export]
macro_rules! txt { ($($a:tt)*) => { $crate::file::Txt::new(format_args!($($a)*)) } }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Quality {
    Speech,
    Standard,
    High,
    Studio,
}
impl Quality {
    pub const ALL: [Quality; 4] = [Quality::Speech, Quality::Standard, Quality::High, Quality::Studio];
    pub fn rate(self) -> u32 {
        [16_000, 32_000, 48_000, 16_000][self as usize]
    }
    pub fn kbps(self) -> u32 {
        [32, 64, 128, 256][self as usize]
    }
    pub fn bytes_per_second(self) -> u32 {
        self.kbps() * 125
    }
    pub fn wav(self) -> bool {
        self == Quality::Studio
    }
    pub fn ext(self) -> &'static str {
        if self.wav() { "wav" } else { "mp3" }
    }
    pub fn name(self) -> &'static str {
        ["Мова", "Стандарт", "Висока", "Студія"][self as usize]
    }
    pub fn short(self) -> &'static str {
        ["MP3 32", "MP3 64", "MP3 128", "WAV"][self as usize]
    }
    pub fn format(self) -> &'static str {
        ["MP3 · 32 кбіт/с", "MP3 · 64 кбіт/с", "MP3 · 128 кбіт/с", "WAV · 16 біт"][self as usize]
    }
    /// Seconds that fit in `kib`.
    pub fn seconds(self, kib: u32) -> u32 {
        (kib as u64 * 1024 / self.bytes_per_second() as u64) as u32
    }
}

pub type MarkName = Text<39>;
/// Of a mark in the head: time, length of the name, name.
const MARK: usize = 44;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark {
    pub ms: u32,
    pub name: MarkName,
}

/// Peaks of the whole recording. When the table is full, pairs are merged and each peak stands for twice as long.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wave {
    pub peaks: [u8; PEAKS],
    pub n: usize,
    /// How many of [`push`](Wave::push) make one peak, and how many are in the last one.
    per: u32,
    have: u32,
}
impl Wave {
    pub const EMPTY: Self = Wave { peaks: [0; PEAKS], n: 0, per: 1, have: 0 };
    pub fn push(&mut self, peak: u8) {
        if self.n == 0 || self.have == self.per {
            if self.n == PEAKS {
                for i in 0..PEAKS / 2 {
                    self.peaks[i] = self.peaks[2 * i].max(self.peaks[2 * i + 1]);
                }
                self.n = PEAKS / 2;
                self.per *= 2;
            }
            self.peaks[self.n] = 0;
            self.n += 1;
            self.have = 0;
        }
        let p = &mut self.peaks[self.n - 1];
        *p = peak.max(*p);
        self.have += 1;
    }
    /// The peak at `x` of a picture `w` wide.
    pub fn at(&self, x: i32, w: i32) -> i32 {
        if self.n == 0 { 0 } else { self.peaks[(x.max(0) as usize * self.n / w as usize).min(self.n - 1)] as i32 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Info {
    pub quality: Quality,
    /// Seconds since 2000-01-01, or -1.
    pub start: i64,
    /// 0: the recording was not finished; the size tells its length.
    pub ms: u32,
    marks: [Mark; MARKS],
    marks_n: usize,
    pub wave: Wave,
}

impl Info {
    pub const fn new(quality: Quality, start: i64) -> Self {
        Info { quality, start, ms: 0, marks: [Mark { ms: 0, name: MarkName::EMPTY }; MARKS], marks_n: 0, wave: Wave::EMPTY }
    }
    pub fn marks(&self) -> &[Mark] {
        &self.marks[..self.marks_n]
    }
    /// The place of the new mark; none if there are too many, or one is within half a second.
    pub fn add_mark(&mut self, ms: u32) -> Option<usize> {
        if self.marks_n == MARKS || self.marks().iter().any(|m| m.ms.abs_diff(ms) < 500) {
            return None;
        }
        let at = self.marks().iter().filter(|m| m.ms < ms).count();
        self.marks[self.marks_n] = Mark { ms, name: MarkName::EMPTY };
        self.marks_n += 1;
        self.marks[at..self.marks_n].rotate_right(1);
        Some(at)
    }
    pub fn remove_mark(&mut self, i: usize) {
        if i < self.marks_n {
            self.marks[i..self.marks_n].rotate_left(1);
            self.marks_n -= 1;
        }
    }
    pub fn name_mark(&mut self, i: usize, name: &str) {
        self.marks[i].name = MarkName::new(format_args!("{name}"));
    }

    /// `data`: bytes of sound after the head.
    pub fn head(&self, data: u32) -> [u8; HEAD] {
        let mut h = [0; HEAD];
        let at = if self.quality.wav() {
            let rate = self.quality.rate();
            h[..4].copy_from_slice(b"RIFF");
            h[4..8].copy_from_slice(&(data + HEAD as u32 - 8).to_le_bytes());
            h[8..16].copy_from_slice(b"WAVEfmt ");
            h[16] = 16;
            (h[20], h[22]) = (1, 1);
            h[24..28].copy_from_slice(&rate.to_le_bytes());
            h[28..32].copy_from_slice(&(rate * 2).to_le_bytes());
            (h[32], h[34]) = (2, 16);
            h[36..40].copy_from_slice(b"LSOS");
            h[40..44].copy_from_slice(&((HEAD - 8 - BODY_WAV) as u32).to_le_bytes());
            h[HEAD - 8..HEAD - 4].copy_from_slice(b"data");
            h[HEAD - 4..].copy_from_slice(&data.to_le_bytes());
            BODY_WAV
        } else {
            let size = HEAD - 10;
            h[..4].copy_from_slice(b"ID3\x03");
            (h[8], h[9]) = ((size >> 7) as u8, (size & 127) as u8);
            h[10..14].copy_from_slice(b"PRIV");
            h[14..18].copy_from_slice(&((OWNER.len() + FIXED + MARKS * MARK + PEAKS) as u32).to_be_bytes());
            h[20..BODY_MP3].copy_from_slice(OWNER);
            BODY_MP3
        };
        let b = &mut h[at..];
        let m = MAGIC.len();
        b[..m].copy_from_slice(MAGIC);
        b[m] = self.quality as u8;
        b[m + 1..m + 9].copy_from_slice(&self.start.to_le_bytes());
        b[m + 9..m + 13].copy_from_slice(&self.ms.to_le_bytes());
        (b[m + 13], b[m + 14]) = (self.marks_n as u8, self.wave.n as u8);
        for (d, k) in b[FIXED..].chunks_exact_mut(MARK).zip(self.marks()) {
            d[..4].copy_from_slice(&k.ms.to_le_bytes());
            d[4] = k.name.n as u8;
            d[5..].copy_from_slice(&k.name.b);
        }
        b[FIXED + MARKS * MARK..][..PEAKS].copy_from_slice(&self.wave.peaks);
        h
    }

    fn body(h: &[u8]) -> Option<&[u8]> {
        let b = h.get(if h.starts_with(b"RIFF") { BODY_WAV } else { BODY_MP3 }..)?;
        (b.len() >= FIXED && b.starts_with(MAGIC)).then_some(&b[MAGIC.len()..])
    }
    /// Quality, start, length and number of marks from the first [`PEEK`] bytes of a file of `size` bytes.
    pub fn peek(h: &[u8], size: u32) -> Option<(Quality, i64, u32, u8)> {
        let b = Self::body(h)?;
        let q = *Quality::ALL.get(b[0] as usize)?;
        let ms = u32::from_le_bytes(b[9..13].try_into().ok()?);
        let ms = if ms == 0 { (size.saturating_sub(HEAD as u32) as u64 * 1000 / q.bytes_per_second() as u64) as u32 } else { ms };
        Some((q, i64::from_le_bytes(b[1..9].try_into().ok()?), ms, b[13].min(MARKS as u8)))
    }
    pub fn decode(h: &[u8], size: u32) -> Option<Info> {
        let (quality, start, ms, marks) = Self::peek(h, size)?;
        let b = Self::body(h.get(..HEAD)?)?;
        let mut i = Info::new(quality, start);
        (i.ms, i.marks_n) = (ms, marks as usize);
        let rest = &b[FIXED - MAGIC.len()..];
        for (m, d) in i.marks[..marks as usize].iter_mut().zip(rest.chunks_exact(MARK)) {
            m.ms = u32::from_le_bytes(d[..4].try_into().ok()?);
            m.name.n = (d[4] as usize).min(39);
            m.name.b.copy_from_slice(&d[5..]);
        }
        i.wave.n = (b[14] as usize).min(PEAKS);
        i.wave.peaks.copy_from_slice(rest.get(MARKS * MARK..MARKS * MARK + PEAKS)?);
        Some(i)
    }
}

/// The number in "Запис 012.mp3" or "REC00012.MP3".
pub fn number(name: &str) -> Option<u32> {
    let s = name.rsplit_once('.')?.0;
    s.strip_prefix("Запис ").or(s.strip_prefix("REC"))?.parse().ok()
}
/// Without ".mp3".
pub fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |s| s.0)
}

/// 1:24 or 1:02:03
pub fn clock(ms: u32) -> Txt {
    let s = ms / 1000;
    if s < 3600 { txt!("{}:{:02}", s / 60, s % 60) } else { txt!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
}
pub fn size(bytes: u32) -> Txt {
    let kib = bytes / 1024;
    match kib {
        0..=999 => txt!("{kib} КБ"),
        _ => amount(kib),
    }
}
/// A size in KiB as megabytes or gigabytes.
pub fn amount(kib: u32) -> Txt {
    let (unit, name) = if kib < 1000 << 10 { (1 << 10, "МБ") } else { (1 << 20, "ГБ") };
    let tenths = (kib as u64 * 10 / unit) as u32;
    if tenths >= 1000 { txt!("{} {name}", tenths / 10) } else { txt!("{},{} {name}", tenths / 10, tenths % 10) }
}
/// "≈ 100 год"
pub fn about(seconds: u32) -> Txt {
    match seconds / 60 {
        m @ 0..=119 => txt!("≈ {m} хв"),
        m => txt!("≈ {} год", m / 60),
    }
}
/// 2 мітки
pub fn marks_word(n: u32) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => "міток",
        (1, _) => "мітка",
        (2..=4, _) => "мітки",
        _ => "міток",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(q: Quality) -> Info {
        let mut i = Info::new(q, 851_000_000);
        i.ms = 167_000;
        for ms in [90_000, 5_000, 40_000] {
            i.add_mark(ms).unwrap();
        }
        i.name_mark(1, "Другий закон Ньютона");
        (0..500).for_each(|k| i.wave.push((k % 251) as u8));
        i
    }

    #[test]
    fn heads_come_back() {
        for q in Quality::ALL {
            let i = info(q);
            let h = i.head(q.bytes_per_second() * 167);
            let size = HEAD as u32 + q.bytes_per_second() * 167;
            let mut back = Info::decode(&h, size).unwrap();
            (back.wave.per, back.wave.have) = (i.wave.per, i.wave.have);
            assert_eq!(back, i);
            assert_eq!(Info::peek(&h[..PEEK], size), Some((q, 851_000_000, 167_000, 3)));
            // not finished: the length comes from the size
            let h = Info::new(q, -1).head(0);
            assert_eq!(Info::peek(&h[..PEEK], size), Some((q, -1, 167_000, 0)));
        }
        assert_eq!(Info::decode(&[0; HEAD], 5000), None);
        assert_eq!(Info::peek(b"ID3", 3), None);
    }

    #[test]
    fn other_programs_find_the_sound() {
        let h = info(Quality::High).head(9);
        assert_eq!(((h[8] as usize) << 7 | h[9] as usize) + 10, HEAD);
        let h = info(Quality::Studio).head(3200);
        let u32at = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!((u32at(4) + 8, &h[36..40], 44 + u32at(40)), (HEAD + 3200, &b"LSOS"[..], HEAD - 8));
        assert_eq!((&h[HEAD - 8..HEAD - 4], u32at(HEAD - 4)), (&b"data"[..], 3200));
    }

    #[test]
    fn marks_stay_in_order() {
        let mut i = info(Quality::High);
        assert_eq!(i.marks().iter().map(|m| m.ms).collect::<Vec<_>>(), [5_000, 40_000, 90_000]);
        assert_eq!(i.marks()[1].name.s(), "Другий закон Ньютона");
        assert_eq!(i.add_mark(40_300), None);
        i.remove_mark(0);
        assert_eq!(i.marks().len(), 2);
        for k in 0..30 {
            i.add_mark(200_000 + k * 1000);
        }
        assert_eq!(i.marks().len(), MARKS);
    }

    #[test]
    fn long_waves_are_thinned() {
        let mut w = Wave::EMPTY;
        for i in 0..100_000 {
            w.push(if i < 50_000 { 10 } else { 200 });
        }
        assert!((PEAKS / 2..=PEAKS).contains(&w.n));
        assert_eq!((w.at(0, 220), w.at(219, 220)), (10, 200));
        assert!((w.peaks[..w.n].iter().filter(|p| **p == 10).count() as i32 * 2 - w.n as i32).abs() <= 2);
    }

    #[test]
    fn words() {
        assert_eq!((number("Запис 012.mp3"), number("REC00012.MP3"), number("Нарада.mp3")), (Some(12), Some(12), None));
        assert_eq!((clock(84_900).s(), clock(3_723_000).s()), ("1:24", "1:02:03"));
        assert_eq!((size(1_400_000).s(), size(5000).s(), amount(28_656_000).s()), ("1,3 МБ", "4 КБ", "27,3 ГБ"));
        assert_eq!((about(360_000).s(), about(600).s()), ("≈ 100 год", "≈ 10 хв"));
        assert_eq!([1, 2, 5, 11, 21].map(marks_word), ["мітка", "мітки", "міток", "міток", "мітка"]);
    }
}
