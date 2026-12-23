//! Channels of one phone (SDCCH or full rate TCH, each with its SACCH): which frame carries what, on which frequency,
//! and the DSP's frame records for it (docs/GSM.md, E-041, E-048 to E-050, E-080 to E-082).
use crate::rr::{Channel, Hop};

const HYPERFRAME: u32 = 0x29_7000;

/// Which of the two channels a block belongs to; the number is the DSP's kind of received block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// Level reports and the cell's orders while the phone is on the channel (SACCH).
    Slow = 3,
    /// Speech, and messages in its place (TCH/F, FACCH).
    Speech = 4,
    /// The messages (SDCCH).
    Main = 5,
}

/// First frames of the blocks in 102, by subchannel (GSM 05.02, clause 7, tables 3 and 4). Main blocks also come 51 later.
struct Plan {
    main_down: [u8; 8],
    main_up: [u8; 8],
    slow_down: [u8; 8],
    slow_up: [u8; 8],
}
const OF_4: Plan = Plan {
    main_down: [22, 26, 32, 36, 0, 0, 0, 0],
    main_up: [37, 41, 47, 0, 0, 0, 0, 0],
    slow_down: [42, 46, 93, 97, 0, 0, 0, 0],
    slow_up: [57, 61, 6, 10, 0, 0, 0, 0],
};
const OF_8: Plan = Plan {
    main_down: [0, 4, 8, 12, 16, 20, 24, 28],
    main_up: [15, 19, 23, 27, 31, 35, 39, 43],
    slow_down: [32, 36, 40, 44, 83, 87, 91, 95],
    slow_up: [47, 51, 55, 59, 98, 0, 4, 8],
};

impl Channel {
    fn plan(&self) -> Option<(&'static Plan, usize)> {
        match self.kind {
            4..=7 => Some((&OF_4, self.kind as usize - 4)),
            8..=15 => Some((&OF_8, self.kind as usize - 8)),
            _ => None,
        }
    }
    /// A full rate traffic channel.
    pub fn speech(&self) -> bool {
        self.kind == 1
    }
    /// Both directions of a traffic channel: 12 frames of speech, then one of the slow channel or none (GSM 05.02,
    /// clause 7, table 1). Stock 0x5a0ec.
    fn traffic(&self, frame: u32) -> Option<(Use, u8)> {
        let part = frame % 13 % 4;
        if frame % 13 < 12 {
            return Some((Use::Speech, part as u8));
        }
        let at = (frame % 104 + 104 - 12 - 13 * (self.slot as u32 & 7)) % 104;
        (at % 26 == 0).then_some((Use::Slow, (at / 26) as u8))
    }
    /// What the network sends to us in this frame, and which quarter of the block.
    pub fn down(&self, frame: u32) -> Option<(Use, u8)> {
        if self.speech() {
            return self.traffic(frame);
        }
        let (p, i) = self.plan()?;
        block(p.main_down[i], p.slow_down[i], frame)
    }
    /// What we send in this frame.
    pub fn up(&self, frame: u32) -> Option<(Use, u8)> {
        if self.speech() {
            return self.traffic(frame);
        }
        let (p, i) = self.plan()?;
        block(p.main_up[i], p.slow_up[i], frame)
    }
    /// The DSP's record for a frame of the network that has number `ours` there, on the frequency `radio` (its
    /// number in the DSP) with the receive gain `gain`, for the cell's entry `cell`. None = nothing for us in it.
    ///
    /// A record with something to send switches the transmitter on: `transmit` false leaves that part out.
    pub fn record(&self, frame: u32, ours: u32, radio: u16, gain: u8, cell: u8, transmit: bool) -> Option<[u16; 11]> {
        let down = self.down(frame);
        let up = self.up(frame).filter(|_| transmit);
        let mut r = [0, ((ours >> 16) as u16) << 9, ours as u16, 0, 0, 0, 0xffff, 0xffff, 0xffff, 0xffff, 0x1ff];
        r[0] = match (down, up) {
            (Some((Use::Speech, _)), Some(_)) => 4,
            (Some(_), None) => 2,
            (None, Some(_)) => 5,
            (Some(_), Some(_)) => 3,
            (None, None) => return None,
        };
        r[3] = (self.slot as u16 & 7) << 8;
        r[4] = (self.training as u16 & 7) << 8;
        // where the other side describes its silence when it does not speak. Stock 0x5dd8a
        if matches!(down, Some((Use::Speech, _))) && matches!(frame % 104, 52..=59) {
            r[4] |= 0x2000;
        }
        r[10] |= (cell as u16) << 10;
        let radio = radio & 0x3ff;
        if let Some((kind, part)) = down {
            let kind = if kind == Use::Speech { 2 } else { kind as u16 };
            r[1] |= kind << 4 | part as u16;
            // stock leaves the gain all ones here; read that way no block was good on the phone
            r[6] = (gain as u16) << 10 | radio;
        }
        if let Some((kind, part)) = up {
            r[1] |= (part as u16) << 2;
            r[3] |= match kind {
                Use::Slow => 0x1000,
                Use::Main => 0x2000,
                Use::Speech => 0x3000,
            };
            r[7] = 0xfc00 | radio;
        }
        Some(r)
    }
}

