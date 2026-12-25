//! Firmware keypad table: which matrix position produces which key code.
//!
//! Every stock image has its own table (u16 per position, index = col * rows + row, 0xffff = unused).
//! It is found through the tiny getter that returns its size and address:
//!   movs r1,#n; str r1,[r0]; ldr r0,[pc,#0]; bx lr; .word table
//! Images without that getter (e.g. our own OS) get the E281 layout.

/// Position as the keypad controller reports it: col | row << 4.
pub type Pos = u8;

pub const CALL: u16 = 0x01;
pub const UP: u16 = 0x04;
pub const DOWN: u16 = 0x05;
pub const LEFT: u16 = 0x06;
pub const RIGHT: u16 = 0x07;
pub const SOFT_L: u16 = 0x08;
pub const SOFT_R: u16 = 0x09;
pub const OK: u16 = 0x0d;
/// E281 side keys.
pub const EXT_A: u16 = 0x2f;
pub const EXT_B: u16 = 0x1d;

const COLS: usize = 8;
const UNUSED: u16 = 0xffff;
const DIGITS: &[u8; 12] = b"0123456789*#";
const NAMES: &[(&str, u16)] = &[
    ("CALL", CALL), ("UP", UP), ("DOWN", DOWN), ("LEFT", LEFT), ("RIGHT", RIGHT),
    ("SOFT_L", SOFT_L), ("SOFT_R", SOFT_R), ("OK", OK), ("EXT_A", EXT_A), ("EXT_B", EXT_B),
    ("STAR", b'*' as u16), ("HASH", b'#' as u16),
    ("K0", b'0' as u16), ("K1", b'1' as u16), ("K2", b'2' as u16), ("K3", b'3' as u16), ("K4", b'4' as u16),
    ("K5", b'5' as u16), ("K6", b'6' as u16), ("K7", b'7' as u16), ("K8", b'8' as u16), ("K9", b'9' as u16),
];

pub struct Keymap {
    /// (key code, position) of every used entry.
    keys: Vec<(u16, Pos)>,
    pub source: String,
}

impl Keymap {
    pub fn load(flash: &[u8]) -> Self {
        let found = find_tables(flash);
        if let Some(&(addr, n)) = found.first() {
            if found.len() > 1 {
                eprintln!("keymap: {} different tables found, using the first: {:x?}", found.len(), found);
            }
            let table = read_table(flash, addr, n).unwrap();
            return Self::new(&table, format!("firmware table at {addr:#x}, {COLS}x{}", n / COLS));
        }
        Self::e281()
    }

    fn e281() -> Self {
        const X: u16 = UNUSED;
        let d = |c: u8| c as u16;
        let t = [
            CALL, d(b'1'), d(b'4'), d(b'7'), d(b'*'),
            LEFT, SOFT_L, UP, OK, RIGHT,
            SOFT_R, d(b'3'), d(b'6'), d(b'9'), d(b'#'),
            DOWN, d(b'2'), d(b'5'), d(b'8'), d(b'0'),
            X, X, X, X, X,
            X, X, X, X, X,
            EXT_A, EXT_B, X, X, X,
            X, X, X, X, X,
        ];
        Self::new(&t, "no table found, using the E281 layout".into())
    }

    fn new(table: &[u16], source: String) -> Self {
        let rows = table.len() / COLS;
        let keys = table.iter().enumerate().filter(|e| *e.1 != UNUSED)
            .map(|(i, &c)| (c, (i / rows) as Pos | ((i % rows) as Pos) << 4)).collect();
        Keymap { keys, source }
    }

    /// Where the firmware expects this key; None if the phone doesn't have it.
    pub fn pos(&self, code: u16) -> Option<Pos> {
        self.keys.iter().find(|k| k.0 == code).map(|k| k.1)
    }

