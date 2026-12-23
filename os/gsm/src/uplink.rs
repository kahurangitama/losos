//! What the DSP is given to send, in its own formats (docs/GSM.md, E-035 to E-040, E-046, E-053 to E-063). Pure
//! data: the platform's DSP driver hands it over.
use crate::channel::Use;

/// Words of one entry in the ring of data to send.
pub const ENTRY: usize = 31;

/// An entry of the ring, and the command that announces it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub words: [u16; ENTRY],
    pub command: [u16; 5],
}

fn entry(kind: u16, data: &[u8]) -> Entry {
    let mut words = [0; ENTRY];
    (words[0], words[1]) = (kind, kind);
    for (w, d) in words[4..].iter_mut().zip(data.chunks(2)) {
        *w = (d[0] as u16) << 8 | d.get(1).copied().unwrap_or(0) as u16;
    }
    Entry { words, command: [4, kind, 1, 0, 0] }
}

/// A channel request for the cell with this BSIC.
pub fn request(bsic: u8, request: u8) -> Entry {
    entry(0, &[0, bsic, 0, request])
}
/// A block of messages: 1 = slow channel, 2 = signalling channel, 3 = in place of speech.
pub fn block(on: Use, data: &[u8; 23]) -> Entry {
    let kind = match on {
        Use::Slow => 1,
        Use::Main => 2,
        Use::Speech => 3,
    };
    entry(kind, data)
}

/// Frame record of an access burst. **It switches the transmitter on.** `ours` is the DSP's frame number, `radio` its
/// number of the channel, `slot` that of the cell's common channels, `power` the place (0 or 1) of a new level.
pub fn request_record(ours: u32, radio: u16, slot: u8, cell: u8, power: Option<u8>) -> [u16; 11] {
    let mut r = [0xa006, ((ours >> 16) as u16) << 9, ours as u16, (slot as u16 & 7) << 8, 0, 0, 0xffff, 0, 0xffff, 0xffff, 0];
    r[5] = power.map_or(0, |at| 0x200 | (at as u16 & 1) << 10);
    r[7] = 0xfc00 | radio & 0x3ff;
    r[10] = (cell as u16) << 10 | 0x3ff;
    r
}

/// The power level (GSM 05.05) nearest to `wanted` that a hand phone may use on a channel, when the cell allows at
/// most `cell`. A higher number is less power, but 29-31 are the strongest at 1800.
pub fn level(arfcn: u16, cell: u8, wanted: u8) -> u8 {
    let (strongest, weakest, cell) = match arfcn {
        // 30 dBm down to 0
        512..=885 => (0, 15, if cell > 28 { 0 } else { cell }),
        // 33 dBm down to 5
        _ => (5, 19, cell),
    };
    wanted.max(cell).clamp(strongest, weakest)
}

/// The network's frame number as ciphering wants it, for +0x3f0.
pub fn cipher_from(frame: u32) -> [u16; 4] {
    [(frame / 1326) as u16, (frame % 26) as u16, (frame % 51) as u16, (frame % 1326) as u16]
}

/// The two commands that switch A5/`algorithm` on with a key from the card.
pub fn cipher(algorithm: u8, key: [u8; 8]) -> [[u16; 5]; 2] {
    let k = |i: usize| u16::from_be_bytes([key[2 * i], key[2 * i + 1]]);
    [[5, 1, (algorithm as u16).saturating_sub(1), 0, 0], [0x1e, k(0), k(1), k(2), k(3)]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_as_stock_makes_it() {
        let e = request(30, 0x0b);
        assert_eq!((&e.words[..7], e.command), (&[0, 0, 0, 0, 30, 0x000b, 0][..], [4, 0, 1, 0, 0]));
        let r = request_record(0x1_2345, 480, 0, 3, Some(1));
        assert_eq!(r, [0xa006, 0x200, 0x2345, 0, 0, 0x600, 0xffff, 0xfde0, 0xffff, 0xffff, 0x0fff]);
        assert_eq!(request_record(0, 480, 0, 0, None)[5], 0);
    }

    #[test]
    fn blocks_go_high_byte_first() {
        let e = block(Use::Main, &core::array::from_fn(|i| i as u8 + 1));
        assert_eq!((e.words[0], e.words[1], e.words[4], e.words[14], e.words[15], e.words[16]), (2, 2, 0x0102, 0x1516, 0x1700, 0));
        assert_eq!(block(Use::Slow, &[0; 23]).command, [4, 1, 1, 0, 0]);
        // stock 0x57018
        assert_eq!(block(Use::Speech, &[0; 23]).command, [4, 3, 1, 0, 0]);
    }

    #[test]
    fn never_stronger_than_allowed() {
        // the cell we stay on: 1800, no limit of its own
        assert_eq!([0, 15, 40].map(|w| level(867, 0, w)), [0, 15, 15]);
        assert_eq!((level(867, 4, 0), level(867, 30, 0)), (4, 0));
        assert_eq!([(0, 0), (7, 0), (5, 19), (5, 31)].map(|(c, w)| level(40, c, w)), [5, 7, 19, 19]);
    }

    #[test]
    fn ciphering() {
        assert_eq!(cipher_from(2_700_869), [2036, 15, 11, 1133]);
        assert_eq!(cipher(1, [1, 2, 3, 4, 5, 6, 7, 8]), [[5, 1, 0, 0, 0], [0x1e, 0x102, 0x304, 0x506, 0x708]]);
        assert_eq!(cipher(3, [0; 8])[0][2], 2);
    }
}
