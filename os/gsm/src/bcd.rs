//! Swapped-nibble digits, as SIM files and SMS addresses store them.

/// Up to 20 digits (an ICCID; phone numbers have at most 20 in an SMS address).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Digits {
    buf: [u8; 20],
    len: u8,
}

impl Digits {
    /// Accepts `0-9 * #`; anything else, or more than 20 digits, is refused.
    pub fn new(s: &str) -> Option<Self> {
        let mut d = Self::default();
        for b in s.bytes() {
            if !matches!(b, b'0'..=b'9' | b'*' | b'#') || !d.push(b) {
                return None;
            }
        }
        Some(d)
    }
    fn push(&mut self, ascii: u8) -> bool {
        let i = self.len as usize;
        if i == self.buf.len() {
            return false;
        }
        self.buf[i] = ascii;
        self.len += 1;
        true
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }
    pub fn len(&self) -> usize {
        self.len as usize
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// Low nibble first, until a filler (0xf) or the end.
    pub fn unpack(bytes: &[u8]) -> Self {
        Self::unpack_from(bytes, 0)
    }
    /// Like `unpack`, skipping the first `skip` nibbles.
    pub fn unpack_from(bytes: &[u8], skip: usize) -> Self {
        let mut d = Self::default();
        for i in skip..bytes.len() * 2 {
            let n = if i % 2 == 0 { bytes[i / 2] & 15 } else { bytes[i / 2] >> 4 };
            if n == 15 || !d.push(b"0123456789*#abc"[n as usize]) {
                break;
            }
        }
        d
    }
    /// Pack into `out`, padding an odd count with 0xf. Returns the bytes used, or `None` if `out` is too short.
    pub fn pack(&self, out: &mut [u8]) -> Option<usize> {
        let n = self.len().div_ceil(2);
        let out = out.get_mut(..n)?;
        out.fill(0xff);
        for (i, &c) in self.buf[..self.len()].iter().enumerate() {
            let v = match c {
                b'0'..=b'9' => c - b'0',
                b'*' => 10,
                b'#' => 11,
                _ => c - b'a' + 12,
            };
            let b = &mut out[i / 2];
            *b = if i % 2 == 0 { *b & 0xf0 | v } else { *b & 0x0f | v << 4 };
        }
        Some(n)
    }
}
