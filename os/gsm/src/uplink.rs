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

/// A block with coding CS-1 for a packet channel; `frame` is the DSP's number of its first frame. An `answer` goes out in any
/// case, other data only when the network calls us.
pub fn packet(frame: u32, slot: u8, answer: bool, data: &[u8; 23]) -> Entry {
    let Entry { mut words, .. } = entry(8, data);
    (words[0], words[2], words[3]) = (frame as u16, answer as u16, slot as u16);
    Entry { words, command: packet_command(1) }
}

/// The command for `n` entries of a packet channel in the ring, not more than one for each slot. Stock 0x7b8f0.
pub fn packet_command(n: u8) -> [u16; 5] {
    [4, 6, n as u16, 0, 0]
}

/// "All received" as four access bursts, of 11 bits when `long` (TS 44.060, 11.2.2; stock 0x58036).
pub fn packet_bursts(frame: u32, slot: u8, bsic: u8, long: bool) -> Entry {
    let Entry { mut words, .. } = entry(0, &if long { [1, bsic, 7, 0xfc] } else { [0, bsic, 0, 0x7f] });
    (words[0], words[2], words[3]) = (frame as u16, 1, slot as u16);
    Entry { words, command: packet_command(1) }
}

/// What the DSP does in a block of a packet channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Packet {
    Listen,
    /// Send only, as stock does without a flow down.
    Send,
    Both,
}

/// The slots of a packet channel in one frame, a bit each, bit 7 = slot 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Slots {
    pub down: u8,
    pub up: u8,
}
impl Slots {
    pub fn one(slot: u8) -> Self {
        Self { down: 0x80 >> (slot & 7), up: 0x80 >> (slot & 7) }
    }
    /// The first slot of all, and both sets counted from it (stock 0x5c8b2).
    fn placed(self) -> (u16, u16, u16) {
        let first = (self.down | self.up).leading_zeros().min(7);
        (first as u16, (self.down << first) as u16, (self.up << first) as u16)
    }
}

/// Frame record of a packet channel, for part 0-3 of a block. **All but `Listen` may switch the transmitter
/// on.** Stock 0x5dad8, 0x5c6a0, 0x5cc2e, 0x5c7ce. `frame` is the network's number; `four`: a call is for four blocks.
#[allow(clippy::too_many_arguments)]
pub fn packet_record(what: Packet, ours: u32, frame: u32, part: u8, slots: Slots, training: u8, radio: u16, gain: u8, flow: Option<bool>) -> [u16; 11] {
    let ((first, down, up), part) = (slots.placed(), part as u16 & 3);
    let mut r = [0xe, ((ours >> 16) as u16) << 9 | 0xa0 | part << 2 | part, ours as u16, 0x6000 | first << 8, (training as u16 & 7) << 8 | down, 0, 0xffff, 0xffff, 0xffff, 0xffff, 0x3ff];
    if frame % 104 == 9 {
        r[4] |= 0x8000;
    }
    // a flow up: called by the network slot by slot
    if let Some(four) = flow {
        r[5] = 0x4000 | (four as u16) << 12;
    }
    let radio = radio & 0x3ff;
    r[6] = (gain as u16) << 10 | radio;
    if what != Packet::Listen {
        r[0] = if what == Packet::Send { 0xf } else { 0x10 };
        r[3] |= up;
        r[7] = 0xfc00 | radio;
    }
    r
}

/// What the DSP works out its power on a packet channel from: the cell's settings, the received level, alpha and gamma of
/// each slot (0xff = not ours). Stock 0x63d3e.
pub fn packet_power(cell: &crate::gprs::Packet, level: u8, alpha: u8, g: &[u8; 8]) -> [[u16; 5]; 4] {
    // 2^(k/2)
    let long = |k: u8| {
        let whole = 1u32 << (k / 2).min(15);
        (if k & 1 == 1 { whole + whole * 42 / 100 } else { whole }) as u16
    };
    let g = |i: usize| (g[2 * i] as u16) << 8 | g[2 * i + 1] as u16;
    let (wait, transfer, noise) = cell.averages;
    [[0x15, long(wait), level as u16, 0, 0], [0x16, noise as u16, long(transfer), 0, 0], [0x17, alpha as u16, 0, 0, 0], [0x19, g(0), g(1), g(2), g(3)]]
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
    fn four_bursts_for_a_poll() {
        let e = packet_bursts(0x1_2345, 3, 30, false);
        assert_eq!((&e.words[..7], e.command), (&[0x2345, 0, 1, 3, 30, 0x7f, 0][..], [4, 6, 1, 0, 0]));
        assert_eq!(packet_bursts(0, 0, 30, true).words[4..6], [0x11e, 0x7fc]);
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

    /// Receiving in slots 2 to 5, sending in 3: counted from slot 2. Alone, slot 3 counts from itself.
    #[test]
    fn several_slots() {
        let both = Slots { down: 0b0011_1100, up: 0b0001_0000 };
        let r = packet_record(Packet::Both, 0, 0, 0, both, 5, 32, 7, Some(false));
        assert_eq!((r[3], r[4]), (0x6200 | 0b0100_0000, 0x500 | 0b1111_0000));
        let r = packet_record(Packet::Listen, 0, 0, 0, both, 5, 32, 7, None);
        assert_eq!((r[3], r[4]), (0x6200, 0x5f0));
        // the slot to send in may come first
        let r = packet_record(Packet::Both, 0, 0, 0, Slots { down: 0b0001_1000, up: 0b0010_0000 }, 0, 32, 7, Some(false));
        assert_eq!((r[3], r[4]), (0x6280, 0x60));
        assert_eq!(packet_record(Packet::Both, 0, 0, 0, Slots { down: 1, up: 1 }, 0, 32, 7, None)[3..5], [0x6780, 0x80]);
    }

    #[test]
    fn packet_channel() {
        let data = core::array::from_fn(|i| i as u8 + 1);
        let e = packet(0x12345, 3, true, &data);
        assert_eq!(e.words[..6], [0x2345, 8, 1, 3, 0x0102, 0x0304]);
        assert_eq!((e.words[15], e.words[16], e.command), (0x1700, 0, [4, 6, 1, 0, 0]));
        let r = packet_record(Packet::Both, 0x12345, 13, 2, Slots::one(3), 5, 32, 7, Some(true));
        assert_eq!(r, [0x10, 0x2aa, 0x2345, 0x6380, 0x580, 0x5000, 7 << 10 | 32, 0xfc20, 0xffff, 0xffff, 0x3ff]);
        let r = packet_record(Packet::Listen, 5, 9, 1, Slots::one(3), 5, 32, 7, None);
        assert_eq!(r, [0xe, 0xa5, 5, 0x6300, 0x8580, 0, 7 << 10 | 32, 0xffff, 0xffff, 0xffff, 0x3ff]);
        let cell = crate::gprs::Packet { averages: (10, 7, 2), ..Default::default() };
        assert_eq!(packet_power(&cell, 40, 6, &[0xff, 0xff, 0xff, 9, 0xff, 0xff, 0xff, 0xff]), [[0x15, 32, 40, 0, 0], [0x16, 2, 11, 0, 0], [0x17, 6, 0, 0, 0], [0x19, 0xffff, 0xff09, 0xffff, 0xffff]]);
    }
}
