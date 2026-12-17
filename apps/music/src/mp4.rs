//! The parts of the MP4 container needed to play an .m4a: the AAC track's sample tables, and the iTunes tags.
use crate::src::Src;
use crate::tags::{Cover, CoverKind, Tags};
use crate::text::Label;

/// Call `f(fourcc, body_start, body_end)` for every box in `[start, end)`.
fn boxes<S: Src>(s: &mut S, start: u32, end: u32, mut f: impl FnMut(&mut S, [u8; 4], u32, u32)) {
    let mut at = start;
    for _ in 0..4096 {
        if at.saturating_add(8) > end {
            break;
        }
        let mut h = [0u8; 8];
        if !s.exact(at, &mut h) {
            break;
        }
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let mut body = at + 8;
        if size == 1 {
            let (Some(hi), Some(lo)) = (s.be32(at + 8), s.be32(at + 12)) else { break };
            size = (hi as u64) << 32 | lo as u64;
            body = at + 16;
        } else if size == 0 {
            size = (end - at) as u64;
        }
        let next = at as u64 + size;
        if next < body as u64 || next > end as u64 {
            break;
        }
        f(s, [h[4], h[5], h[6], h[7]], body, next as u32);
        at = next as u32;
    }
}

fn child<S: Src>(s: &mut S, start: u32, end: u32, name: &[u8; 4]) -> Option<(u32, u32)> {
    let mut found = None;
    boxes(s, start, end, |_, n, a, b| {
        if found.is_none() && n == *name {
            found = Some((a, b));
        }
    });
    found
}

/// A table of big-endian u32s in the file, read through a small window.
#[derive(Clone, Copy)]
struct Table {
    at: u32,
    len: u32,
    win: [u8; 512],
    win_first: u32,
    win_len: u32,
}

impl Table {
    const EMPTY: Table = Table { at: 0, len: 0, win: [0; 512], win_first: 0, win_len: 0 };

    fn get<S: Src>(&mut self, s: &mut S, i: u32) -> Option<u32> {
        if i >= self.len {
            return None;
        }
        if i < self.win_first || i >= self.win_first + self.win_len {
            let n = (self.len - i).min(128);
            if !s.exact(self.at + i * 4, &mut self.win[..n as usize * 4]) {
                return None;
            }
            (self.win_first, self.win_len) = (i, n);
        }
        let o = (i - self.win_first) as usize * 4;
        Some(u32::from_be_bytes(self.win[o..o + 4].try_into().unwrap()))
    }
}

/// Sample-by-sample position in the AAC track.
pub struct Track {
    pub rate: u32,
    pub channels: u32,
    pub duration_ms: u32,
    pub samples: u32,
    fixed_size: u32,
    sizes: Table,
    chunks: Table,
    stsc: Table,
    // cursor
    sample: u32,
    chunk: u32,
    left_in_chunk: u32,
    stsc_i: u32,
    offset: u32,
}

const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

impl Track {
    pub const fn empty() -> Track {
        Track {
            rate: 0, channels: 0, duration_ms: 0, samples: 0, fixed_size: 0,
            sizes: Table::EMPTY, chunks: Table::EMPTY, stsc: Table::EMPTY,
            sample: 0, chunk: 0, left_in_chunk: 0, stsc_i: 0, offset: 0,
        }
    }