fn block(main: u8, slow: u8, frame: u32) -> Option<(Use, u8)> {
    let at = (frame % 102) as u8;
    let part = |place: u8, start: u8| place.checked_sub(start).filter(|&p| p < 4);
    part(at % 51, main).map(|p| (Use::Main, p)).or_else(|| part(at, slow).map(|p| (Use::Slow, p)))
}

/// The DSP's number of a channel (stock 0x5fdd4); None for channels of other bands and for 0, which stock passes on as 0.
pub fn dsp_number(arfcn: u16) -> Option<u16> {
    match arfcn {
        1..=124 => Some(arfcn),
        512..=885 => Some(arfcn - 387),
        975..=1023 => Some(arfcn - 476),
        128..=251 => Some(arfcn + 420),
        _ => None,
    }
}

/// A set of channels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Channels([u8; 128]);

impl Channels {
    pub fn contains(&self, arfcn: u16) -> bool {
        arfcn < 1024 && self.0[arfcn as usize / 8] & 1 << (arfcn % 8) != 0
    }
    fn add(&mut self, arfcn: u16) {
        self.0[arfcn as usize / 8] |= 1 << (arfcn % 8);
    }
    pub fn count(&self) -> usize {
        self.0.iter().map(|b| b.count_ones() as usize).sum()
    }
    /// The channels a cell uses, from a System Information type 1 block.
    pub fn from_type1(b: &[u8; 23]) -> Option<Self> {
        if b[1] != 6 || b[2] != 0x19 {
            return None;
        }
        Self::parse(b[3..19].try_into().ok()?)
    }
    /// A cell channel description (GSM 04.08, 10.5.2.1b and annex J).
    pub fn parse(d: &[u8; 16]) -> Option<Self> {
        let mut set = Channels([0; 128]);
        let bits = |at: usize, n: usize| (at..at + n).fold(0u16, |v, i| v << 1 | (d[i / 8] >> (7 - i % 8)) as u16 & 1);
        if d[0] & 0xc0 == 0 {
            // the last bit is channel 1
            (1..=124).filter(|&c| bits(128 - c as usize, 1) == 1).for_each(|c| set.add(c));
            return Some(set);
        }
        if d[0] & 0xc0 != 0x80 {
            return None;
        }
        let origin = bits(7, 10);
        let (range, start, base) = match (d[0] >> 3 & 1, d[0] >> 1 & 3) {
            (0, _) => {
                if d[0] & 4 != 0 {
                    set.add(0);
                }
                (1024, 6, 0)
            }
            (_, 0) => (512, 17, origin),
            (_, 1) => (256, 17, origin),
            (_, 2) => (128, 17, origin),
            _ => {
                set.add(origin);
                (17..128).filter(|&i| bits(i, 1) == 1).for_each(|i| set.add((origin + i as u16 - 16) % 1024));
                return Some(set);
            }
        };
        if range != 1024 {
            set.add(origin);
        }
        // a binary tree of differences: node k refers to a node above it, down to node 1
        let mut w = [0i32; 29];
        let mut at = start;
        for k in 1..w.len() {
            let width = (range as u32).ilog2() - k.ilog2();
            if at + width as usize > 128 {
                break;
            }
            w[k] = bits(at, width as usize) as i32;
            at += width as usize;
            if w[k] == 0 {
                break;
            }
            let (mut i, mut n) = (k, w[k]);
            while i > 1 {
                let j = 1 << i.ilog2();
                let half = range / j as i32;
                if 2 * i < 3 * j {
                    i -= j / 2;
                    n += w[i] - half;
                } else {
                    i -= j;
                    n += w[i];
                }
                n = (n - 1).rem_euclid(2 * half - 1) + 1;
            }
            set.add((base + n as u16) % 1024);
        }
        Some(set)
    }
}

