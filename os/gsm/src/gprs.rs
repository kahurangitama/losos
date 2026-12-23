//! Packet data (GPRS): what a cell says about it on its broadcast channel (3GPP TS 44.018, 10.5.2.34 and 10.5.2.37b;
//! TS 44.060, 12.8, 12.10a, 12.13, 12.24).

use crate::rr::{self, Channel};

/// Reads fields of any width from the highest bit on; past the end it gives the filling 0x2b, as the standard has it.
#[derive(Clone)]
pub struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    fn next(&mut self) -> (u32, u32) {
        let shift = 7 - self.at % 8;
        let b = self.bytes.get(self.at / 8).copied().unwrap_or(0x2b);
        self.at += 1;
        ((b >> shift & 1) as u32, (0x2b >> shift & 1) as u32)
    }
    pub fn take(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| v << 1 | self.next().0)
    }
    pub fn flag(&mut self) -> bool {
        self.next().0 == 1
    }
    /// A bit of rest octets, told as a difference from the filling.
    pub fn high(&mut self) -> bool {
        let (b, filling) = self.next();
        b != filling
    }
    /// Everything read so far was really there.
    pub fn within(&self) -> bool {
        self.at <= self.bytes.len() * 8
    }
}

/// That a cell has packet data, from its System Information type 3.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Indicator {
    /// The colour of the routing area: a change means the area may be another.
    pub colour: u8,
    /// Type 13 comes on the extended broadcast channel instead of the normal one.
    pub extended: bool,
}

impl Indicator {
    pub fn from_type3(b: &[u8; 23]) -> Option<Self> {
        if b[1] & 15 != 6 || b[2] != 0x1b {
            return None;
        }
        let mut r = Bits::new(&b[19..]);
        // choice of the cell, power offset, type 2ter, early classmark, where to find it
        for width in [15, 2, 0, 0, 3] {
            if r.high() {
                r.take(width);
            }
        }
        r.high().then(|| Self { colour: r.take(3) as u8, extended: r.flag() })
    }
}

/// System Information type 13 of a cell without a packet broadcast channel of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Packet {
    pub routing_area: u8,
    /// The hopping list of packet channels: its sequence number.
    pub hopping: Option<u8>,
    /// Network mode of operation 1-3: 1 = pages for calls also come over packet data.
    pub mode: u8,
    /// How long to wait for an answer to a request on a packet channel, and how long to go on listening after the last block, ms.
    pub answer_ms: u16,
    pub linger_ms: u16,
    /// Access bursts of 11 bits instead of 8.
    pub long_access: bool,
    /// Acknowledge with an ordinary block instead of four access bursts.
    pub block_ack: bool,
    /// From how many blocks before the end on the phone counts down.
    pub countdown: u8,
    /// Power control: tenths of alpha.
    pub alpha: u8,
    /// Averaging of the level in the two states and of interference, and whether the level is that of the broadcast channel.
    pub averages: (u8, u8, u8),
    pub broadcast: bool,
}

impl Packet {
    pub fn from_type13(b: &[u8; 23]) -> Option<Self> {
        if b[1] & 15 != 6 || b[2] != 0 {
            return None;
        }
        let mut r = Bits::new(&b[3..]);
        if !r.high() {
            return None;
        }
        r.take(3 + 4);
        let mut p = Self::default();
        if r.flag() {
            r.take(2);
            p.hopping = Some(r.take(6) as u8);
            // frequency lists it refers to
            if r.flag() {
                while r.within() && r.flag() {
                    r.take(4);
                }
            }
            if !r.flag() {
                let n = r.take(6) + 1;
                r.take(n);
            } else if r.flag() {
                while r.within() && r.flag() {
                    r.take(6);
                }
            }
        }
        if r.flag() {
            // a packet broadcast channel: nobody builds these any more
            return None;
        }
        p.routing_area = r.take(8) as u8;
        r.take(1 + 3 + 2);
        p.mode = r.take(2) as u8 + 1;
        p.answer_ms = (r.take(3) as u16 + 1) * 500;
        p.linger_ms = [500, 1000, 1500, 0, 80, 120, 160, 200][r.take(3) as usize];
        r.take(3);
        p.long_access = r.flag();
        p.block_ack = r.flag();
        p.countdown = r.take(4) as u8;
        if r.flag() {
            r.take(9);
        }
        if r.flag() {
            let n = r.take(6) + 1;
            r.take(n);
        }
        p.alpha = r.take(4).min(10) as u8;
        p.averages = (r.take(5) as u8, r.take(5) as u8, 0);
        p.broadcast = !r.flag();
        p.averages.2 = r.take(4) as u8;
        (r.within() && p.mode < 4).then_some(p)
    }
}

/// The channel request for sending data in one go; any of 7 values.
pub fn request(random: u8) -> u8 {
    0x78 | random % 7
}