    pub fn open<S: Src>(&mut self, s: &mut S) -> Result<(), &'static str> {
        let size = s.size();
        let (ms, me) = child(s, 0, size, b"moov").ok_or("Not an MP4 file")?;
        let mut traks = [(0u32, 0u32); 4];
        let mut n = 0;
        boxes(s, ms, me, |_, name, a, b| {
            if name == *b"trak" && n < 4 {
                traks[n] = (a, b);
                n += 1;
            }
        });
        for &(ts, te) in &traks[..n] {
            let Some((ds, de)) = child(s, ts, te, b"mdia") else { continue };
            let Some((hs, _)) = child(s, ds, de, b"hdlr") else { continue };
            if s.be32(hs + 8) != Some(u32::from_be_bytes(*b"soun")) {
                continue;
            }
            let (hd, _) = child(s, ds, de, b"mdhd").ok_or("Bad MP4")?;
            let v1 = s.be32(hd).ok_or("Bad MP4")? >> 24 == 1;
            let (scale, dur) = if v1 {
                (s.be32(hd + 20), s.be32(hd + 24).zip(s.be32(hd + 28)).map(|(h, l)| (h as u64) << 32 | l as u64))
            } else {
                (s.be32(hd + 12), s.be32(hd + 16).map(u64::from))
            };
            if let (Some(sc @ 1..), Some(d)) = (scale, dur) {
                self.duration_ms = (d * 1000 / sc as u64) as u32;
            }
            let (is, ie) = child(s, ds, de, b"minf").ok_or("Bad MP4")?;
            let (bs, be) = child(s, is, ie, b"stbl").ok_or("Bad MP4")?;
            let (sd, se) = child(s, bs, be, b"stsd").ok_or("Bad MP4")?;
            let (es, ee) = child(s, sd + 8, se, b"mp4a").ok_or("Not AAC (ALAC?)")?;
            self.config(s, es, ee)?;

            let (z, _) = child(s, bs, be, b"stsz").ok_or("Bad MP4")?;
            self.fixed_size = s.be32(z + 4).ok_or("Bad MP4")?;
            self.samples = s.be32(z + 8).ok_or("Bad MP4")?;
            self.sizes = Table { at: z + 12, len: if self.fixed_size == 0 { self.samples } else { 0 }, ..Table::EMPTY };
            let (c, _) = child(s, bs, be, b"stco").ok_or("MP4 too large")?;
            self.chunks = Table { at: c + 8, len: s.be32(c + 4).ok_or("Bad MP4")?, ..Table::EMPTY };
            let (t, _) = child(s, bs, be, b"stsc").ok_or("Bad MP4")?;
            let entries = s.be32(t + 4).ok_or("Bad MP4")?;
            self.stsc = Table { at: t + 8, len: entries.saturating_mul(3), ..Table::EMPTY };
            return self.seek(s, 0);
        }
        Err("No audio track")
    }

    /// AudioSpecificConfig from the `esds` box inside the `mp4a` sample entry.
    fn config<S: Src>(&mut self, s: &mut S, start: u32, end: u32) -> Result<(), &'static str> {
        let mut h = [0u8; 28];
        if !s.exact(start, &mut h) {
            return Err("Bad MP4");
        }
        let extra = match h[9] {
            1 => 16,
            2 => 36,
            _ => 0,
        };
        let (mut a, mut b) = (start + 28 + extra, end);
        if let Some((ws, we)) = child(s, a, b, b"wave") {
            (a, b) = (ws, we);
        }
        let (es, ee) = child(s, a, b, b"esds").ok_or("Bad MP4")?;
        let mut d = [0u8; 96];
        let n = s.read_at(es, &mut d[..((ee - es) as usize).min(96)]);
        let d = &d[..n];
        // descriptors: 03 (ES) > 04 (decoder config) > 05 (decoder specific info = AudioSpecificConfig)
        let mut i = 4;
        while i < d.len() {
            let tag = d[i];
            i += 1;
            while i < d.len() && d[i] & 0x80 != 0 {
                i += 1;
            }
            i += 1;
            match tag {
                3 => {
                    let flags = *d.get(i + 2).ok_or("Bad MP4")?;
                    i += 3 + if flags & 0x80 != 0 { 2 } else { 0 } + if flags & 0x20 != 0 { 2 } else { 0 };
                }
                4 => i += 13,
                5 => {
                    let asc = d.get(i..i + 2).ok_or("Bad MP4")?;
                    let object = asc[0] >> 3;
                    let idx = ((asc[0] & 7) << 1 | asc[1] >> 7) as usize;
                    if !matches!(object, 2 | 5 | 29) {
                        return Err("Unsupported AAC type");
                    }
                    self.rate = *RATES.get(idx).ok_or("Unsupported AAC rate")?;
                    // parametric stereo (29) has a mono core
                    self.channels = if object == 29 { 1 } else { (asc[1] >> 3 & 15) as u32 };
                    if !(1..=2).contains(&self.channels) {
                        return Err("Only mono/stereo AAC");
                    }
                    return Ok(());
                }
                _ => break,
            }
        }
        Err("Bad MP4")
    }

    fn size_of<S: Src>(&mut self, s: &mut S, i: u32) -> Option<u32> {
        if self.fixed_size != 0 { Some(self.fixed_size) } else { self.sizes.get(s, i) }
    }

    fn samples_in_chunk<S: Src>(&mut self, s: &mut S) -> Option<u32> {
        // stsc entries are (first_chunk (1-based), samples_per_chunk, description)
        while self.stsc.get(s, (self.stsc_i + 1) * 3).is_some_and(|first| first <= self.chunk + 1) {
            self.stsc_i += 1;
        }
        self.stsc.get(s, self.stsc_i * 3 + 1)
    }

    pub fn seek<S: Src>(&mut self, s: &mut S, sample: u32) -> Result<(), &'static str> {
        let target = sample.min(self.samples);
        (self.sample, self.chunk, self.stsc_i) = (0, 0, 0);
        loop {
            let n = self.samples_in_chunk(s).filter(|&n| n > 0).ok_or("Bad MP4")?;
            if self.sample + n > target || self.chunk + 1 >= self.chunks.len {
                self.offset = self.chunks.get(s, self.chunk).ok_or("Bad MP4")?;
                self.left_in_chunk = n;
                break;
            }
            self.sample += n;
            self.chunk += 1;
        }
        while self.sample < target {
            self.offset += self.size_of(s, self.sample).ok_or("Bad MP4")?;
            self.sample += 1;
            self.left_in_chunk = self.left_in_chunk.saturating_sub(1);
        }
        Ok(())
    }

    /// File offset and length of the next AAC frame, or None at the end.
    pub fn next<S: Src>(&mut self, s: &mut S) -> Option<(u32, u32)> {
        if self.sample >= self.samples {
            return None;
        }
        if self.left_in_chunk == 0 {
            self.chunk += 1;
            self.left_in_chunk = self.samples_in_chunk(s).filter(|&n| n > 0)?;
            self.offset = self.chunks.get(s, self.chunk)?;
        }
        let len = self.size_of(s, self.sample)?;
        let at = self.offset;
        self.offset = self.offset.checked_add(len)?;
        self.sample += 1;
        self.left_in_chunk -= 1;
        Some((at, len))
    }

    pub fn position(&self) -> u32 {
        self.sample
    }
}

