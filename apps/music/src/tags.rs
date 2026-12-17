//! Title / artist / album / cover location from ID3v2.2-2.4, ID3v1, MP4 atoms and WAV INFO chunks.
use crate::src::Src;
use crate::text::Label;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CoverKind {
    Jpeg,
    Png,
}

impl CoverKind {
    pub fn sniff(b: &[u8; 4]) -> Option<Self> {
        match b {
            [0xff, 0xd8, 0xff, _] => Some(Self::Jpeg),
            [0x89, b'P', b'N', b'G'] => Some(Self::Png),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Cover {
    pub offset: u32,
    pub len: u32,
    pub kind: CoverKind,
}

#[derive(Clone, Copy)]
pub struct Tags {
    pub title: Label,
    pub artist: Label,
    pub album: Label,
    pub cover: Option<Cover>,
}

impl Tags {
    pub const fn new() -> Self {
        Self { title: Label::new(), artist: Label::new(), album: Label::new(), cover: None }
    }
}

pub fn read<S: Src>(s: &mut S) -> Tags {
    let mut t = Tags::new();
    let mut h = [0u8; 12];
    if !s.exact(0, &mut h) {
        return t;
    }
    if &h[4..8] == b"ftyp" {
        crate::mp4::tags(s, &mut t);
    } else if &h[..4] == b"RIFF" && &h[8..] == b"WAVE" {
        wav(s, &mut t);
    } else {
        if &h[..3] == b"ID3" {
            id3v2(s, 0, &mut t);
        }
        id3v1(s, &mut t);
    }
    t
}

fn syncsafe(b: &[u8]) -> u32 {
    b.iter().fold(0, |a, &x| a << 7 | (x & 0x7f) as u32)
}

/// Length of an ID3v2 tag starting at `at` (0 if there is none).
pub fn id3v2_len<S: Src>(s: &mut S, at: u32) -> u32 {
    let mut h = [0u8; 10];
    if !s.exact(at, &mut h) || &h[..3] != b"ID3" || h[3] == 0xff {
        return 0;
    }
    10 + syncsafe(&h[6..10]) + if h[5] & 0x10 != 0 { 10 } else { 0 }
}

fn decode_text(b: &[u8]) -> Label {
    let Some((&enc, body)) = b.split_first() else { return Label::new() };
    let mut l = Label::new();
    match enc {
        1 | 2 => {
            let (mut be, mut body) = (enc == 2, body);
            match body {
                [0xff, 0xfe, rest @ ..] => (be, body) = (false, rest),
                [0xfe, 0xff, rest @ ..] => (be, body) = (true, rest),
                _ => {}
            }
            let units = body.chunks_exact(2).map(|p| if be { u16::from_be_bytes([p[0], p[1]]) } else { u16::from_le_bytes([p[0], p[1]]) });
            for c in char::decode_utf16(units.take_while(|&u| u != 0)) {
                l.push(c.unwrap_or('?'));
            }
        }
        3 => return Label::from_utf8(body.split(|&c| c == 0).next().unwrap_or(&[])),
        _ => {
            let body = body.split(|&c| c == 0).next().unwrap_or(&[]);
            if body.iter().any(|&c| c >= 0x80) && core::str::from_utf8(body).is_ok() {
                return Label::from_utf8(body); // UTF-8 mislabelled as Latin-1: common
            }
            // Runs of high bytes are almost always Windows-1251 from old taggers, single ones Latin-1.
            let cyr = body.windows(2).any(|w| w[0] >= 0xc0 && w[1] >= 0xc0);
            for &c in body {
                l.push(match c {
                    0xc0..=0xff if cyr => char::from_u32(0x410 + (c - 0xc0) as u32).unwrap(),
                    0xb3 if cyr => 'і', 0xb2 if cyr => 'І', 0xbf if cyr => 'ї', 0xaf if cyr => 'Ї',
                    0xba if cyr => 'є', 0xaa if cyr => 'Є', 0xb8 if cyr => 'ё', 0xa8 if cyr => 'Ё',
                    _ => c as char,
                });
            }
        }
    }
    l.trim()
}

fn id3v2<S: Src>(s: &mut S, base: u32, t: &mut Tags) {
    let mut h = [0u8; 10];
    if !s.exact(base, &mut h) || &h[..3] != b"ID3" || !(2..=4).contains(&h[3]) {
        return;
    }
    let (ver, flags) = (h[3], h[5]);
    let end = base + 10 + syncsafe(&h[6..10]);
    let mut at = base + 10;
    if flags & 0x40 != 0 && ver > 2 {
        let Some(n) = s.be32(at) else { return };
        at += if ver == 4 { syncsafe(&n.to_be_bytes()) } else { n + 4 };
    }
    let hl = if ver == 2 { 6 } else { 10 };
    let mut front_cover = false;
    for _ in 0..512 {
        if at + hl > end {
            break;
        }
        let mut f = [0u8; 10];
        if !s.exact(at, &mut f[..hl as usize]) || f[0] == 0 {
            break;
        }
        let (id, size): (&[u8], u32) = match ver {
            2 => (&f[..3], u32::from_be_bytes([0, f[3], f[4], f[5]])),
            3 => (&f[..4], u32::from_be_bytes([f[4], f[5], f[6], f[7]])),
            _ => (&f[..4], syncsafe(&f[4..8])),
        };
        let body = at + hl;
        let Some(next) = body.checked_add(size).filter(|&n| n <= end) else { break };
        let text = |s: &mut S| {
            let mut b = [0u8; 256];
            let n = s.read_at(body, &mut b[..(size as usize).min(256)]);
            decode_text(&b[..n])
        };
        match id {
            b"TIT2" | b"TT2" => t.title = text(s),
            b"TPE1" | b"TP1" => t.artist = text(s),
            b"TALB" | b"TAL" => t.album = text(s),
            b"APIC" | b"PIC" if !front_cover && flags & 0x80 == 0 => {
                // encoding, mime (or 3-byte format), picture type, description, then the image itself
                let mut b = [0u8; 256];
                let n = s.read_at(body, &mut b[..(size as usize).min(256)]);
                let b = &b[..n];
                let mut i = if ver == 2 { 4 } else { 1 + b.iter().skip(1).position(|&c| c == 0).map_or(n, |p| p + 1) };
                let Some(&kind) = b.get(i) else { at = next; continue };
                i += 1;
                if matches!(b.first(), Some(1 | 2)) {
                    while i + 1 < n && (b[i] != 0 || b[i + 1] != 0) {
                        i += 2;
                    }
                    i += 2;
                } else {
                    while i < n && b[i] != 0 {
                        i += 1;
                    }
                    i += 1;
                }
                let mut magic = [0u8; 4];
                if (i as u32) < size && s.exact(body + i as u32, &mut magic) {
                    if let Some(k) = CoverKind::sniff(&magic) {
                        t.cover = Some(Cover { offset: body + i as u32, len: size - i as u32, kind: k });
                        front_cover = kind == 3;
                    }
                }
            }
            _ => {}
        }
        at = next;
    }
}

fn id3v1<S: Src>(s: &mut S, t: &mut Tags) {
    let Some(at) = s.size().checked_sub(128) else { return };
    let mut b = [0u8; 128];
    if !s.exact(at, &mut b) || &b[..3] != b"TAG" {
        return;
    }
    let field = |r: core::ops::Range<usize>| {
        let mut f = [0u8; 31];
        f[1..1 + r.len()].copy_from_slice(&b[r]);
        decode_text(&f)
    };
    for (dst, r) in [(&mut t.title, 3..33), (&mut t.artist, 33..63), (&mut t.album, 63..93)] {
        if dst.is_empty() {
            *dst = field(r);
        }
    }
}

fn wav<S: Src>(s: &mut S, t: &mut Tags) {
    let mut at = 12u32;
    for _ in 0..64 {
        let mut h = [0u8; 8];
        if !s.exact(at, &mut h) {
            break;
        }
        let len = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
        let body = at + 8;
        match &h[..4] {
            b"id3 " | b"ID3 " => id3v2(s, body, t),
            b"LIST" => {
                let mut b = [0u8; 512];
                let n = s.read_at(body, &mut b[..(len as usize).min(512)]);
                if n >= 4 && &b[..4] == b"INFO" {
                    let mut i = 4;
                    while i + 8 <= n {
                        let l = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
                        let v = &b[i + 8..(i + 8).saturating_add(l).min(n)];
                        let v = Label::from_utf8(v.split(|&c| c == 0).next().unwrap_or(&[]));
                        match &b[i..i + 4] {
                            b"INAM" => t.title = v,
                            b"IART" => t.artist = v,
                            b"IPRD" => t.album = v,
                            _ => {}
                        }
                        i += 8 + l.min(512) + (l & 1);
                    }
                }
            }
            _ => {}
        }
        match body.checked_add(len).and_then(|e| e.checked_add(len & 1)) {
            Some(n) => at = n,
            None => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn frame(id: &[u8], body: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend_from_slice(&(body.len() as u32).to_be_bytes());
        v.extend_from_slice(&[0, 0]);
        v.extend_from_slice(body);
        v
    }

    fn tag(frames: &[Vec<u8>]) -> Vec<u8> {
        let body = frames.concat();
        let n = body.len() as u32;
        let mut v = b"ID3\x03\0\0".to_vec();
        v.extend_from_slice(&[(n >> 21) as u8 & 127, (n >> 14) as u8 & 127, (n >> 7) as u8 & 127, n as u8 & 127]);
        v.extend(body);
        v
    }

    #[test]
    fn id3v23_text_in_every_encoding_and_cover() {
        let mut utf16 = std::vec![1, 0xff, 0xfe];
        utf16.extend("Обійми".encode_utf16().flat_map(u16::to_le_bytes));
        let pic = b"\0image/jpeg\0\x03\0\xff\xd8\xff\xe0rest".to_vec();
        let f = tag(&[frame(b"TIT2", &utf16), frame(b"TPE1", b"\x03Beyonc\xc3\xa9"), frame(b"TALB", b"\0\xcc\xee\xe4\xe5\xeb\xfc"), frame(b"APIC", &pic)]);
        let t = read(&mut f.as_slice());
        assert_eq!(t.title.as_str(), "Obiymi");
        assert_eq!(t.artist.as_str(), "Beyonce");
        assert_eq!(t.album.as_str(), "Model");
        let c = t.cover.unwrap();
        assert_eq!(&f[c.offset as usize..][..4], b"\xff\xd8\xff\xe0");
        assert_eq!(c.len, 8);
    }

    #[test]
    fn id3v1_fallback() {
        let mut f = std::vec![0u8; 400];
        f[272..275].copy_from_slice(b"TAG");
        f[275..280].copy_from_slice(b"Hello");
        assert_eq!(read(&mut f.as_slice()).title.as_str(), "Hello");
    }

    #[test]
    fn garbage_does_not_panic() {
        let mut x = 1u32;
        for head in [&b"ID3\x04\0\x40"[..], b"ID3\x02\0\0", b"RIFF\0\0\0\0WAVE", b"\0\0\0\x18ftypM4A "] {
            for _ in 0..3000 {
                let mut f = head.to_vec();
                for _ in 0..300 {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    f.push(if x & 3 == 0 { 0 } else { (x >> 8) as u8 });
                }
                read(&mut f.as_slice());
            }
        }
    }
}
