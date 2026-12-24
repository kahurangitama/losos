//! One connection over TCP (RFC 9293), as small as it goes: one segment on its way at a time, bytes taken only in order.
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

/// Bytes that wait, the first one first.
pub struct Ring<const N: usize> {
    bytes: [u8; N],
    at: usize,
    len: usize,
}
impl<const N: usize> Ring<N> {
    pub const fn new() -> Self {
        Self { bytes: [0; N], at: 0, len: 0 }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn room(&self) -> usize {
        N - self.len
    }
    pub fn clear(&mut self) {
        (self.at, self.len) = (0, 0);
    }
    /// How many of `data` found room.
    pub fn put(&mut self, data: &[u8]) -> usize {
        let n = data.len().min(self.room());
        for &b in &data[..n] {
            self.bytes[(self.at + self.len) % N] = b;
            self.len += 1;
        }
        n
    }
    /// Copy the first bytes and leave them there.
    pub fn look(&self, to: &mut [u8]) -> usize {
        let n = to.len().min(self.len);
        to[..n].iter_mut().enumerate().for_each(|(i, b)| *b = self.bytes[(self.at + i) % N]);
        n
    }
    pub fn drop_first(&mut self, n: usize) {
        let n = n.min(self.len);
        (self.at, self.len) = ((self.at + n) % N, self.len - n);
    }
}
impl<const N: usize> Default for Ring<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// A connection. It keeps no data: what is not confirmed yet is given to `say` again.
pub struct Stream {
    us: Address,
    them: Address,
    /// Our port and theirs.
    ports: (u16, u16),
    /// Our next byte the far side waits for, and its next one for us.
    next: u32,
    wants: u32,
    first: u32,
    connected: bool,
    ended: bool,
}

impl Stream {
    /// The longest piece of data in one packet, and the most that comes unasked.
    pub const PIECE: usize = SEGMENT as usize;
    pub const WINDOW: usize = WINDOW as usize;

    /// `first`: where our count starts; another one each time.
    pub fn new(us: Address, them: Address, ports: (u16, u16), first: u32) -> Self {
        Self { us, them, ports, next: first, wants: 0, first, connected: false, ended: false }
    }
    pub fn connected(&self) -> bool {
        self.connected
    }
    /// No more will come.
    pub fn over(&self) -> bool {
        self.ended
    }
    /// What to send now, the same again when nothing came: `waiting` is what the far side has not confirmed, at most
    /// `PIECE` of it goes; `room` is how much we can take. The length of the packet, 0 = no room for it.
    pub fn say(&self, waiting: &[u8], room: usize, out: &mut [u8]) -> usize {
        if !self.connected {
            let [a, b] = SEGMENT.to_be_bytes();
            return self.segment(SYN, self.first, room, &[2, 4, a, b], &[], out);
        }
        let data = &waiting[..waiting.len().min(Self::PIECE)];
        self.segment(if data.is_empty() { ACK } else { ACK | PSH }, self.next, room, &[], data, out)
    }
    /// End it at once.
    pub fn stop(&self, out: &mut [u8]) -> usize {
        self.segment(RST | ACK, self.next, 0, &[], &[], out)
    }
    fn segment(&self, flags: u8, number: u32, room: usize, options: &[u8], data: &[u8], out: &mut [u8]) -> usize {
        let from = 20 + options.len();
        let len = from + data.len();
        let Some(b) = out.get_mut(HEAD..HEAD + len) else { return 0 };
        b[..20].fill(0);
        b[..2].copy_from_slice(&self.ports.0.to_be_bytes());
        b[2..4].copy_from_slice(&self.ports.1.to_be_bytes());
        b[4..8].copy_from_slice(&number.to_be_bytes());
        if flags & ACK != 0 {
            b[8..12].copy_from_slice(&self.wants.to_be_bytes());
        }
        (b[12], b[13]) = ((from as u8 / 4) << 4, flags);
        b[14..16].copy_from_slice(&(WINDOW.min(room as u32) as u16).to_be_bytes());
        b[20..from].copy_from_slice(options);
        b[from..].copy_from_slice(data);
        let c = check(b, around(self.us, self.them, TCP, len));
        b[16..18].copy_from_slice(&c.to_be_bytes());
        head(self.us, self.them, TCP, number as u16, len, out)
    }
    /// A packet for us: how many of the `waiting` bytes the far side has now, and the new data, at most `room`.
    /// `None` = not of this connection or damaged.
    pub fn take<'p>(&mut self, packet: &'p [u8], waiting: usize, room: usize) -> Option<(usize, &'p [u8])> {
        let d = crate::ip::inside(packet, self.us).filter(|(p, from, _)| (*p, *from) == (TCP, self.them))?.2;
        if d.len() < 20 || check(d, around(self.them, self.us, TCP, d.len())) != 0 || d[..2] != self.ports.1.to_be_bytes() || d[2..4] != self.ports.0.to_be_bytes() {
            return None;
        }
        let long = |at: usize| u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]);
        let (number, acked, flags) = (long(4), long(8), d[13]);
        let data = d.get((d[12] >> 4) as usize * 4..)?;
        if flags & RST != 0 {
            self.ended = true;
            return Some((0, &[]));
        }
        if !self.connected {
            if flags & (SYN | ACK) == SYN | ACK && acked == self.first.wrapping_add(1) {
                (self.connected, self.next, self.wants) = (true, acked, number.wrapping_add(1));
            }
            return Some((0, &[]));
        }
        let mut done = 0;
        if flags & ACK != 0 && acked.wrapping_sub(self.next) as usize <= waiting {
            done = acked.wrapping_sub(self.next) as usize;
            self.next = acked;
        }
        // old bytes are passed over; after a gap the far side sends again
        let old = self.wants.wrapping_sub(number) as usize;
        if flags & SYN != 0 || old > data.len() {
            return Some((done, &[]));
        }
        let all = &data[old..];
        let new = &all[..all.len().min(room)];
        self.wants = self.wants.wrapping_add(new.len() as u32);
        if flags & FIN != 0 && new.len() == all.len() && !self.ended {
            self.wants = self.wants.wrapping_add(1);
            self.ended = true;
        }
        Some((done, new))
    }
}