/// The frequencies a hopping channel goes through, in order; at most 64.
#[derive(Clone, Copy, Debug)]
pub struct Sequence {
    channels: [u16; 64],
    count: usize,
}

impl Sequence {
    /// None when the network's list names nothing in the cell's channels (GSM 04.08, 10.5.2.21).
    pub fn new(hop: &Hop, cell: &Channels) -> Option<Self> {
        let mut s = Sequence { channels: [0; 64], count: 0 };
        match *hop {
            Hop::Fixed(c) => (s.channels[0], s.count) = (c, 1),
            Hop::Hopping { list, bytes, .. } => {
                // in rising order, channel 0 last; the last bit of the list is the first of them
                let used = (1..1024).chain([0]).filter(|&c| cell.contains(c)).take(bytes as usize * 8);
                for (i, c) in used.enumerate() {
                    if list[bytes as usize - 1 - i / 8] & 1 << (i % 8) != 0 {
                        s.channels[s.count] = c;
                        s.count += 1;
                    }
                }
            }
        }
        (s.count > 0).then_some(s)
    }
    /// Through all channels of a list, or None if they are too many (GSM 04.08, 10.5.2.13).
    pub fn through(list: &Channels) -> Option<Self> {
        let mut s = Sequence { channels: [0; 64], count: 0 };
        for c in (1..1024).chain([0]).filter(|&c| list.contains(c)) {
            *s.channels.get_mut(s.count)? = c;
            s.count += 1;
        }
        (s.count > 0).then_some(s)
    }
    pub fn count(&self) -> usize {
        self.count
    }
    /// ARFCN in a frame of the network (GSM 05.02, 6.2.3).
    pub fn channel(&self, hop: &Hop, frame: u32) -> u16 {
        let Hop::Hopping { offset, sequence, .. } = *hop else { return self.channels[0] };
        let (n, frame) = (self.count, frame % HYPERFRAME);
        let s = if sequence == 0 {
            frame as usize % n
        } else {
            let (t1, t2, t3) = (frame / 1326 % 64, frame % 26, frame as usize % 51);
            let m = t2 as usize + RANDOM[(sequence as u32 ^ t1) as usize + t3] as usize;
            let mask = (2 << n.ilog2()) - 1;
            if m & mask < n { m & mask } else { ((m & mask) + (t3 & mask)) % n }
        };
        self.channels[(s + offset as usize) % n]
    }
}

