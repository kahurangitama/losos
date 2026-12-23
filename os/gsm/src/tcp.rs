//! One download over TCP (RFC 9293), as small as it goes: one request, the answer in order, no more of it than wanted.
use crate::ip::{Address, HEAD, around, check, head};

const TCP: u8 = 6;
/// The longest segment we take: with its headers one frame of the packet network.
const SEGMENT: u16 = 456;
const WINDOW: u32 = 5_472;
const FIN: u8 = 1;
const SYN: u8 = 2;
const RST: u8 = 4;
const PSH: u8 = 8;
const ACK: u8 = 16;

pub struct Fetch<'a> {
    us: Address,
    them: Address,
    port: u16,
    request: &'a [u8],
    /// Our next byte the far side waits for, and its next one for us.
    next: u32,
    wants: u32,
    first: u32,
    connected: bool,
    ended: bool,
    /// Bytes of the answer so far, and the most we take.
    pub got: u32,
    most: u32,
    /// The status in the first line of the answer.
    pub status: u16,
}

impl<'a> Fetch<'a> {
    pub fn new(us: Address, them: Address, port: u16, first: u32, request: &'a [u8], most: u32) -> Self {
        Self { us, them, port, request, next: first, wants: 0, first, connected: false, ended: false, got: 0, most, status: 0 }
    }
    pub fn connected(&self) -> bool {
        self.connected
    }
    /// All is there, or no more will come.
    pub fn over(&self) -> bool {
        self.ended || self.got >= self.most
    }
    /// What to send now; the same again when nothing came. The length of the packet, 0 = no room.
    pub fn say(&self, out: &mut [u8]) -> usize {
        if !self.connected {
            let [a, b] = SEGMENT.to_be_bytes();
            return self.segment(SYN, self.first, &[2, 4, a, b], &[], out);
        }
        // the request until the far side has it
        let done = self.next.wrapping_sub(self.first.wrapping_add(1)) as usize;
        match self.request.get(done..).filter(|r| !r.is_empty()) {
            Some(rest) => self.segment(ACK | PSH, self.next, &[], rest, out),
            None => self.segment(ACK, self.next, &[], &[], out),
        }
    }
    /// End it at once.
    pub fn stop(&self, out: &mut [u8]) -> usize {
        self.segment(RST | ACK, self.next, &[], &[], out)
    }
    fn segment(&self, flags: u8, number: u32, options: &[u8], data: &[u8], out: &mut [u8]) -> usize {
        let from = 20 + options.len();
        let len = from + data.len();
        let Some(b) = out.get_mut(HEAD..HEAD + len) else { return 0 };
        b[..20].fill(0);
        b[..2].copy_from_slice(&self.port.to_be_bytes());
        b[3] = 80;
        b[4..8].copy_from_slice(&number.to_be_bytes());
        if flags & ACK != 0 {
            b[8..12].copy_from_slice(&self.wants.to_be_bytes());
        }
        (b[12], b[13]) = ((from as u8 / 4) << 4, flags);
        let window = WINDOW.min(self.most.saturating_sub(self.got)) as u16;
        b[14..16].copy_from_slice(&window.to_be_bytes());
        b[20..from].copy_from_slice(options);
        b[from..].copy_from_slice(data);
        let c = check(b, around(self.us, self.them, TCP, len));
        b[16..18].copy_from_slice(&c.to_be_bytes());
        head(self.us, self.them, TCP, number as u16, len, out)
    }
    /// A packet for us; how many new bytes of the answer it brought, `None` = not of this connection or damaged.
    pub fn take(&mut self, packet: &[u8]) -> Option<usize> {
        let d = crate::ip::inside(packet, self.us).filter(|(p, from, _)| (*p, *from) == (TCP, self.them))?.2;
        if d.len() < 20 || check(d, around(self.them, self.us, TCP, d.len())) != 0 || d[..2] != [0, 80] || d[2..4] != self.port.to_be_bytes() {
            return None;
        }
        let long = |at: usize| u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]);
        let (number, acked, flags) = (long(4), long(8), d[13]);
        let data = d.get((d[12] >> 4) as usize * 4..)?;
        let sent = self.first.wrapping_add(1 + self.request.len() as u32);
        if flags & RST != 0 {
            self.ended = true;
            return Some(0);
        }
        if !self.connected {
            if flags & (SYN | ACK) == SYN | ACK && acked == self.first.wrapping_add(1) {
                (self.connected, self.next, self.wants) = (true, acked, number.wrapping_add(1));
            }
            return Some(0);
        }
        if flags & ACK != 0 && acked.wrapping_sub(self.next) <= sent.wrapping_sub(self.next) {
            self.next = acked;
        }
        // old bytes are passed over; after a gap the far side sends again
        let old = self.wants.wrapping_sub(number) as usize;
        if flags & SYN != 0 || old > data.len() {
            return Some(0);
        }
        let new = &data[old..];
        if self.got == 0 {
            if let Some([a, b, c]) = new.get(9..12).filter(|_| new.starts_with(b"HTTP/1.")).and_then(|s| <[u8; 3]>::try_from(s).ok()) {
                self.status = [a, b, c].iter().fold(0, |n, d| n * 10 + (d.wrapping_sub(b'0') % 10) as u16);
            }
        }
        self.got += new.len() as u32;
        self.wants = self.wants.wrapping_add(new.len() as u32);
        if flags & FIN != 0 {
            self.wants = self.wants.wrapping_add(1);
            self.ended = true;
        }
        Some(new.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    const US: Address = [10, 1, 2, 3];
    const THEM: Address = [9, 9, 9, 9];

    fn from_them(number: u32, acked: u32, flags: u8, data: &[u8]) -> Vec<u8> {
        // the same writer, seen from the other side
        let f = Fetch { us: THEM, them: US, port: 80, request: &[], next: 0, wants: acked, first: 0, connected: true, ended: false, got: 0, most: 9000, status: 0 };
        let mut b = [0; 600];
        let n = f.segment(flags, number, &[], data, &mut b);
        b[22..24].copy_from_slice(&5000u16.to_be_bytes());
        b[36..38].fill(0);
        let c = check(&b[20..n], around(THEM, US, TCP, n - 20));
        b[36..38].copy_from_slice(&c.to_be_bytes());
        b[..n].to_vec()
    }
    fn word(b: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn a_file_comes() {
        // both counts run over the end
        let (ours, theirs) = (u32::MAX - 3, u32::MAX - 100);
        let mut f = Fetch::new(US, THEM, 5000, ours, b"GET / HTTP/1.1\r\n\r\n", 700);
        let mut b = [0; 600];
        let n = f.say(&mut b);
        assert_eq!((n, b[33], &b[40..44], word(&b, 24)), (44, SYN, &[2, 4, 1, 200][..], ours));
        assert_eq!(check(&b[20..n], around(US, THEM, TCP, n - 20)), 0);
        assert_eq!(f.take(&from_them(theirs, ours.wrapping_add(9), SYN | ACK, &[])), Some(0));
        assert!(!f.connected());
        f.take(&from_them(theirs, ours.wrapping_add(1), SYN | ACK, &[]));
        assert!(f.connected());
        let n = f.say(&mut b);
        assert_eq!((&b[40..n], word(&b, 24), word(&b, 28)), (&b"GET / HTTP/1.1\r\n\r\n"[..], ours.wrapping_add(1), theirs.wrapping_add(1)));

        let mut data = b"HTTP/1.1 206 Partial\r\n\r\n".to_vec();
        data.resize(640, b'x');
        let (at, acked) = (theirs.wrapping_add(1), ours.wrapping_add(19));
        assert_eq!(f.take(&from_them(at, acked, ACK, &data[..300])), Some(300));
        // a gap, then an overlap, then the same again
        assert_eq!(f.take(&from_them(at.wrapping_add(400), acked, ACK, &data[400..500])), Some(0));
        assert_eq!(f.take(&from_them(at.wrapping_add(200), acked, ACK, &data[200..500])), Some(200));
        assert_eq!(f.take(&from_them(at, acked, ACK, &data[..300])), Some(0));
        let n = f.say(&mut b);
        assert_eq!((n, b[33], word(&b, 24), word(&b, 28), u16::from_be_bytes([b[34], b[35]])), (40, ACK, acked, at.wrapping_add(500), 200));
        assert!(!f.over());
        assert_eq!(f.take(&from_them(at.wrapping_add(500), acked, ACK | FIN, &data[500..])), Some(140));
        assert!(f.over());
        assert_eq!((f.got, f.status), (640, 206));
        f.say(&mut b);
        assert_eq!(word(&b, 28), at.wrapping_add(641));

        let mut p = from_them(at, acked, ACK, &data[..60]);
        for i in 0..p.len() {
            p[i] ^= 0x40;
            assert_eq!(f.take(&p), None, "{i}");
            p[i] ^= 0x40;
            f.take(&p[..i]);
        }
    }
}