/// One small file over plain HTTP, only counted: to measure the network.
pub struct Fetch<'a> {
    stream: Stream,
    request: &'a [u8],
    /// Bytes of the answer so far, and the most we take.
    pub got: u32,
    most: u32,
    /// The status in the first line of the answer.
    pub status: u16,
}

impl<'a> Fetch<'a> {
    pub fn new(us: Address, them: Address, port: u16, first: u32, request: &'a [u8], most: u32) -> Self {
        Self { stream: Stream::new(us, them, (port, 80), first), request, got: 0, most, status: 0 }
    }
    pub fn connected(&self) -> bool {
        self.stream.connected
    }
    /// All is there, or no more will come.
    pub fn over(&self) -> bool {
        self.stream.ended || self.got >= self.most
    }
    pub fn say(&self, out: &mut [u8]) -> usize {
        self.stream.say(self.request, self.most.saturating_sub(self.got) as usize, out)
    }
    pub fn stop(&self, out: &mut [u8]) -> usize {
        self.stream.stop(out)
    }
    /// A packet for us; how many new bytes of the answer it brought, `None` = not of this connection or damaged.
    pub fn take(&mut self, packet: &[u8]) -> Option<usize> {
        let (done, new) = self.stream.take(packet, self.request.len(), usize::MAX)?;
        self.request = &self.request[done..];
        if self.got == 0 {
            if let Some([a, b, c]) = new.get(9..12).filter(|_| new.starts_with(b"HTTP/1.")).and_then(|s| <[u8; 3]>::try_from(s).ok()) {
                self.status = [a, b, c].iter().fold(0, |n, d| n * 10 + (d.wrapping_sub(b'0') % 10) as u16);
            }
        }
        self.got += new.len() as u32;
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
        let s = Stream { us: THEM, them: US, ports: (80, 5000), next: 0, wants: acked, first: 0, connected: true, ended: false };
        let mut b = [0; 600];
        let n = s.segment(flags, number, 9000, &[], data, &mut b);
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

    #[test]
    fn both_sides_talk() {
        let (ours, theirs) = (u32::MAX - 200, 77);
        let mut s = Stream::new(US, THEM, (5000, 80), ours);
        let (mut out, mut got) = (Ring::<700>::new(), Ring::<300>::new());
        let mut b = [0; 600];
        let mut piece = [0; Stream::PIECE];
        s.take(&from_them(theirs, ours.wrapping_add(1), SYN | ACK, &[]), 0, 300);
        assert!(s.connected());

        // more than a segment waits: one goes, and again until it is confirmed
        let said: Vec<u8> = (0..600).map(|i| i as u8).collect();
        assert_eq!((out.put(&said), out.put(&said), out.room()), (600, 100, 0));
        let n = out.look(&mut piece);
        let len = s.say(&piece[..n], got.room(), &mut b);
        assert_eq!((&b[40..len], u16::from_be_bytes([b[34], b[35]])), (&said[..456], 300));
        // a confirmation of what was never sent counts for nothing
        assert_eq!(s.take(&from_them(theirs + 1, ours.wrapping_add(900), ACK, &[]), out.len(), 300), Some((0, &[][..])));
        let p = from_them(theirs + 1, ours.wrapping_add(457), ACK, b"answer");
        let (done, new) = s.take(&p, out.len(), got.room()).unwrap();
        assert_eq!((done, new), (456, &b"answer"[..]));
        out.drop_first(done);
        got.put(new);
        let n = out.look(&mut piece);
        assert_eq!((n, &piece[..144], &piece[144..244]), (244, &said[456..], &said[..100]));

        // no more is taken than there is room for, and the end only after the last byte
        let p = from_them(theirs + 7, ours.wrapping_add(701), ACK | FIN, &said[..400]);
        let (done, new) = s.take(&p, out.len(), got.room()).unwrap();
        assert_eq!((done, new.len(), s.over()), (244, 294, false));
        let (_, new) = s.take(&p, 0, 300).unwrap();
        assert_eq!((new, s.over()), (&said[294..400], true));
        s.say(&[], 300, &mut b);
        assert_eq!(word(&b, 28), theirs + 408);
        // the end told twice counts once
        s.take(&p, 0, 300);
        s.say(&[], 300, &mut b);
        assert_eq!(word(&b, 28), theirs + 408);
    }
}
