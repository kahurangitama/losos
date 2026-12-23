//! AVI files with a Motion-JPEG picture and, if there is one, a plain PCM sound track. Everything else is skipped.

/// Reads the file at an offset; returns how many bytes there were.
pub type Read<'a> = dyn FnMut(u32, &mut [u8]) -> usize + 'a;

/// A PCM sound track.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sound {
    pub rate: u32,
    pub channels: u8,
    /// 16 bits a sample, or 8.
    pub wide: bool,
    /// Ids of its chunks start with these digits.
    stream: [u8; 2],
}

impl Sound {
    /// Bytes of one moment.
    pub fn block(&self) -> usize {
        self.channels as usize * if self.wide { 2 } else { 1 }
    }
    /// Contents of a `strf` chunk.
    fn read(d: &[u8], stream: [u8; 2]) -> Option<Sound> {
        let half = |at| u16::from_le_bytes([d[at], d[at + 1]]);
        let s = Sound { rate: le(d, 4), channels: half(2) as u8, wide: half(14) == 16, stream };
        (half(0) == 1 && matches!(half(2), 1 | 2) && matches!(half(14), 8 | 16) && half(12) as usize == s.block()).then_some(s)
    }
    fn is_part(&self, id: &[u8]) -> bool {
        id[..2] == self.stream && id[2..4] == *b"wb"
    }
    /// Turn whole moments into mono samples; returns how many.
    pub fn samples(&self, d: &[u8], out: &mut [i16]) -> usize {
        let one = |b: &[u8]| if self.wide { i16::from_le_bytes([b[0], b[1]]) as i32 } else { (b[0] as i32 - 128) << 8 };
        let half = self.block() / self.channels as usize;
        d.chunks_exact(self.block()).zip(out).map(|(b, o)| *o = if self.channels == 2 { (one(b) + one(&b[half..])) / 2 } else { one(b) } as i16).count()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Head {
    pub w: u16,
    pub h: u16,
    /// Microseconds from frame to frame.
    pub us: u32,
    /// Number of frames, 0 = not known (a recording that was cut off).
    pub count: u32,
    /// First chunk of the film.
    start: u32,
    /// Where the index should be.
    index: u32,
    /// Ids of the picture's chunks start with these digits.
    stream: [u8; 2],
    pub sound: Option<Sound>,
}

const NONE: Head = Head { w: 0, h: 0, us: 0, count: 0, start: 0, index: 0, stream: [0; 2], sound: None };

fn le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// End of a chunk's contents: they are padded to an even length.
fn after(at: u32, len: u32) -> Option<u32> {
    at.checked_add(8)?.checked_add(len)?.checked_add(len & 1)
}

impl Head {
    /// None if this is not an AVI file, or its picture is not Motion-JPEG.
    pub fn read(read: &mut Read) -> Option<Head> {
        let mut b = [0u8; 12];
        if read(0, &mut b) != 12 || b[..4] != *b"RIFF" || b[8..] != *b"AVI " {
            return None;
        }
        let mut h = NONE;
        let (mut at, mut streams, mut picture, mut sound) = (12u32, 0u8, false, false);
        // a header has a dozen chunks
        for _ in 0..200 {
            if read(at, &mut b) != 12 {
                return None;
            }
            let len = le(&b, 4);
            let mut d = [0u8; 40];
            match (&b[..4], &b[8..]) {
                (b"LIST", b"movi") => {
                    h.start = at + 12;
                    h.index = after(at, len).unwrap_or(0);
                    return (h.w != 0 && h.h != 0 && h.us != 0).then_some(h);
                }
                (b"LIST", b"hdrl" | b"strl") => {
                    at += 12;
                    continue;
                }
                (b"avih", _) if read(at + 8, &mut d) == 40 => (h.us, h.count) = (le(&d, 0), le(&d, 16)),
                (b"strh", _) => {
                    let whole = read(at + 8, &mut d) == 40;
                    picture = whole && d[..4] == *b"vids" && h.w == 0;
                    sound = whole && d[..4] == *b"auds" && h.sound.is_none();
                    if picture {
                        h.stream = [b'0' + streams / 10, b'0' + streams % 10];
                        let (scale, rate) = (le(&d, 20) as u64, le(&d, 24) as u64);
                        if scale != 0 && rate != 0 {
                            h.us = (scale * 1_000_000 / rate).min(10_000_000) as u32;
                        }
                        if le(&d, 32) != 0 {
                            h.count = le(&d, 32);
                        }
                    }
                    streams = (streams + 1).min(99);
                }
                (b"strf", _) if picture => {
                    if read(at + 8, &mut d) != 40 || !d[16..20].eq_ignore_ascii_case(b"MJPG") {
                        return None;
                    }
                    (h.w, h.h) = (le(&d, 4) as u16, (le(&d, 8) as i32).unsigned_abs() as u16);
                    picture = false;
                }
                (b"strf", _) if sound && len >= 16 => {
                    if read(at + 8, &mut d[..16]) == 16 {
                        let n = streams.saturating_sub(1);
                        h.sound = Sound::read(&d, [b'0' + n / 10, b'0' + n % 10]);
                    }
                    sound = false;
                }
                _ => {}
            }
            at = after(at, len)?;
        }
        None
    }

    pub fn ms(&self, frame: u32) -> u32 {
        (frame as u64 * self.us as u64 / 1000) as u32
    }
    pub fn frame_at(&self, ms: u32) -> u32 {
        (ms as u64 * 1000 / self.us as u64) as u32
    }
    fn is_picture(&self, id: &[u8]) -> bool {
        id[..2] == self.stream && matches!(&id[2..4], b"dc" | b"db" | b"DC" | b"DB")
    }
}

const MARKS: usize = 1024;

pub struct Film {
    pub head: Head,
    /// Chunk of every `step`-th frame, as far as known, and the bytes of sound before it.
    marks: [(u32, u32); MARKS],
    known: usize,
    step: u32,
    at: u32,
    /// Bytes of sound before `at`.
    heard: u32,
    /// Number of the frame that `next` gives.
    pub next: u32,
    voice: Voice,
}

/// Where the sound is read: it has its own place in the file, ahead of the picture's.
struct Voice {
    /// Next chunk, and the bytes of sound before it.
    at: u32,
    before: u32,
    /// What is left of the chunk being read.
    from: u32,
    left: u32,
}

enum Chunk {
    Picture(u32, u32),
    Sound(u32, u32),
}

/// The next chunk of the film from `at` on, which moves behind it.
fn chunk(head: &Head, at: &mut u32, read: &mut Read) -> Option<Chunk> {
    loop {
        let mut b = [0u8; 12];
        if read(*at, &mut b) < 8 {
            return None;
        }
        let (from, len) = (*at, le(&b, 4));
        if matches!((&b[..4], &b[8..]), (b"RIFF", b"AVIX") | (b"LIST", b"movi" | b"rec ")) {
            *at = from + 12;
            continue;
        }
        if !b[..4].iter().all(|c| (0x20..0x7f).contains(c)) {
            return None;
        }
        *at = after(from, len)?;
        if head.is_picture(&b) {
            return Some(Chunk::Picture(from, len));
        }
        if head.sound.is_some_and(|s| s.is_part(&b)) {
            return Some(Chunk::Sound(from + 8, len));
        }
    }
}

impl Film {
    /// All zeros, so that it takes no room in the app file.
    pub const EMPTY: Film = Film { head: NONE, marks: [(0, 0); MARKS], known: 0, step: 0, at: 0, heard: 0, next: 0, voice: Voice { at: 0, before: 0, from: 0, left: 0 } };

    /// `work` holds a part of the index at a time: a few KiB.
    pub fn open(&mut self, read: &mut Read, work: &mut [u8]) -> bool {
        let Some(head) = Head::read(read) else { return false };
        (self.head, self.known, self.step, self.at, self.heard, self.next) = (head, 0, 1, head.start, 0, 0);
        self.voice = Voice { at: head.start, before: 0, from: 0, left: 0 };
        let mut b = [0u8; 8];
        if head.index != 0 && read(head.index, &mut b) == 8 && b[..4] == *b"idx1" {
            self.read_index(read, le(&b, 4), work);
        }
        true
    }

    fn read_index(&mut self, read: &mut Read, len: u32, work: &mut [u8]) {
        let (mut at, end) = (self.head.index + 8, (self.head.index + 8).saturating_add(len));
        let (mut base, mut frame, mut heard, head) = (None, 0, 0u32, self.head);
        while at < end {
            let want = (work.len() & !15).min((end - at) as usize & !15);
            let got = read(at, &mut work[..want]) & !15;
            if got == 0 {
                break;
            }
            for e in work[..got].chunks_exact(16) {
                if head.sound.is_some_and(|s| s.is_part(e)) {
                    heard = heard.saturating_add(le(e, 12));
                }
                if !head.is_picture(e) {
                    continue;
                }
                let to = le(e, 8);
                // offsets count from the start of the file or from the word "movi"
                let base = *base.get_or_insert_with(|| {
                    let mut id = [0u8; 4];
                    if read(to, &mut id) == 4 && id == e[..4] { 0 } else { head.start - 4 }
                });
                let Some(to) = to.checked_add(base) else { return };
                self.mark(frame, (to, heard));
                frame += 1;
            }
            at += got as u32;
        }
        if frame != 0 {
            self.head.count = frame;
        }
    }

    fn mark(&mut self, frame: u32, at: (u32, u32)) {
        if frame != self.known as u32 * self.step {
            return;
        }
        if self.known == MARKS {
            for i in 0..MARKS / 2 {
                self.marks[i] = self.marks[2 * i];
            }
            (self.known, self.step) = (MARKS / 2, self.step * 2);
        }
        // the table is full only when its size is even, so `frame` is a multiple of the doubled step too
        self.marks[self.known] = at;
        self.known += 1;
    }

    /// Offset and size of the next frame's JPEG (size 0: the picture stays the same). None at the end.
    pub fn next(&mut self, read: &mut Read) -> Option<(u32, u32)> {
        loop {
            match chunk(&self.head, &mut self.at, read)? {
                Chunk::Sound(_, len) => self.heard = self.heard.saturating_add(len),
                Chunk::Picture(at, len) => {
                    self.mark(self.next, (at, self.heard));
                    self.next += 1;
                    return Some((at + 8, len));
                }
            }
        }
    }

    /// Make `next` give `frame`, or stop at the end of the film.
    pub fn seek(&mut self, frame: u32, read: &mut Read) {
        let slot = ((frame / self.step) as usize).min(self.known.saturating_sub(1));
        let from = slot as u32 * self.step;
        if self.next > frame || self.next < from {
            ((self.at, self.heard), self.next) = if self.known == 0 { ((self.head.start, 0), 0) } else { (self.marks[slot], from) };
        }
        while self.next < frame && self.next(read).is_some() {}
    }

    /// Make `sound` go on `ms` into the film. False: there is no sound there.
    pub fn seek_sound(&mut self, ms: u32, read: &mut Read) -> bool {
        let Some(s) = self.head.sound else { return false };
        let to = (ms as u64 * s.rate as u64 / 1000 * s.block() as u64).min(u32::MAX as u64) as u32;
        let slot = self.marks[..self.known].partition_point(|m| m.1 <= to);
        let (at, before) = if slot == 0 { (self.head.start, 0) } else { self.marks[slot - 1] };
        self.voice = Voice { at, before, from: 0, left: 0 };
        while self.next_sound(read) {
            let v = &mut self.voice;
            // `before` counts the chunk that is open now
            if v.before > to {
                let skip = to.saturating_sub(v.before - v.left);
                (v.from, v.left) = (v.from + skip, v.left - skip);
                return true;
            }
        }
        self.voice.left = 0;
        false
    }

    fn next_sound(&mut self, read: &mut Read) -> bool {
        let v = &mut self.voice;
        loop {
            match chunk(&self.head, &mut v.at, read) {
                Some(Chunk::Sound(from, len)) => {
                    (v.from, v.left, v.before) = (from, len, v.before.saturating_add(len));
                    return true;
                }
                Some(_) => {}
                None => return false,
            }
        }
    }

    /// The next bytes of sound, whole moments only. 0 at the end.
    pub fn sound(&mut self, read: &mut Read, buf: &mut [u8]) -> usize {
        let Some(s) = self.head.sound else { return 0 };
        while self.voice.left < s.block() as u32 {
            if !self.next_sound(read) {
                return 0;
            }
        }
        let want = buf.len().min(self.voice.left as usize) / s.block() * s.block();
        let got = read(self.voice.from, &mut buf[..want]) / s.block() * s.block();
        (self.voice.from, self.voice.left) = (self.voice.from + got as u32, self.voice.left - got as u32);
        got
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8], d: &[u8]) -> Vec<u8> {
        let mut o = [id, &(d.len() as u32).to_le_bytes(), d].concat();
        o.resize(o.len().next_multiple_of(2), 0);
        o
    }
    fn list(kind: &[u8], d: &[u8]) -> Vec<u8> {
        chunk(b"LIST", &[kind, d].concat())
    }
    fn words(w: &[u32]) -> Vec<u8> {
        w.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// Sound first, then the picture at 12.5 frames a second. Frame n holds its number, frame 3 is empty.
    fn film(frames: u32, index: bool, absolute: bool) -> Vec<u8> {
        let mut avih = words(&[66_666, 0, 0, 0, frames, 0, 2, 0, 320, 240]);
        avih.resize(56, 0);
        let strh = |kind: &[u8], handler: &[u8]| [kind, handler, &words(&[0, 0, 0, 2, 25, 0, frames, 0, 0, 0, 0, 0])].concat();
        // 25 moments a second, 8 bits, mono: two a frame
        let pcm = [&[1, 0, 1, 0][..], &words(&[25, 25]), &[1, 0, 8, 0]].concat();
        let strf = [words(&[40, 320, 240]), vec![1, 0, 24, 0], b"MJPG".to_vec(), vec![0; 20]].concat();
        let hdrl = [
            chunk(b"avih", &avih),
            list(b"strl", &[chunk(b"strh", &strh(b"auds", &[0; 4])), chunk(b"strf", &pcm)].concat()),
            list(b"strl", &[chunk(b"strh", &strh(b"vids", b"MJPG")), chunk(b"strf", &strf), chunk(b"strn", b"odd")].concat()),
        ]
        .concat();
        let start = [list(b"hdrl", &hdrl), chunk(b"JUNK", &[0; 33])].concat();
        let base = if absolute { 12 + start.len() as u32 + 8 } else { 0 };
        let (mut movi, mut idx) = (b"movi".to_vec(), vec![]);
        for n in 0..frames {
            let d = if n == 3 { vec![] } else { [&n.to_le_bytes()[..], &vec![7; n as usize % 5]].concat() };
            idx.extend([&b"01dc"[..], &words(&[16, base + movi.len() as u32, d.len() as u32])].concat());
            let pcm = [(2 * n) as u8, (2 * n + 1) as u8];
            movi.extend(chunk(b"01dc", &d));
            idx.extend([&b"00wb"[..], &words(&[16, base + movi.len() as u32, 2])].concat());
            movi.extend(chunk(b"00wb", &pcm));
        }
        let mut o = [start, chunk(b"LIST", &movi)].concat();
        if index {
            o.extend(chunk(b"idx1", &idx));
        }
        chunk(b"RIFF", &[&b"AVI "[..], &o].concat())
    }

    fn reader(f: &[u8]) -> impl FnMut(u32, &mut [u8]) -> usize + '_ {
        move |at, b| {
            let from = &f[f.len().min(at as usize)..];
            let n = from.len().min(b.len());
            b[..n].copy_from_slice(&from[..n]);
            n
        }
    }

    #[test]
    fn frames_come_in_order_and_after_a_jump() {
        for (index, absolute) in [(true, false), (true, true), (false, false)] {
            let f = film(5000, index, absolute);
            let mut r = reader(&f);
            let mut v = Box::new(Film::EMPTY);
            assert!(v.open(&mut r, &mut [0; 100]));
            assert_eq!((v.head.w, v.head.h, v.head.us, v.head.count), (320, 240, 80_000, 5000));
            assert_eq!((v.head.ms(25), v.head.frame_at(2000), v.head.frame_at(1999)), (2000, 25, 24));
            assert_eq!(v.known, if index { 625 } else { 0 });
            let mut number = |v: &mut Film| v.next(&mut r).map(|(at, n)| if n == 0 { u32::MAX } else { le(&f, at as usize) });
            assert_eq!([(); 5].map(|_| number(&mut v)), [Some(0), Some(1), Some(2), Some(u32::MAX), Some(4)]);
            for to in [4321, 17, 18, 4999, 0, 2500] {
                v.seek(to, &mut reader(&f));
                assert_eq!(number(&mut v), Some(to), "{index} {absolute}");
            }
            v.seek(9999, &mut reader(&f));
            assert_eq!((v.next, number(&mut v)), (5000, None));
            assert_eq!(v.known, 625, "found on the way");
            v.seek(1234, &mut reader(&f));
            assert_eq!(number(&mut v), Some(1234));
        }
    }

    #[test]
    fn sound_keeps_its_place() {
        for index in [true, false] {
            let f = film(3000, index, false);
            let mut r = reader(&f);
            let mut v = Box::new(Film::EMPTY);
            assert!(v.open(&mut r, &mut [0; 100]));
            assert_eq!(v.head.sound, Some(Sound { rate: 25, channels: 1, wide: false, stream: *b"00" }));
            // moment n is 40 ms * n into the film and holds n
            for n in [0u32, 1, 2, 4567, 100, 5999, 3] {
                v.seek(n / 2, &mut r);
                assert!(v.seek_sound(n * 40, &mut r));
                let (mut got, mut b) = (Vec::<u8>::new(), [0; 7]);
                while got.len() < 9 {
                    match v.sound(&mut r, &mut b) {
                        0 => break,
                        k => got.extend(&b[..k]),
                    }
                }
                got.truncate(9);
                assert_eq!(got, (n..6000).take(9).map(|n| n as u8).collect::<Vec<_>>(), "{index} {n}");
            }
            assert!(!v.seek_sound(240_000, &mut r));
            assert_eq!(v.sound(&mut r, &mut [0; 8]), 0);
        }
    }

    #[test]
    fn samples_become_mono() {
        let mut o = [0; 4];
        let s = |channels, wide| Sound { rate: 8000, channels, wide, stream: *b"01" };
        assert_eq!((s(1, false).samples(&[0, 128, 255], &mut o), &o[..3]), (3, &[-32768, 0, 32512][..]));
        assert_eq!((s(2, false).samples(&[0, 128, 255, 255], &mut o), &o[..2]), (2, &[-16384, 32512][..]));
        assert_eq!((s(2, true).samples(&[0, 128, 0, 128, 10, 0, 20, 0, 1], &mut o), &o[..2]), (2, &[-32768, 15][..]));
    }

    #[test]
    fn cut_off_and_foreign_files() {
        let f = film(10, false, false);
        let mut v = Box::new(Film::EMPTY);
        for n in 0..f.len() {
            let mut r = reader(&f[..n]);
            if v.open(&mut r, &mut [0; 64]) {
                while let Some((at, len)) = v.next(&mut r) {
                    assert!(at as usize <= n && len < 10);
                }
            }
        }
        let other = f.windows(4).rposition(|w| w == b"MJPG").unwrap();
        let mut g = f.clone();
        g[other..other + 4].copy_from_slice(b"H264");
        assert_eq!(Head::read(&mut reader(&g)), None);
        assert_eq!(Head::read(&mut reader(b"RIFF1234WAVE")), None);
    }
}