/// RNTABLE of GSM 05.02; the same bytes as stock's at 0x9bc18.
#[rustfmt::skip]
const RANDOM: [u8; 114] = [
    48, 98, 63, 1, 36, 95, 78, 102, 94, 73, 0, 64, 25, 81, 76, 59, 124, 23, 104, 100,
    101, 47, 118, 85, 18, 56, 96, 86, 54, 2, 80, 34, 127, 13, 6, 89, 57, 103, 12, 74,
    55, 111, 75, 38, 109, 71, 112, 29, 11, 88, 87, 19, 3, 68, 110, 26, 33, 31, 8, 45,
    82, 58, 40, 107, 32, 5, 106, 92, 62, 67, 77, 108, 122, 37, 60, 66, 121, 42, 51, 126,
    117, 114, 4, 90, 43, 52, 53, 113, 120, 72, 16, 49, 7, 79, 119, 61, 22, 84, 9, 97,
    91, 15, 21, 24, 46, 39, 93, 105, 65, 70, 125, 99, 17, 123,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn at(kind: u8) -> Channel {
        Channel { kind, slot: 3, training: 5, ..Default::default() }
    }

    #[test]
    fn subchannels_share_the_frames_without_meeting() {
        for (kinds, down_used, up_used) in [(4..8, 48, 48), (8..16, 96, 96)] {
            for (dir, used) in [(Channel::down as fn(&Channel, u32) -> _, down_used), (Channel::up, up_used)] {
                let mut n = 0;
                for f in 0..102 {
                    let users = kinds.clone().filter(|&k| dir(&at(k), f).is_some()).count();
                    assert!(users <= 1, "frame {f}");
                    n += users;
                }
                assert_eq!(n, used);
            }
        }
        assert_eq!(at(2).down(0), None);
    }

    #[test]
    fn records_only_transmit_when_told_to() {
        let c = at(13);
        let mut kinds = [0; 6];
        for f in 0..102 {
            if let Some(r) = c.record(f, 0x1_0002, 480, 30, 7, false) {
                assert_eq!((r[0], r[3], r[7]), (2, 0x300, 0xffff));
            }
            if let Some(r) = c.record(f, 0x1_0002, 480, 30, 7, true) {
                kinds[r[0] as usize] += 1;
                assert_eq!((r[1] >> 9, r[2], r[4], r[10]), (1, 2, 0x500, 7 << 10 | 0x1ff));
            }
        }
        // main blocks twice and one slow block each way; 3 frames of the slow block down meet the main one up
        assert_eq!(kinds, [0, 0, 9, 3, 0, 9]);
        // frame 87: second quarter of what we send, first of what we get
        let r = c.record(87, 0, 480, 30, 0, true).unwrap();
        assert_eq!((r[0], r[1], r[3], r[6], r[7]), (3, 0x34, 0x2300, 0x79e0, 0xfde0));
    }

    #[test]
    fn a_traffic_channel_as_stock_runs_it() {
        for slot in 0..8 {
            let c = Channel { kind: 1, slot, training: 5, ..Default::default() };
            let n = |on| (0..104).filter(|&f| c.up(f).is_some_and(|u| u.0 == on)).count();
            assert_eq!((n(Use::Speech), n(Use::Slow)), (96, 4));
            for part in 0..4 {
                assert_eq!(c.down((slot as u32 * 13 + 12 + 26 * part) % 104), Some((Use::Slow, part as u8)));
            }
        }
        let c = Channel { kind: 1, slot: 2, training: 5, ..Default::default() };
        let r = c.record(6, 0x1_0002, 480, 30, 0, true).unwrap();
        assert_eq!(r, [4, 0x200 | 2 << 4 | 2 << 2 | 2, 2, 0x3200, 0x500, 0, 0x79e0, 0xfde0, 0xffff, 0xffff, 0x1ff]);
        let r = c.record(38 + 26, 0, 480, 30, 0, true).unwrap();
        assert_eq!((r[0], r[1], r[3]), (3, 3 << 4 | 1 << 2 | 1, 0x1200));
        assert_eq!(c.record(25, 0, 480, 30, 0, true), None);
        let silence = |f| c.record(f, 0, 480, 30, 0, true).unwrap()[4] == 0x2500;
        assert!((52..60).all(silence) && !silence(50) && !silence(60));
    }

    /// Writes a description the way annex J of GSM 04.08 reads it: the nodes in order.
    fn coded(head: u8, origin: Option<u16>, range: u32, w: &[u16]) -> [u8; 16] {
        let mut d = [0u8; 16];
        let mut at = if origin.is_some() { 7 } else { 6 };
        d[0] = head;
        let mut put = |v: u16, n: u32| {
            for i in (0..n).rev() {
                d[at / 8] |= ((v >> i & 1) as u8) << (7 - at % 8);
                at += 1;
            }
        };
        if let Some(o) = origin {
            put(o, 10);
        }
        w.iter().enumerate().for_each(|(i, &v)| put(v, range.ilog2() - (i as u32 + 1).ilog2()));
        d
    }

    fn members(c: &Channels) -> std::vec::Vec<u16> {
        (0..1024).filter(|&i| c.contains(i)).collect()
    }

    #[test]
    fn lists_of_channels() {
        let mut d = [0; 16];
        (d[15], d[1]) = (0x81, 8);
        assert_eq!(members(&Channels::parse(&d).unwrap()), [1, 8, 116]);
        // variable bit map: 512, then 513 and 515
        let mut d = coded(0x8e, Some(512), 2, &[]);
        d[2] |= 0x50;
        assert_eq!(members(&Channels::parse(&d).unwrap()), [512, 513, 515]);
        // 1024 range with channel 0: 600; 600 - 512 + 444 = 532; 600 + 100 = 700
        let d = coded(0x84, None, 1024, &[600, 444, 100]);
        let c = Channels::parse(&d).unwrap();
        assert_eq!(members(&c), [0, 532, 600, 700]);
        // 512 range: 860 + 7 = 867; node 2: 7 - 256 + 255 = 6; node 3: 27;
        // node 4: 255 - 128 + 100 = 227, 7 - 256 + 227 + 511 = 489, 860 + 489 - 1024 = 325
        let d = coded(0x88, Some(860), 512, &[7, 255, 20, 100]);
        let c = Channels::parse(&d).unwrap();
        assert_eq!(members(&c), [325, 860, 866, 867, 887]);
        assert_eq!(Channels::parse(&[0xc0; 16]), None);
    }

    #[test]
    fn hopping_visits_the_given_channels() {
        let mut d = [0; 16];
        d[15] = 0xff;
        let cell = Channels::parse(&d).unwrap();
        let hop = |sequence, offset| Hop::Hopping { offset, sequence, list: [0b1010_1010, 0, 0, 0, 0, 0, 0, 0], bytes: 1 };
        let s = Sequence::new(&hop(0, 1), &cell).unwrap();
        assert_eq!([0, 1, 2, 3].map(|f| s.channel(&hop(0, 1), f)), [4, 6, 8, 2]);
        // frame 0, sequence 1: entry 1 = 98, 98 mod 8 = 2
        assert_eq!(s.channel(&hop(1, 0), 0), 6);
        // frame 3: entry 4 = 36, + 3 = 39, mod 8 = 7, too large: (7 + 3) mod 4 = 2
        assert_eq!(s.channel(&hop(1, 0), 3), 6);
        for sequence in 1..64 {
            let mut seen = [0u32; 4];
            (0..HYPERFRAME).step_by(997).for_each(|f| seen[s.channel(&hop(sequence, 0), f) as usize / 2 - 1] += 1);
            // two phones with different offsets never meet
            assert!((0..5000).all(|f| s.channel(&hop(sequence, 0), f) != s.channel(&hop(sequence, 1), f)));
            assert!(seen.iter().all(|&n| n > 500), "{seen:?}");
        }
        let none = Hop::Hopping { offset: 0, sequence: 0, list: [0; 8], bytes: 1 };
        assert!(Sequence::new(&none, &cell).is_none());
        assert_eq!(Sequence::new(&Hop::Fixed(867), &cell).unwrap().channel(&Hop::Fixed(867), 9), 867);
    }

    #[test]
    fn channel_numbers_of_the_dsp() {
        assert_eq!([1, 124, 512, 867, 885, 975, 1023, 128, 251].map(|c| dsp_number(c).unwrap()), [1, 124, 125, 480, 498, 499, 547, 548, 671]);
        assert_eq!(dsp_number(300), None);
    }
}
