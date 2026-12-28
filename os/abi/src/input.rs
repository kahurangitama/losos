//! Text entry modules: the data of a `Kind::Input` extension, one per language (made by `mkapp input`, see docs/LANGUAGES.md).
//!
//! Header (512 bytes, little endian): `SINP`, u16 version, u16 index depth, code (4 bytes, zero padded), the language's own
//! name (32), what the keys 0-9 type in order of presses (10 x 24, UTF-8), the alphabet of the words (64 x u16 code points),
//! the key of each letter (64 x u8), u32 offset of the index, u32 offset of the words, u32 number of words (0 = no T9).
//!
//! Index: `10^depth + 1` u32 offsets into the words, by the first `depth` keys of a word, missing keys counted as 0.
//! A slot holds the words with those keys, the commonest first: u8 length, then that many positions in the alphabet. A slot
//! of fewer than `depth` keys also has the beginnings of longer words after its own words.

pub const INPUT_MAGIC: [u8; 4] = *b"SINP";
pub const INPUT_VERSION: u16 = 1;
pub const INPUT_HEADER: usize = 512;
pub const INPUT_KEY: usize = 24;
pub const INPUT_LETTERS: usize = 64;
/// Letters of the longest word.
pub const INPUT_WORD: usize = 24;
pub const INPUT_NAME: usize = 32;

const KEYS: usize = 12 + INPUT_NAME;
const LETTERS: usize = KEYS + 10 * INPUT_KEY;
const DIGITS: usize = LETTERS + 2 * INPUT_LETTERS;
const TAIL: usize = DIGITS + INPUT_LETTERS;

#[derive(Clone, Copy)]
pub struct InputHeader {
    raw: [u8; INPUT_HEADER],
}

fn padded(b: &[u8]) -> Option<&str> {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..n]).ok()
}

impl InputHeader {
    pub const EMPTY: InputHeader = InputHeader { raw: [0; INPUT_HEADER] };

    pub fn parse(raw: [u8; INPUT_HEADER]) -> Option<Self> {
        let h = InputHeader { raw };
        let ok = raw[..4] == INPUT_MAGIC
            && h.u16(4) == INPUT_VERSION
            && (1..=6).contains(&h.depth())
            && raw[8] != 0
            && padded(&raw[12..KEYS]).is_some_and(|n| !n.is_empty())
            && (0..10).all(|d| padded(h.key_bytes(d)).is_some_and(|k| !k.is_empty()))
            && raw[DIGITS..TAIL].iter().all(|&d| d < 10);
        ok.then_some(h)
    }

    /// Everything but the parts that [`InputHeader::parse`] checks; for the packer.
    pub fn build(depth: u16, code: &str, name: &str, keys: &[&str; 10], letters: &[(char, u8)], index_at: u32, words_at: u32, words: u32) -> Option<Self> {
        let mut raw = [0u8; INPUT_HEADER];
        let mut put = |at: usize, max: usize, b: &[u8]| -> Option<()> {
            (b.len() <= max).then(|| raw[at..at + b.len()].copy_from_slice(b))
        };
        put(0, 4, &INPUT_MAGIC)?;
        put(4, 2, &INPUT_VERSION.to_le_bytes())?;
        put(6, 2, &depth.to_le_bytes())?;
        put(8, 4, code.as_bytes())?;
        put(12, INPUT_NAME, name.as_bytes())?;
        for (d, k) in keys.iter().enumerate() {
            put(KEYS + d * INPUT_KEY, INPUT_KEY, k.as_bytes())?;
        }
        if letters.len() > INPUT_LETTERS {
            return None;
        }
        for (i, &(c, d)) in letters.iter().enumerate() {
            put(LETTERS + 2 * i, 2, &u16::try_from(c as u32).ok()?.to_le_bytes())?;
            put(DIGITS + i, 1, &[d])?;
        }
        for (i, v) in [index_at, words_at, words].into_iter().enumerate() {
            put(TAIL + 4 * i, 4, &v.to_le_bytes())?;
        }
        Self::parse(raw)
    }

    pub fn raw(&self) -> &[u8; INPUT_HEADER] {
        &self.raw
    }
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.raw[at], self.raw[at + 1]])
    }
    fn u32(&self, at: usize) -> u32 {
        self.u16(at) as u32 | (self.u16(at + 2) as u32) << 16
    }
    fn key_bytes(&self, d: usize) -> &[u8] {
        &self.raw[KEYS + d * INPUT_KEY..][..INPUT_KEY]
    }
    pub fn depth(&self) -> usize {
        self.u16(6) as usize
    }
    pub fn code(&self) -> [u8; 4] {
        [self.raw[8], self.raw[9], self.raw[10], self.raw[11]]
    }
    pub fn name(&self) -> &str {
        padded(&self.raw[12..KEYS]).unwrap_or("")
    }
    /// What key `d` types, in order of presses.
    pub fn key(&self, d: usize) -> &str {
        padded(self.key_bytes(d)).unwrap_or("")
    }
    pub fn letter(&self, i: u8) -> Option<char> {
        char::from_u32(self.u16(LETTERS + 2 * (i as usize % INPUT_LETTERS)) as u32).filter(|&c| c != '\0')
    }
    /// The key that letter `i` is on.
    pub fn digit(&self, i: u8) -> u8 {
        self.raw[DIGITS + i as usize % INPUT_LETTERS]
    }
    pub fn words(&self) -> u32 {
        self.u32(TAIL + 8)
    }
    /// File offset of the index entry for a word that starts with `digits`; the next entry ends the slot.
    pub fn index_entry(&self, digits: &[u8]) -> u32 {
        let slot = (0..self.depth()).fold(0u32, |s, i| s * 10 + digits.get(i).copied().unwrap_or(0) as u32);
        self.u32(TAIL).wrapping_add(4 * slot)
    }
    /// File offset of the words.
    pub fn words_at(&self) -> u32 {
        self.u32(TAIL + 4)
    }
}
