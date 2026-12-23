//! Opening a way for user data in the packet network (3GPP TS 24.008, 6.1.3 and 9.5), and cutting IP packets for it (SNDCP,
//! TS 44.065, unacknowledged, without compression).
use crate::gmm::{Message, field};

const SESSION: u8 = 10;
/// Our number for the way (NSAPI), and its transaction.
pub const WAY: u8 = 5;
const TRANSACTION: u8 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Nothing,
    Open { address: [u8; 4], names: [[u8; 4]; 2] },
    /// Cause (TS 24.008, 10.5.6.6).
    Refused(u8),
    Closed(u8),
}

/// Ask for an IPv4 address behind the access point `name`, with the servers for names.
pub fn open(name: &str) -> Option<Message> {
    let mut labels = [0; 64];
    let n = name.len() + 1;
    if name.is_empty() || n > labels.len() || name.split('.').any(|l| l.is_empty() || l.len() > 63) {
        return None;
    }
    let mut at = 0;
    for l in name.split('.') {
        labels[at] = l.len() as u8;
        labels[at + 1..][..l.len()].copy_from_slice(l.as_bytes());
        at += l.len() + 1;
    }
    // quality as subscribed; IPCP asks for the two servers
    const SERVERS: [u8; 22] = [0x27, 20, 0x80, 0x80, 0x21, 16, 1, 0, 0, 16, 0x81, 6, 0, 0, 0, 0, 0x83, 6, 0, 0, 0, 0];
    Some(Message::new(&[&[TRANSACTION << 4 | SESSION, 0x41, WAY, crate::llc::DATA, 3, 0, 0, 0, 2, 1, 0x21, 0x28, n as u8], &labels[..n], &SERVERS]))
}

pub fn close() -> Message {
    // regular deactivation
    Message::new(&[&[TRANSACTION << 4 | SESSION, 0x46, 36]])
}

/// The servers for names out of the IPCP answer in the configuration field.
fn servers(options: &[u8]) -> [[u8; 4]; 2] {
    let mut found = [[0; 4]; 2];
    let mut b = options.get(1..).unwrap_or(&[]);
    while let [p, q, n, rest @ ..] = b {
        let Some(v) = rest.get(..*n as usize) else { break };
        // acknowledged or with the right values
        if [*p, *q] == [0x80, 0x21] && matches!(v.first(), Some(2 | 3)) {
            let mut o = v.get(4..).unwrap_or(&[]);
            while let [tag, n, ..] = *o {
                let Some(v) = o.get(2..(n as usize).max(2)) else { break };
                match (tag, <[u8; 4]>::try_from(v)) {
                    (0x81, Ok(a)) => found[0] = a,
                    (0x83, Ok(a)) => found[1] = a,
                    _ => {}
                }
                o = &o[n.max(2) as usize..];
            }
        }
        // some networks give them outside of IPCP
        if let ([0, 0x0d], Ok(a)) = ([*p, *q], <[u8; 4]>::try_from(v)) {
            let free = (found[0] != [0; 4]) as usize;
            found[free] = a;
        }
        b = &rest[*n as usize..];
    }
    found
}

pub fn receive(m: &[u8]) -> (Option<Message>, Event) {
    handle(m).unwrap_or((None, Event::Nothing))
}
fn handle(m: &[u8]) -> Option<(Option<Message>, Event)> {
    let first = *m.first()?;
    if first & 15 != SESSION {
        return None;
    }
    // for the way we opened
    let ours = first >> 4 == 8 | TRANSACTION;
    let reply = |kind| Some(Message::new(&[&[first ^ 0x80, kind]]));
    Some(match *m.get(1)? {
        0x42 if ours => {
            let rest = m.get(5 + *m.get(3)? as usize..)?;
            const FIXED: [(u8, usize); 0] = [];
            // organisation 1, IPv4
            let address = field(rest, 0x2b, &FIXED).filter(|a| a.len() == 6 && a[..2] == [1, 0x21])?;
            let names = field(rest, 0x27, &FIXED).map_or([[0; 4]; 2], servers);
            (None, Event::Open { address: address[2..].try_into().ok()?, names })
        }
        0x43 if ours => (None, Event::Refused(*m.get(2)?)),
        0x46 => (reply(0x47), if ours { Event::Closed(*m.get(2)?) } else { Event::Nothing }),
        0x47 if ours => (None, Event::Closed(36)),
        // another quality: taken as it comes
        0x48 => (reply(0x49), Event::Nothing),
        // the network wants to open one: not supported
        0x44 => (Some(Message::new(&[&[first ^ 0x80, 0x45, 40]])), Event::Nothing),
        _ => (None, Event::Nothing),
    })
}

/// The longest IP packet, and the most of it one frame carries (N201-U is 500 by default).
pub const PACKET: usize = 1500;
const FRAME: usize = 500;

