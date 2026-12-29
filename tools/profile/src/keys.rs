//! The table of the keys: 40 halfwords, one for each place of the matrix, 0xffff where there is no key. The boot ROM asks the first place, so
//! the key there starts the download.

pub const PLACES: usize = 40;
const NONE: u16 = 0xffff;

/// Gives the place of the table too.
pub fn find(flash: &[u8]) -> Option<(usize, [u16; PLACES])> {
    let half = |o: usize| u16::from_le_bytes([flash[o], flash[o + 1]]);
    let mut o = 0;
    while o + PLACES * 2 + 2 <= flash.len() {
        // a table is not empty at its beginning for long, and what follows it is zero
        if half(o + PLACES * 2) == 0 && half(o) != 0 {
            let t: [u16; PLACES] = core::array::from_fn(|i| half(o + i * 2));
            let once = |k: u16| t.iter().filter(|v| **v == k).count() == 1;
            if t.iter().all(|k| *k == NONE || (1..0x40).contains(k)) && (0x30..=0x39).chain([0x23, 0x2a, 0x01]).all(once) {
                return Some((o, t));
            }
        }
        o += 2;
    }
    None
}

/// The vendor's codes. The names were checked on an E281; codes that are only in other phones have none.
pub fn name(code: u16) -> Option<&'static str> {
    Some(match code {
        0x01 => "call", 0x04 => "up", 0x05 => "down", 0x06 => "left", 0x07 => "right", 0x08 => "soft_left", 0x09 => "soft_right", 0x0d => "ok",
        0x23 => "#", 0x2a => "*",
        0x30..=0x39 => ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"][code as usize - 0x30],
        _ => return None,
    })
}
