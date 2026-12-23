//! Messages on the common channels: which are for us (GSM 04.08, 9.1.18-9.1.25 and 10.5.2). And the order to go to
//! another channel (9.1.2).
use crate::channel::Channels;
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

pub(crate) fn channel(d: &[u8], advance: u8, list: &[u8]) -> Option<Channel> {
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

/// The network's order to go to another channel of the same cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Assignment {
    pub channel: Channel,
    pub power: u8,
    /// What the channel carries (GSM 04.08, 10.5.2.6): 0 = messages only, 1 = full rate speech, 0x21 = enhanced full rate.
    pub mode: u8,
    /// The cell's channels, if it names them anew, and the channels to hop through, if it lists them.
    pub cell: Option<Channels>,
    pub list: Option<Channels>,
    /// New ciphering, as in the command for it.
    pub cipher: Option<u8>,
}

/// The order in a message; the error is the cause to refuse it with (GSM 04.08, 10.5.2.31).
pub fn assignment(m: &[u8]) -> Result<Assignment, u8> {
    const INVALID: u8 = 0x60;
    let head: &[u8; 6] = m.first_chunk().ok_or(INVALID)?;
    let (mut mode, mut cell, mut list, mut cipher) = (0, None, None, None);
    let mut hop: &[u8] = &[0];
    let mut at = 6;
    while let Some(&id) = m.get(at) {
        let value = |n: usize| m.get(at + 1..at + 1 + n).ok_or(INVALID);
        at += match id {
            0x90..=0x9f => {
                cipher = Some(id & 15);
                1
            }
            0x80.. => 1,
            0x63 => {
                mode = value(1)?[0];
                2
            }
            0x62 => {
                cell = value(16)?.first_chunk().and_then(Channels::parse);
                17
            }
            // the mode or place of a second channel, which we have not
            0x66 => 2,
            0x64 | 0x1c | 0x1d => 4,
            0x1e | 0x69 => 10,
            // from a later frame on: not known here
            0x7c => return Err(1),
            _ => {
                let n = value(1)?[0] as usize;
                let v = m.get(at + 2..at + 2 + n).ok_or(INVALID)?;
                match id {
                    0x72 => hop = &m[at + 1..at + 2 + n],
                    0x05 => {
                        let mut d = [0; 16];
                        d.get_mut(..n).ok_or(10)?.copy_from_slice(v);
                        list = Some(Channels::parse(&d).ok_or(10)?);
                    }
                    _ => {}
                }
                2 + n
            }
        };
    }
    let channel = channel(&head[2..5], 0, hop).ok_or(INVALID)?;
    Ok(Assignment { channel, power: head[5] & 31, mode, cell, list, cipher })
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
    fn reads_the_order_to_another_channel() {
        let a = assignment(&[6, 0x2e, 0x0a, 0x63, 0x64, 7, 0x63, 1]).unwrap();
        assert_eq!(a.channel, Channel { kind: 1, slot: 2, training: 3, hop: Hop::Fixed(868), advance: 0 });
        assert_eq!((a.power, a.mode, a.list, a.cipher), (7, 1, None, None));
        let a = assignment(&[6, 0x2e, 0x0a, 0x70, 0x05, 7, 0x72, 1, 3, 0x63, 0x21, 0x91]).unwrap();
        assert_eq!(a.channel.hop, Hop::Hopping { offset: 0, sequence: 5, list: [3, 0, 0, 0, 0, 0, 0, 0], bytes: 1 });
        assert_eq!((a.mode, a.cipher), (0x21, Some(1)));
        let mut m = std::vec![6, 0x2e, 0x0a, 0x70, 0x05, 7, 5, 16];
        m.extend([0; 15]);
        m.push(5);
        assert!(assignment(&m).unwrap().list.unwrap().contains(3));
        assert!((0..m.len()).filter(|&n| n != 6).all(|n| assignment(&m[..n]).is_err()));
        assert_eq!(assignment(&[6, 0x2e, 0x0a, 0x63, 0x64, 7, 0x7c, 0, 0]), Err(1));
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