/// The packet channel a phone gets on the common channel of the cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Assignment {
    pub channel: Channel,
    pub flow: Flow,
    /// Power control: tenths of alpha, and gamma in steps of 2 dB.
    pub alpha: Option<u8>,
    pub gamma: u8,
    /// The first frame, as T1 mod 32, T3 and T2.
    pub start: Option<(u8, u8, u8)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flow {
    /// To send whenever the network calls `turn`: four blocks at a time with `four`, coding CS-1 to 4 (0-3), `asked` =
    /// the first control block must be answered.
    Up { flow: u8, turn: u8, four: bool, coding: u8, asked: bool },
    /// One block only, at the start given.
    Single,
    /// To receive, for the phone with this name.
    Down { name: u32, flow: u8, acknowledged: bool, asked: bool },
}

/// An immediate assignment of a packet channel. Up: for the request `ours` (see `rr::reference`); down: whoever is
/// named in it.
pub fn assignment(b: &[u8; 23], ours: Option<[u8; 3]>) -> Option<Assignment> {
    if b[1] != 6 || b[2] != 0x3f || b[3] & 0x10 == 0 {
        return None;
    }
    // hopping told through a list of the broadcast channel is not known yet
    if b[5] & 0x18 == 8 {
        return None;
    }
    let channel = rr::channel(&b[4..7], b[10], &b[11..])?;
    let mut r = Bits::new(b.get(12 + b[11] as usize..)?);
    if !(r.high() && r.high()) || r.flag() {
        return None;
    }
    let up = !r.flag();
    let some = |r: &mut Bits, width| r.flag().then(|| r.take(width));
    let start = |r: &mut Bits| r.flag().then(|| (r.take(5) as u8, r.take(6) as u8, r.take(5) as u8));
    let a = if up {
        if ours != Some([b[7], b[8], b[9]]) {
            return None;
        }
        let flow = if r.flag() {
            let (flow, asked) = (r.take(5) as u8, r.flag());
            // a fixed allocation: no network does that any more
            if r.flag() {
                return None;
            }
            let (turn, four) = (r.take(3) as u8, r.flag());
            some(&mut r, 5);
            let coding = r.take(2) as u8;
            r.take(1);
            Flow::Up { flow, turn, four, coding, asked }
        } else {
            Flow::Single
        };
        let (alpha, gamma) = (some(&mut r, 4), r.take(5) as u8);
        some(&mut r, 4);
        Assignment { channel, flow, alpha: alpha.map(|a| a as u8), gamma, start: start(&mut r) }
    } else {
        let name = r.take(32);
        // without a flow it only corrects the timing
        if !r.flag() {
            return None;
        }
        let (flow, acknowledged) = (r.take(5) as u8, !r.flag());
        let (alpha, gamma, asked) = (some(&mut r, 4), r.take(5) as u8, r.flag());
        r.take(1);
        some(&mut r, 4);
        Assignment { channel, flow: Flow::Down { name, flow, acknowledged, asked }, alpha: alpha.map(|a| a as u8), gamma, start: start(&mut r) }
    };
    r.within().then_some(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rr::Hop;

    fn assign(from: &[(u32, u32)]) -> [u8; 23] {
        let mut b = [0x2b; 23];
        // slot 6, training 4, channel 32; request 0x7a in some frame; advance 1; no hopping list
        b[..12].copy_from_slice(&[0x2d, 6, 0x3f, 0x10, 0x0e, 0x80, 32, 0x7a, 0x12, 0x34, 1, 0]);
        write(&mut b[12..], from);
        b
    }

    #[test]
    fn a_channel_to_send_is_assigned() {
        let ours = Some([0x7a, 0x12, 0x34]);
        let up = [(1, 0), (1, 0), (0, 2), (1, 1), (17, 5), (0, 1), (0, 1), (3, 3), (0, 1), (0, 1), (1, 2), (1, 1), (1, 1), (6, 4), (9, 5), (0, 1), (0, 1)];
        let a = assignment(&assign(&up), ours).unwrap();
        assert_eq!((a.channel.slot, a.channel.training, a.channel.hop, a.channel.advance), (6, 4, Hop::Fixed(32), 1));
        assert_eq!(a.flow, Flow::Up { flow: 17, turn: 3, four: false, coding: 1, asked: false });
        assert_eq!((a.alpha, a.gamma, a.start), (Some(6), 9, None));
        // for another phone; an ordinary channel; a single block with its frame
        assert_eq!(assignment(&assign(&up), Some([0x7a, 0x12, 0x35])), None);
        assert_eq!(assignment(&assign(&up), None), None);
        let mut b = assign(&up);
        b[3] = 0;
        assert_eq!(assignment(&b, ours), None);
        let one = assign(&[(1, 0), (1, 0), (0, 2), (0, 1), (0, 1), (9, 5), (0, 1), (1, 1), (4, 5), (50, 6), (25, 5)]);
        let a = assignment(&one, ours).unwrap();
        assert_eq!((a.flow, a.alpha, a.gamma, a.start), (Flow::Single, None, 9, Some((4, 50, 25))));
    }

    #[test]
    fn a_channel_to_receive_is_assigned() {
        let down = [(1, 0), (1, 0), (1, 2), (0xc123_4567, 32), (1, 1), (8, 5), (0, 1), (0, 1), (5, 5), (0, 1), (1, 1), (0, 1), (0, 1)];
        let a = assignment(&assign(&down), None).unwrap();
        assert_eq!(a.flow, Flow::Down { name: 0xc123_4567, flow: 8, acknowledged: true, asked: false });
        assert_eq!((a.alpha, a.gamma, a.start), (None, 5, None));
        assert_eq!(assignment(&assign(&[]), None), None);
    }

    /// Fields (value, width) over the filling; width 0 = one bit, L or H.
    fn write(to: &mut [u8], fields: &[(u32, u32)]) {
        let mut at = 0;
        let mut put = |v: u32| {
            let m = 0x80 >> (at % 8);
            to[at / 8] = to[at / 8] & !m | if v != 0 { m } else { 0 };
            at += 1;
        };
        let mut n = 0;
        for &(v, w) in fields {
            if w == 0 {
                put(v ^ (0x2b >> (7 - n % 8) & 1));
                n += 1;
            }
            for i in (0..w).rev() {
                put(v >> i & 1);
                n += 1;
            }
        }
    }

    fn block(kind: u8, from: usize, fields: &[(u32, u32)]) -> [u8; 23] {
        let mut b = [0x2b; 23];
        (b[1], b[2]) = (6, kind);
        write(&mut b[from..], fields);
        b
    }

    #[test]
    fn a_cell_tells_of_packet_data() {
        assert_eq!(Indicator::from_type3(&block(0x1b, 19, &[])), None);
        let b = block(0x1b, 19, &[(0, 0), (0, 0), (1, 0), (1, 0), (0, 0), (1, 0), (5, 3), (0, 1)]);
        assert_eq!(Indicator::from_type3(&b), Some(Indicator { colour: 5, extended: false }));
        let b = block(0x1b, 19, &[(1, 0), (0x1234, 15), (1, 0), (2, 2), (0, 0), (0, 0), (1, 0), (3, 3), (1, 0), (2, 3), (1, 1)]);
        assert_eq!(Indicator::from_type3(&b), Some(Indicator { colour: 2, extended: true }));
        assert_eq!(Indicator::from_type3(&block(0x1c, 19, &[(0, 0), (0, 0), (0, 0), (0, 0), (0, 0), (1, 0)])), None);
    }

    #[test]
    fn reads_type_13() {
        let options = [
            (0, 1), (0x42, 8), (0, 1), (6, 3), (0, 2), // area, priority, order
            (1, 2), (3, 3), (1, 3), (2, 3), (0, 1), (1, 1), (9, 4), (1, 1), (0x155, 9), (0, 1), // cell options
            (3, 4), (0, 5), (0, 5), (0, 1), (0, 4),
        ];
        let want = Packet { routing_area: 0x42, hopping: None, mode: 2, answer_ms: 2000, linger_ms: 1000, long_access: false, block_ack: true, countdown: 9, alpha: 3, averages: (0, 0, 0), broadcast: true };
        let plain = [&[(1, 0), (0, 3), (0, 4), (0, 1)][..], &options].concat();
        assert_eq!(Packet::from_type13(&block(0, 3, &plain)), Some(want));
        let hopping = [&[(1, 0), (0, 3), (0, 4), (1, 1), (1, 2), (17, 6), (0, 1), (0, 1), (4, 6), (0x15, 5)][..], &options].concat();
        assert_eq!(Packet::from_type13(&block(0, 3, &hopping)), Some(Packet { hopping: Some(17), ..want }));
        // nothing but filling; a packet broadcast channel; another message
        assert_eq!(Packet::from_type13(&block(0, 3, &[])), None);
        assert_eq!(Packet::from_type13(&block(0, 3, &[(1, 0), (0, 7), (0, 1), (1, 1)])), None);
        assert_eq!(Packet::from_type13(&block(0x1b, 3, &plain)), None);
    }

    #[test]
    fn survives_any_block() {
        let mut x = 1u32;
        for _ in 0..20_000 {
            let mut b: [u8; 23] = core::array::from_fn(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            });
            b[1] = 6;
            for kind in [0, 0x1b, 0x3f] {
                b[2] = kind;
                let _ = (Packet::from_type13(&b), Indicator::from_type3(&b), assignment(&b, Some([b[7], b[8], b[9]])));
            }
        }
    }
}
