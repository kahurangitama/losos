//! Language packs: the data of a `Kind::Language` extension, one per interface language (made by `mkapp lang`, see docs/LANGUAGES.md).
//!
//! Header (44 bytes): `SLNG`, u16 version, u16 count, code (4 bytes, zero padded), the language's own name (32 bytes, zero
//! padded). Then `count` entries sorted by hash: u32 hash of the English text, u16 offset, u16 length. Then the
//! translations (UTF-8), which the offsets count from. Little endian.

pub const LANG_MAGIC: [u8; 4] = *b"SLNG";
pub const LANG_VERSION: u16 = 1;
pub const LANG_HEADER: usize = 44;
pub const LANG_ENTRY: usize = 8;
/// Largest pack the OS loads.
pub const LANG_MAX: usize = 32 * 1024;
pub const LANG_NAME: usize = 32;

/// The key of an English text.
pub fn lang_hash(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5, |h: u32, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

fn padded(b: &[u8]) -> Option<&str> {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..n]).ok().filter(|s| !s.is_empty())
}

/// `(code, own name)` from the first `LANG_HEADER` bytes of a pack.
pub fn lang_header(d: &[u8]) -> Option<([u8; 4], &str)> {
    if d.len() < LANG_HEADER || d[..4] != LANG_MAGIC || u16::from_le_bytes([d[4], d[5]]) != LANG_VERSION {
        return None;
    }
    padded(&d[8..12])?;
    Some((d[8..12].try_into().ok()?, padded(&d[12..LANG_HEADER])?))
}

/// A complete pack whose every entry was checked.
#[derive(Clone, Copy)]
pub struct LangPack<'a> {
    entries: &'a [u8],
    text: &'a [u8],
}

impl<'a> LangPack<'a> {
    pub const EMPTY: LangPack<'static> = LangPack { entries: &[], text: &[] };

    pub fn parse(d: &'a [u8]) -> Option<Self> {
        lang_header(d)?;
        let count = u16::from_le_bytes([d[6], d[7]]) as usize;
        let at = LANG_HEADER + count * LANG_ENTRY;
        let p = LangPack { entries: d.get(LANG_HEADER..at)?, text: &d[at..] };
        let mut last = None;
        for i in 0..count {
            let hash = p.hash(i);
            if last.is_some_and(|l| l >= hash) {
                return None;
            }
            last = Some(hash);
            p.value(i)?;
        }
        Some(p)
    }

    pub fn len(&self) -> usize {
        self.entries.len() / LANG_ENTRY
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn hash(&self, i: usize) -> u32 {
        let e = &self.entries[i * LANG_ENTRY..];
        u32::from_le_bytes([e[0], e[1], e[2], e[3]])
    }

    fn value(&self, i: usize) -> Option<&'a str> {
        let e = &self.entries[i * LANG_ENTRY..];
        let (off, len) = (u16::from_le_bytes([e[4], e[5]]) as usize, u16::from_le_bytes([e[6], e[7]]) as usize);
        core::str::from_utf8(self.text.get(off..off + len)?).ok()
    }

    /// The translation of `english`.
    pub fn get(&self, english: &str) -> Option<&'a str> {
        if self.is_empty() {
            return None;
        }
        let want = lang_hash(english);
        let (mut lo, mut hi) = (0, self.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            match self.hash(mid).cmp(&want) {
                core::cmp::Ordering::Equal => return self.value(mid),
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
            }
        }
        None
    }
}
