//! GSM 7-bit default alphabet (GSM 03.38) with its extension table.

const BASE: [char; 128] = [
    '@', '£', '$', '¥', 'è', 'é', 'ù', 'ì', 'ò', 'Ç', '\n', 'Ø', 'ø', '\r', 'Å', 'å', 'Δ', '_', 'Φ', 'Γ', 'Λ', 'Ω', 'Π', 'Ψ', 'Σ', 'Θ', 'Ξ', '\u{1b}', 'Æ', 'æ',
    'ß', 'É', ' ', '!', '"', '#', '¤', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<',
    '=', '>', '?', '¡', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', 'Ä',
    'Ö', 'Ñ', 'Ü', '§', '¿', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z',
    'ä', 'ö', 'ñ', 'ü', 'à',
];
const EXTENDED: [(u8, char); 10] =
    [(0x0a, '\u{c}'), (0x14, '^'), (0x28, '{'), (0x29, '}'), (0x2f, '\\'), (0x3c, '['), (0x3d, '~'), (0x3e, ']'), (0x40, '|'), (0x65, '€')];
pub const ESCAPE: u8 = 0x1b;

/// The one or two septets of `c`, or `None` if the alphabet lacks it.
pub fn encode(c: char) -> Option<([u8; 2], usize)> {
    if c == '\u{1b}' {
        return None;
    }
    if let Some(i) = BASE.iter().position(|&b| b == c) {
        return Some(([i as u8, 0], 1));
    }
    EXTENDED.iter().find(|e| e.1 == c).map(|e| ([ESCAPE, e.0], 2))
}

/// Decode unpacked septets.
pub fn decode(septets: &[u8], out: &mut dyn FnMut(char)) {
    let mut d = Decoder::default();
    for &s in septets {
        d.push(s, out);
    }
}

#[derive(Default)]
pub struct Decoder {
    escaped: bool,
}

impl Decoder {
    pub fn push(&mut self, septet: u8, out: &mut dyn FnMut(char)) {
        let s = septet & 0x7f;
        if core::mem::take(&mut self.escaped) {
            // an unknown extension shows as the plain character (03.38 §6.2.1.1)
            out(EXTENDED.iter().find(|e| e.0 == s).map_or(BASE[s as usize], |e| e.1));
        } else if s == ESCAPE {
            self.escaped = true;
        } else {
            out(BASE[s as usize]);
        }
    }
}

/// Septet `i` of a packed string.
pub fn get(packed: &[u8], i: usize) -> Option<u8> {
    let (at, shift) = (i * 7 / 8, i * 7 % 8);
    let lo = *packed.get(at)? as u16;
    let hi = if shift > 1 { *packed.get(at + 1)? as u16 } else { 0 };
    Some(((lo | hi << 8) >> shift) as u8 & 0x7f)
}

/// Store septet `i`; the target bits must be zero.
pub fn put(packed: &mut [u8], i: usize, septet: u8) {
    let (at, shift) = (i * 7 / 8, i * 7 % 8);
    let v = ((septet & 0x7f) as u16) << shift;
    packed[at] |= v as u8;
    if shift > 1 {
        packed[at + 1] |= (v >> 8) as u8;
    }
}
