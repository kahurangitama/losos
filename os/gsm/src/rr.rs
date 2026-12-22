//! Messages on the common channels: which are for us (GSM 04.08, 9.1.18-9.1.25 and 10.5.2).
use crate::mm::Phone;

/// A dedicated channel the network gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Channel {
    /// Type and subchannel, bits 7:3 of the description: 1 = full rate traffic, 4-7 = signalling on 4, 8-15 = on 8 subchannels.
    pub kind: u8,
    pub slot: u8,
    /// Training sequence.
    pub training: u8,
    pub hop: Hop,
    /// Timing advance in bits, 0-63.
    pub advance: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hop {
    /// ARFCN.
    Fixed(u16),
    /// Offset and sequence number; bits of the mobile allocation as sent, and their number of bytes.
    Hopping { offset: u8, sequence: u8, list: [u8; 8], bytes: u8 },
}
impl Default for Hop {
    fn default() -> Self {
        Hop::Fixed(0)
    }
}

/// Answer to our request for a channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Channel(Channel),
    /// Not now: wait this many seconds.
    Wait(u8),
}

/// How the network names the request sent as `random` in `frame`.
pub fn reference(random: u8, frame: u32) -> [u8; 3] {
    let (t1, t2, t3) = ((frame / 1326 % 32) as u8, (frame % 26) as u8, (frame % 51) as u8);
    [random, t1 << 3 | t3 >> 3, t3 << 5 | t2]
}

fn channel(d: &[u8], advance: u8, list: &[u8]) -> Option<Channel> {
    let hop = if d[1] & 0x10 == 0 {
        Hop::Fixed((d[1] as u16 & 3) << 8 | d[2] as u16)
    } else {
        let n = *list.first()? as usize;
        let mut bits = [0; 8];
        bits.get_mut(..n)?.copy_from_slice(list.get(1..1 + n)?);
        Hop::Hopping { offset: (d[1] & 15) << 2 | d[2] >> 6, sequence: d[2] & 63, list: bits, bytes: n as u8 }
    };
    Some(Channel { kind: d[0] >> 3, slot: d[0] & 7, training: d[1] >> 5, hop, advance: advance & 63 })
}

/// The answer to the request `ours` in a block, if there is one.
pub fn answer(b: &[u8; 23], ours: [u8; 3]) -> Option<Answer> {
    if b[1] != 6 {
        return None;
    }
    match b[2] {
        // a packet channel (bit 4) is no answer to a request for a signalling channel
        0x3f if b[3] & 0x10 == 0 && b[7..10] == ours => channel(&b[4..7], b[10], &b[11..]).map(Answer::Channel),
        0x39 if b[7..10] == ours => channel(&b[4..7], b[10], &b[18..]).map(Answer::Channel),
        0x39 if b[14..17] == ours => channel(&b[11..14], b[17], &b[18..]).map(Answer::Channel),
        0x3a => b[4..20].chunks(4).find(|c| c[..3] == ours).map(|c| Answer::Wait(c[3])),
        _ => None,
    }
}

/// Whether a paging block calls this phone. Whom else it calls is not looked at further.
pub fn paged(b: &[u8; 23], me: &Phone) -> bool {
    if b[1] != 6 {
        return false;
    }
    let temporary = |at: usize| me.temporary.is_some_and(|t| b[at..at + 4] == t);
    // the identity with its length at `at`; and the one behind it, if any
    let identity = |at: usize| b.get(at).and_then(|&n| b.get(at + 1..at + 1 + n as usize)).is_some_and(|i| me.is(i));
    let more = |at: usize| b.get(at) == Some(&0x17) && identity(at + 1);
    match b[2] {
        0x21 => identity(4) || more(5 + b[4] as usize),
        0x22 => temporary(4) || temporary(8) || more(12),
        0x24 => [4, 8, 12, 16].into_iter().any(temporary),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bcd::Digits;

    fn block(m: &[u8]) -> [u8; 23] {
        let mut b = [0x2b; 23];
        b[..m.len()].copy_from_slice(m);
        b
    }

    #[test]
    fn takes_only_its_own_channel() {
        // frame 1326 * 33 + 51 * 3 + 20: T1' = 1, T3 = 20, T2 = 173 % 26 = 17
        let ours = reference(0x0b, 1326 * 33 + 173);
        assert_eq!(ours, [0x0b, 1 << 3 | 2, 4 << 5 | 17]);
        let mut b = block(&[0x2d, 6, 0x3f, 0, 0x51, 0x63, 0x64, ours[0], ours[1], ours[2], 5, 0]);
        let want = Channel { kind: 10, slot: 1, training: 3, hop: Hop::Fixed(868), advance: 5 };
        assert_eq!(answer(&b, ours), Some(Answer::Channel(want)));
        assert_eq!(answer(&b, reference(0x0c, 1326 * 33 + 173)), None);
        b[3] = 0x10;
        assert_eq!(answer(&b, ours), None);
    }

    #[test]
    fn reads_hopping_second_and_refused() {
        let ours = [1, 2, 3];
        let b = block(&[0x49, 6, 0x39, 0, 0, 0, 0, 9, 9, 9, 0, 0x41, 0x75, 0x4a, 1, 2, 3, 7, 1, 0x0f]);
        let hop = Hop::Hopping { offset: 5 << 2 | 1, sequence: 10, list: [15, 0, 0, 0, 0, 0, 0, 0], bytes: 1 };
        assert_eq!(answer(&b, ours), Some(Answer::Channel(Channel { kind: 8, slot: 1, training: 3, hop, advance: 7 })));
        let b = block(&[0x4d, 6, 0x3a, 0, 9, 9, 9, 1, 1, 2, 3, 20, 9, 9, 9, 1, 9, 9, 9, 1]);
        assert_eq!(answer(&b, ours), Some(Answer::Wait(20)));
        // a list longer than the block
        let b = block(&[0x2d, 6, 0x3f, 0, 0x51, 0x73, 0x64, 1, 2, 3, 5, 200]);
        assert_eq!(answer(&b, ours), None);
    }

    #[test]
    fn hears_only_its_own_page() {
        let mut me = Phone::new(Digits::new("001010123456789").unwrap());
        let imsi = [0x15, 6, 0x21, 0, 8, 0x09, 0x10, 0x10, 0x10, 0x32, 0x54, 0x76, 0x98];
        assert!(paged(&block(&imsi), &me));
        let two = [0x31, 6, 0x21, 0, 1, 0xf0, 0x17, 5, 0xf4, 1, 2, 3, 4];
        let many = [0x4d, 6, 0x24, 0, 9, 9, 9, 9, 8, 8, 8, 8, 1, 2, 3, 4, 7, 7, 7, 7];
        assert!(!paged(&block(&two), &me) && !paged(&block(&many), &me));
        me.temporary = Some([1, 2, 3, 4]);
        assert!(paged(&block(&two), &me) && paged(&block(&many), &me));
        assert!(!paged(&block(&[0x15, 6, 0x21, 0, 1, 0xf0]), &me));
        for n in 0..=255 {
            paged(&block(&[0x15, 6, 0x21, 0, n]), &me);
        }
    }
}