/// iTunes-style metadata: moov > udta > meta > ilst.
pub fn tags<S: Src>(s: &mut S, out: &mut Tags) {
    let size = s.size();
    let Some((ms, me)) = child(s, 0, size, b"moov") else { return };
    let Some((us, ue)) = child(s, ms, me, b"udta") else { return };
    let Some((ts, te)) = child(s, us, ue, b"meta") else { return };
    let Some((ls, le)) = child(s, ts + 4, te, b"ilst") else { return };
    boxes(s, ls, le, |s, name, a, b| {
        let Some((ds, de)) = child(s, a, b, b"data") else { return };
        if de < ds + 8 {
            return;
        }
        let (at, len) = (ds + 8, de - ds - 8);
        let text = |s: &mut S| {
            let mut buf = [0u8; 192];
            let n = s.read_at(at, &mut buf[..(len as usize).min(192)]);
            Label::from_utf8(&buf[..n])
        };
        match &name {
            b"\xa9nam" => out.title = text(s),
            b"\xa9ART" => out.artist = text(s),
            b"\xa9alb" => out.album = text(s),
            b"covr" => {
                let mut m = [0u8; 4];
                if s.exact(at, &mut m) {
                    out.cover = CoverKind::sniff(&m).map(|kind| Cover { offset: at, len, kind });
                }
            }
            _ => {}
        }
    });
}