/// Part `n` of an IP packet as the data of an LLC frame; its length, 0 = there is no such part.
pub fn cut(packet: &[u8], number: u16, n: u8, out: &mut [u8; FRAME]) -> usize {
    let head = if n == 0 { 4 } else { 3 };
    // the first carries a byte less
    let from = if n == 0 { 0 } else { n as usize * (FRAME - 3) - 1 };
    if from >= packet.len() || n > 15 {
        return 0;
    }
    let len = (packet.len() - from).min(FRAME - head);
    let more = from + len < packet.len();
    let first = (n == 0) as u8;
    out[0] = first << 6 | 1 << 5 | (more as u8) << 4 | WAY;
    out[1] = 0;
    out[head - 2] = n << 4 | (number >> 8) as u8 & 15;
    out[head - 1] = number as u8;
    out[head..head + len].copy_from_slice(&packet[from..from + len]);
    head + len
}

/// Puts IP packets together; parts come in order or the packet is lost.
pub struct Joiner {
    packet: [u8; PACKET],
    len: usize,
    number: u16,
    /// The part to come, `None` = waiting for a new packet.
    next: Option<u8>,
}

impl Joiner {
    pub const fn new() -> Self {
        Self { packet: [0; PACKET], len: 0, number: 0, next: None }
    }
    /// The data of an LLC frame; a packet when it is complete.
    pub fn take(&mut self, b: &[u8]) -> Option<&[u8]> {
        let head = *b.first()?;
        // unacknowledged data for our way
        if head & 0x2f != 0x20 | WAY {
            return None;
        }
        let first = head & 0x40 != 0;
        let from = if first { 4 } else { 3 };
        let data = b.get(from..)?;
        // compressed, which was never agreed
        if first && b[1] != 0 {
            self.next = None;
            return None;
        }
        let (part, number) = (b[from - 2] >> 4, (b[from - 2] as u16 & 15) << 8 | b[from - 1] as u16);
        if first {
            (self.len, self.number) = (0, number);
        } else if self.next != Some(part) || number != self.number {
            self.next = None;
            return None;
        }
        let Some(to) = self.packet.get_mut(self.len..self.len + data.len()) else {
            self.next = None;
            return None;
        };
        to.copy_from_slice(data);
        self.len += data.len();
        let more = head & 0x10 != 0;
        self.next = more.then_some(part + 1);
        (!more).then_some(&self.packet[..self.len])
    }
}
impl Default for Joiner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn opens_a_way() {
        let m = open("internet").unwrap();
        let b = m.bytes();
        assert_eq!(b[..13], [0x0a, 0x41, 5, 3, 3, 0, 0, 0, 2, 1, 0x21, 0x28, 9]);
        assert_eq!(&b[13..22], b"\x08internet");
        assert_eq!(b[23] as usize, b.len() - 24);
        assert_eq!(&open("a.bc").unwrap().bytes()[12..18], b"\x05\x01a\x02bc");
        assert!(open("").is_none() && open("a..b").is_none() && open(&"x".repeat(64)).is_none());

        let accept = [
            0x8a, 0x42, 3, 3, 0x23, 0x62, 0x1f, 4, 0x2b, 6, 1, 0x21, 10, 1, 2, 3, 0x27, 20, 0x80, 0x80, 0x21, 16, 3, 0, 0, 16, 0x81, 6, 8, 8, 8, 8, 0x83, 6, 9, 9, 9, 9,
        ];
        assert_eq!(receive(&accept), (None, Event::Open { address: [10, 1, 2, 3], names: [[8; 4], [9; 4]] }));
        for n in 0..accept.len() {
            receive(&accept[..n]);
        }
        assert_eq!(receive(&[0x8a, 0x43, 33]), (None, Event::Refused(33)));
        assert_eq!(receive(&[0x8a, 0x46, 36]), (Some(Message::new(&[&[0x0a, 0x47]])), Event::Closed(36)));
        assert_eq!(receive(&[0x9a, 0x43, 33]), (None, Event::Nothing));
    }

    #[test]
    fn packets_are_cut_and_joined() {
        let data: Vec<u8> = (0..PACKET).map(|n| (n * 13 + n / 256) as u8).collect();
        let mut j = Joiner::new();
        for len in [1, 28, 495, 496, 497, 992, 993, 994, PACKET] {
            let mut out = [0; FRAME];
            let mut n = 0;
            let joined = loop {
                let l = cut(&data[..len], 0xabc, n, &mut out);
                assert!(l > 0);
                if let Some(p) = j.take(&out[..l]) {
                    break p.to_vec();
                }
                n += 1;
            };
            assert_eq!(joined, data[..len]);
            assert_eq!(cut(&data[..len], 0xabc, n + 1, &mut out), 0);
        }
        // a part lost: nothing comes out, the next packet does
        let mut out = [0; FRAME];
        let l = cut(&data, 1, 0, &mut out);
        assert_eq!(j.take(&out[..l]), None);
        let l = cut(&data, 1, 2, &mut out);
        assert_eq!(j.take(&out[..l]), None);
        let l = cut(&data, 1, 3, &mut out);
        assert_eq!(j.take(&out[..l]), None);
        let l = cut(&data[..9], 2, 0, &mut out);
        assert_eq!(j.take(&out[..l]), Some(&data[..9]));
        for n in 0..4 {
            assert_eq!(j.take(&out[..n]), None);
        }
    }
}