    /// Key for `KEYS=`: a name (OK, K5, SOFT_L), a hex key code (0x2f), or a decimal E281 index (col*5+row).
    pub fn parse(&self, s: &str) -> Result<Pos, String> {
        let code = if let Some(h) = s.strip_prefix("0x") {
            u16::from_str_radix(h, 16).map_err(|_| format!("bad key code {s}"))?
        } else if let Ok(i) = s.parse::<u8>() {
            return if i < 40 { Ok(i / 5 | (i % 5) << 4) } else { Err(format!("key index {i} is out of range (0-39)")) };
        } else {
            NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(s)).ok_or_else(|| format!("unknown key {s}"))?.1
        };
        self.pos(code).ok_or_else(|| format!("this firmware has no key {s}; it has: {}", self.describe()))
    }

    pub fn describe(&self) -> String {
        self.keys.iter().map(|&(c, p)| {
            let name = NAMES.iter().find(|n| n.1 == c).map_or(format!("{c:#x}"), |n| n.0.to_string());
            format!("{name}=c{}r{}", p & 15, p >> 4)
        }).collect::<Vec<_>>().join(" ")
    }
}

fn read_table(flash: &[u8], addr: usize, n: usize) -> Option<Vec<u16>> {
    let b = flash.get(addr..addr.checked_add(n * 2)?)?;
    Some(b.chunks_exact(2).map(|w| u16::from_le_bytes([w[0], w[1]])).collect())
}

/// Every distinct (address, entry count) returned by a matching getter and holding each digit, * and # once.
fn find_tables(flash: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for at in (0..flash.len().saturating_sub(11)).step_by(2) {
        let w = &flash[at..at + 12];
        if w[1..8] != [0x21, 0x01, 0x60, 0x00, 0x48, 0x70, 0x47] { continue; }
        let n = w[0] as usize;
        if n % COLS != 0 || !(16..=64).contains(&n) { continue; }
        let addr = u32::from_le_bytes(w[8..12].try_into().unwrap()) as usize;
        let Some(t) = read_table(flash, addr, n) else { continue };
        let ok = DIGITS.iter().all(|&d| t.iter().filter(|&&c| c == d as u16).count() == 1);
        if ok && !out.contains(&(addr, n)) { out.push((addr, n)); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flash with a getter at 0x10 and an 8x8 table at 0x40: digits from col 0 row 0 on, OK at col 2 row 0.
    fn image(n: u8, ok_at: usize) -> Vec<u8> {
        let mut f = vec![0u8; 0x100];
        f[0x10..0x18].copy_from_slice(&[n, 0x21, 0x01, 0x60, 0x00, 0x48, 0x70, 0x47]);
        f[0x18..0x1c].copy_from_slice(&0x40u32.to_le_bytes());
        f[0x40..0xc0].fill(0xff);
        for (i, &d) in DIGITS.iter().enumerate() { f[0x40 + i * 2..][..2].copy_from_slice(&(d as u16).to_le_bytes()); }
        f[0x40 + ok_at * 2..][..2].copy_from_slice(&OK.to_le_bytes());
        f
    }

    #[test]
    fn finds_table_and_uses_its_row_count() {
        let k = Keymap::load(&image(64, 16));
        assert_eq!(k.pos(OK), Some(0x02));
        assert_eq!(k.pos(b'9' as u16), Some(0x11));
        assert_eq!(k.pos(CALL), None);
        assert_eq!(k.parse("ok"), Ok(0x02));
        assert!(k.parse("CALL").is_err());
    }

    #[test]
    fn rejects_bad_tables_and_falls_back_to_e281() {
        let mut missing_digit = image(64, 16);
        missing_digit[0x40] = 0xff;
        let mut outside = image(64, 16);
        outside[0x1a] = 0xff;
        for f in [vec![], vec![0; 11], missing_digit, outside, image(60, 16)] {
            assert!(Keymap::load(&f).source.contains("E281"));
        }
    }

    #[test]
    fn decimal_keys_keep_their_old_e281_meaning() {
        let k = Keymap::e281();
        for (i, name) in [("8", "OK"), ("0", "CALL"), ("17", "K5"), ("30", "EXT_A"), ("31", "0x1d"), ("14", "HASH")] {
            assert_eq!(k.parse(i), k.parse(name), "{i} {name}");
        }
        assert!(k.parse("40").is_err() && k.parse("nope").is_err());
    }
}
