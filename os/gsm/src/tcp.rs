//! One connection over TCP (RFC 9293), as small as it goes: one segment on its way at a time. Bytes that come before their turn
//! are kept, and the far side is told what is missing (RFC 2018): on a radio channel a lost segment would else cost the whole
//! window behind it.
use crate::ip::{Address, HEAD, around, check, head};

const TCP: u8 = 6;
/// The longest segment we take: with its headers one frame of the packet network.
const SEGMENT: u16 = 456;
/// The most that comes unasked: a second of four slots and more (45 kbit/s), for a word of ours takes half a second and longer to
/// have an effect.
const WINDOW: u32 = 24 * SEGMENT as u32;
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
        self.look_behind(0, to)
    }
    /// The same, without the first `skip`.
    pub fn look_behind(&self, skip: usize, to: &mut [u8]) -> usize {
        let n = to.len().min(self.len.saturating_sub(skip));
        to[..n].iter_mut().enumerate().for_each(|(i, b)| *b = self.bytes[(self.at + skip + i) % N]);
        n
    }
    /// Lay `data` down `ahead` bytes behind the end. It counts only after `grow`; false = no room.
    pub fn put_ahead(&mut self, ahead: usize, data: &[u8]) -> bool {
        if ahead + data.len() > self.room() {
            return false;
        }
        let from = self.at + self.len + ahead;
        data.iter().enumerate().for_each(|(i, b)| self.bytes[(from + i) % N] = *b);
        true
    }
    /// The next `n` bytes were laid down before.
    pub fn grow(&mut self, n: usize) {
        self.len += n.min(self.room());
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
    /// Pieces that came before their turn, from and to; empty = none. The latest first.
    ahead: [(u32, u32); AHEAD],
    /// The far side understands what we say about them.
    selective: bool,
    /// Where its data ends, if that came before its turn.
    end: Option<u32>,
}
const AHEAD: usize = 4;

/// What a packet brought.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Came<'p> {
    /// So many of the waiting bytes the far side has now.
    pub done: usize,
    /// The next bytes.
    pub new: &'p [u8],
    /// Bytes for later, and how far behind the end they belong: to be kept there.
    pub later: Option<(usize, &'p [u8])>,
    /// So many kept bytes follow the new ones without a gap.
    pub joined: usize,
}

impl Stream {
    /// The longest piece of data in one packet, and the most that comes unasked.
    pub const PIECE: usize = SEGMENT as usize;
    pub const WINDOW: usize = WINDOW as usize;

    /// `first`: where our count starts; another one each time.
    pub fn new(us: Address, them: Address, ports: (u16, u16), first: u32) -> Self {
        Self { us, them, ports, next: first, wants: 0, first, connected: false, ended: false, ahead: [(0, 0); AHEAD], selective: false, end: None }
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
        self.say_behind(0, waiting, room, out)
    }
    /// The same with bytes that come behind `sent` others, which are on their way and not confirmed.
    pub fn say_behind(&self, sent: usize, waiting: &[u8], room: usize, out: &mut [u8]) -> usize {
        if !self.connected {
            let [a, b] = SEGMENT.to_be_bytes();
            return self.segment(SYN, self.first, room, &[2, 4, a, b, 4, 2, 1, 1], &[], out);
        }
        let data = &waiting[..waiting.len().min(Self::PIECE)];
        // what we have beyond the gap; with data there might be no room for it
        let mut options = [1; 4 + 3 * 8];
        let mut n = 0;
        if self.selective && data.is_empty() {
            for (from, to) in self.ahead.iter().filter(|p| p.0 != p.1).take(3) {
                options[4 + 8 * n..][..4].copy_from_slice(&from.to_be_bytes());
                options[8 + 8 * n..][..4].copy_from_slice(&to.to_be_bytes());
                n += 1;
            }
            (options[2], options[3]) = (5, 2 + 8 * n as u8);
        }
        let options = &options[..if n > 0 { 4 + 8 * n } else { 0 }];
        self.segment(if data.is_empty() { ACK } else { ACK | PSH }, self.next.wrapping_add(sent as u32), room, options, data, out)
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
    /// A packet for us, with room for `room` bytes. `None` = not of this connection or damaged.
    pub fn take<'p>(&mut self, packet: &'p [u8], waiting: usize, room: usize) -> Option<Came<'p>> {
        let d = crate::ip::inside(packet, self.us).filter(|(p, from, _)| (*p, *from) == (TCP, self.them))?.2;
        if d.len() < 20 || check(d, around(self.them, self.us, TCP, d.len())) != 0 || d[..2] != self.ports.1.to_be_bytes() || d[2..4] != self.ports.0.to_be_bytes() {
            return None;
        }
        let long = |at: usize| u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]);
        let (number, acked, flags) = (long(4), long(8), d[13]);
        let data = d.get((d[12] >> 4) as usize * 4..)?;
        if flags & RST != 0 {
            self.ended = true;
            return Some(Came::default());
        }
        if !self.connected {
            if flags & (SYN | ACK) == SYN | ACK && acked == self.first.wrapping_add(1) {
                (self.connected, self.next, self.wants) = (true, acked, number.wrapping_add(1));
                self.selective = permits(&d[20..(d[12] >> 4) as usize * 4]);
            }
            return Some(Came::default());
        }
        let mut done = 0;
        if flags & ACK != 0 && acked.wrapping_sub(self.next) as usize <= waiting {
            done = acked.wrapping_sub(self.next) as usize;
            self.next = acked;
        }
        let nothing = Came { done, ..Came::default() };
        let last = number.wrapping_add(data.len() as u32);
        let gap = number.wrapping_sub(self.wants) as usize;
        if flags & SYN == 0 && (1..Self::WINDOW).contains(&gap) {
            // before its turn; the end of all is kept in mind too
            let had = self.ahead.iter().any(|p| p.0 != p.1 && number.wrapping_sub(p.0) < WINDOW * 2 && p.1.wrapping_sub(last) < WINDOW * 2);
            if gap + data.len() > room || had || !self.keep(number, last) {
                return Some(nothing);
            }
            if flags & FIN != 0 {
                self.end = Some(last);
            }
            return Some(Came { later: (!data.is_empty()).then_some((gap, data)), ..nothing });
        }
        // old bytes are passed over
        let old = self.wants.wrapping_sub(number) as usize;
        if flags & SYN != 0 || old > data.len() {
            return Some(nothing);
        }
        let all = &data[old..];
        let new = &all[..all.len().min(room)];
        self.wants = self.wants.wrapping_add(new.len() as u32);
        let joined = self.join();
        if flags & FIN != 0 && new.len() == all.len() {
            self.end = Some(last);
        }
        if self.end == Some(self.wants) && !self.ended {
            self.wants = self.wants.wrapping_add(1);
            self.ended = true;
        }
        Some(Came { done, new, later: None, joined })
    }
    /// Remember a piece that came before its turn. False = too many gaps.
    fn keep(&mut self, mut from: u32, mut to: u32) -> bool {
        if from == to {
            return true;
        }
        let at = |n: u32| n.wrapping_sub(self.wants);
        let mut rest = [(0, 0); AHEAD];
        let mut n = 0;
        for p in self.ahead.into_iter().filter(|p| p.0 != p.1) {
            if at(p.0) <= at(to) && at(from) <= at(p.1) {
                // they touch: one piece
                from = if at(p.0) < at(from) { p.0 } else { from };
                to = if at(p.1) > at(to) { p.1 } else { to };
            } else {
                rest[n] = p;
                n += 1;
            }
        }
        if n == AHEAD {
            return false;
        }
        rest.copy_within(..n, 1);
        rest[0] = (from, to);
        self.ahead = rest;
        true
    }
    /// The gap closed: how many kept bytes follow now.
    fn join(&mut self) -> usize {
        let mut all = 0;
        while let Some(p) = self.ahead.iter_mut().find(|p| p.0 != p.1 && self.wants.wrapping_sub(p.0) < WINDOW * 2) {
            let more = p.1.wrapping_sub(self.wants);
            if more < WINDOW * 2 {
                all += more as usize;
                self.wants = p.1;
            }
            *p = (0, 0);
        }
        all
    }
}

/// Whether the options of a segment allow to tell about pieces that came before their turn.
fn permits(mut o: &[u8]) -> bool {
    loop {
        o = match *o {
            [] | [0, ..] => return false,
            [1, ..] => &o[1..],
            [4, 2, ..] => return true,
            [_, n, ..] if n >= 2 && n as usize <= o.len() => &o[n as usize..],
            _ => return false,
        };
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
    /// Bytes of the head of the answer, 0 = not seen whole yet; the sum of what came behind it, and whether nothing is missing
    /// in it.
    pub head: u32,
    pub sum: u32,
    pub sure: bool,
    /// The server is told of no more room than this.
    pub window: usize,
}

/// A sum over bytes and their places that may be taken in any order, piece by piece.
pub fn sum(at: u32, data: &[u8]) -> u32 {
    data.iter().zip(at..).fold(0u32, |s, (&b, i)| s.wrapping_add((b as u32 + 1).wrapping_mul(i.wrapping_mul(0x9e37_79b1) | 1)))
}

impl<'a> Fetch<'a> {
    pub fn new(us: Address, them: Address, port: u16, first: u32, request: &'a [u8], most: u32) -> Self {
        Self { stream: Stream::new(us, them, (port, 80), first), request, got: 0, most, status: 0, head: 0, sum: 0, sure: true, window: Stream::WINDOW }
    }
    pub fn connected(&self) -> bool {
        self.stream.connected
    }
    /// All is there, or no more will come.
    pub fn over(&self) -> bool {
        self.stream.ended || self.got >= self.most
    }
    pub fn say(&self, out: &mut [u8]) -> usize {
        self.stream.say(self.request, self.window.min(self.most.saturating_sub(self.got) as usize), out)
    }
    pub fn stop(&self, out: &mut [u8]) -> usize {
        self.stream.stop(out)
    }
    /// A packet for us; how many more bytes of the answer are there now, `None` = not of this connection or damaged.
    pub fn take(&mut self, packet: &[u8]) -> Option<usize> {
        let Came { done, new, joined, later } = self.stream.take(packet, self.request.len(), usize::MAX)?;
        self.count(self.got, new);
        if let Some((gap, data)) = later {
            self.count(self.got + gap as u32, data);
        }
        self.request = &self.request[done..];
        if self.got == 0 {
            if let Some([a, b, c]) = new.get(9..12).filter(|_| new.starts_with(b"HTTP/1.")).and_then(|s| <[u8; 3]>::try_from(s).ok()) {
                self.status = [a, b, c].iter().fold(0, |n, d| n * 10 + (d.wrapping_sub(b'0') % 10) as u16);
            }
        }
        self.got += (new.len() + joined) as u32;
        Some(new.len() + joined)
    }
    fn count(&mut self, at: u32, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let mut body = data;
        let mut place = at.wrapping_sub(self.head);
        if self.head == 0 {
            // the head comes in one piece, first; else there is no telling where the body begins
            let Some(n) = data.windows(4).position(|w| w == b"\r\n\r\n").filter(|_| at == 0) else {
                self.sure = false;
                return;
            };
            (self.head, body, place) = (n as u32 + 4, &data[n + 4..], 0);
        }
        self.sum = self.sum.wrapping_add(sum(place, body));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{vec, vec::Vec};

    const US: Address = [10, 1, 2, 3];
    const THEM: Address = [9, 9, 9, 9];

    fn from_them(number: u32, acked: u32, flags: u8, data: &[u8]) -> Vec<u8> {
        // the same writer, seen from the other side
        let s = Stream { us: THEM, them: US, ports: (80, 5000), next: 0, wants: acked, first: 0, connected: true, ended: false, ahead: [(0, 0); AHEAD], selective: false, end: None };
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
        assert_eq!((n, b[33], &b[40..44], word(&b, 24)), (48, SYN, &[2, 4, 1, 200][..], ours));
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
        // the part behind the gap was kept
        assert_eq!(f.take(&from_them(at.wrapping_add(200), acked, ACK, &data[200..400])), Some(200));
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

    /// 5,000 bytes in pieces of 456 come in any order, some twice, into the ring the firmware uses; the numbers run over the end.
    #[test]
    fn pieces_come_before_their_turn() {
        let data: Vec<u8> = (0..5000u32).map(|i| (i * 7 + i / 256) as u8).collect();
        let theirs = u32::MAX - 2000;
        let mut x = 5u32;
        for round in 0..400 {
            let mut s = Stream::new(US, THEM, (5000, 80), 9);
            s.take(&from_them(theirs, 10, SYN | ACK, &[]), 0, 6144);
            let mut ring = Ring::<6144>::new();
            // the ring does not begin at its first byte
            ring.put(&data[..round % 3000]);
            ring.drop_first(round % 3000);
            let mut got = vec![];
            let mut turns = 0;
            while !s.over() {
                turns += 1;
                assert!(turns < 3000, "{round}");
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let i = (x >> 16) as usize % 11;
                let piece = &data[i * 456..((i + 1) * 456).min(5000)];
                let flags = if i == 10 { ACK | FIN } else { ACK };
                let p = from_them(theirs.wrapping_add(1 + i as u32 * 456), 10, flags, piece);
                let c = s.take(&p, 0, ring.room()).unwrap();
                if let Some((at, later)) = c.later {
                    assert!(ring.put_ahead(at, later));
                }
                assert_eq!(ring.put(c.new), c.new.len());
                ring.grow(c.joined);
                let mut b = [0; 700];
                let n = ring.look(&mut b[..(x >> 8) as usize % 700]);
                got.extend_from_slice(&b[..n]);
                ring.drop_first(n);
            }
            let mut b = [0; 6144];
            let n = ring.look(&mut b);
            got.extend_from_slice(&b[..n]);
            assert!(got == data, "{round}");
        }
    }

    #[test]
    fn the_sum_does_not_mind_the_order() {
        let mut answer = b"HTTP/1.1 206 Partial\r\nX: 1\r\n\r\n".to_vec();
        let head = answer.len();
        answer.extend((0..4000u32).map(|i| (i * 31 >> 3) as u8));
        let want = sum(0, &answer[head..]);
        let piece = |i: usize| from_them(101 + i as u32 * 456, 10, if i == 8 { ACK | FIN } else { ACK }, &answer[i * 456..((i + 1) * 456).min(answer.len())]);
        for order in [&[0, 1, 2, 3, 4, 5, 6, 7, 8][..], &[0, 2, 3, 2, 5, 1, 4, 4, 8, 7, 6], &[0, 8, 8, 7, 6, 5, 4, 3, 2, 1]] {
            let mut f = Fetch::new(US, THEM, 5000, 9, b"", 99_999);
            f.take(&from_them(100, 10, SYN | ACK, &[]));
            order.iter().for_each(|&i| {
                f.take(&piece(i));
            });
            assert_eq!((f.got as usize, f.head as usize, f.sum, f.sure, f.over()), (answer.len(), head, want, true, true));
        }
        // one byte otherwise, or two that changed places
        let mut other = answer[head..].to_vec();
        other[1000] ^= 1;
        assert_ne!(sum(0, &other), want);
        assert_ne!(sum(0, &[1, 2]), sum(0, &[2, 1]));
        let mut f = Fetch::new(US, THEM, 5000, 9, b"", 99_999);
        f.take(&from_them(100, 10, SYN | ACK, &[]));
        f.take(&piece(1));
        assert!(!f.sure);
    }

    #[test]
    fn says_what_is_missing() {
        let mut s = Stream::new(US, THEM, (5000, 80), 9);
        // a far side that allows it: a longest segment, then the permission
        let far = Stream { us: THEM, them: US, ports: (80, 5000), next: 0, wants: 10, first: 0, connected: true, ended: false, ahead: [(0, 0); AHEAD], selective: false, end: None };
        let mut b = [0; 600];
        let n = far.segment(SYN | ACK, 100, 9000, &[2, 4, 5, 180, 1, 1, 4, 2], &[], &mut b);
        s.take(&b[..n], 0, 5000);
        let n = s.say(&[], 5000, &mut b);
        assert_eq!(n, 40);
        // 101..201 is missing, then 301..401
        s.take(&from_them(201, 10, ACK, &[1; 100]), 0, 5000);
        s.take(&from_them(401, 10, ACK, &[1; 100]), 0, 5000);
        let n = s.say(&[], 5000, &mut b);
        assert_eq!((n, word(&b, 28), &b[40..44]), (60, 101, &[1, 1, 5, 18][..]));
        assert_eq!([44, 48, 52, 56].map(|at| word(&b, at)), [401, 501, 201, 301]);
        assert_eq!(check(&b[20..n], around(US, THEM, TCP, n - 20)), 0);
        // with data of our own there is no room for it
        assert_eq!(s.say(&[7; 456], 5000, &mut b), 496);
        // the first gap closes, and the piece behind it counts at once
        let p = from_them(101, 10, ACK, &[1; 100]);
        let c = s.take(&p, 0, 5000).unwrap();
        assert_eq!((c.new.len(), c.joined), (100, 100));
        let n = s.say(&[], 5000, &mut b);
        assert_eq!((n, word(&b, 28)), (52, 301));
        // too far ahead, or no room: as if it had not come
        assert_eq!(s.take(&from_them(301 + 6000, 10, ACK, &[1; 100]), 0, 5000), Some(Came::default()));
        assert_eq!(s.take(&from_them(601, 10, ACK, &[1; 100]), 0, 350), Some(Came::default()));
        for o in [&[][..], &[0, 4, 2], &[2], &[3, 0, 4, 2], &[2, 9, 1]] {
            assert!(!permits(o));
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
        assert_eq!(s.take(&from_them(theirs + 1, ours.wrapping_add(900), ACK, &[]), out.len(), 300), Some(Came::default()));
        let p = from_them(theirs + 1, ours.wrapping_add(457), ACK, b"answer");
        let Came { done, new, .. } = s.take(&p, out.len(), got.room()).unwrap();
        assert_eq!((done, new), (456, &b"answer"[..]));
        out.drop_first(done);
        got.put(new);
        let n = out.look(&mut piece);
        assert_eq!((n, &piece[..144], &piece[144..244]), (244, &said[456..], &said[..100]));

        // no more is taken than there is room for, and the end only after the last byte
        let p = from_them(theirs + 7, ours.wrapping_add(701), ACK | FIN, &said[..400]);
        let Came { done, new, .. } = s.take(&p, out.len(), got.room()).unwrap();
        assert_eq!((done, new.len(), s.over()), (244, 294, false));
        let Came { new, .. } = s.take(&p, 0, 300).unwrap();
        assert_eq!((new, s.over()), (&said[294..400], true));
        s.say(&[], 300, &mut b);
        assert_eq!(word(&b, 28), theirs + 408);
        // the end told twice counts once
        s.take(&p, 0, 300);
        s.say(&[], 300, &mut b);
        assert_eq!(word(&b, 28), theirs + 408);
    }

    #[test]
    fn a_second_piece_goes_before_the_first_is_confirmed() {
        let ours = u32::MAX - 300;
        let mut s = Stream::new(US, THEM, (5000, 80), ours);
        s.take(&from_them(77, ours.wrapping_add(1), SYN | ACK, &[]), 0, 300);
        let said: Vec<u8> = (0..700).map(|i| (i * 7 >> 2) as u8).collect();
        let mut out = Ring::<800>::new();
        // the ring runs over its end
        out.put(&[0; 500]);
        out.drop_first(500);
        out.put(&said);
        let (mut b, mut piece) = ([0; 600], [0; Stream::PIECE]);
        let n = out.look(&mut piece);
        let len = s.say(&piece[..n], 300, &mut b);
        assert_eq!((n, word(&b, 24), &b[40..len]), (456, ours.wrapping_add(1), &said[..456]));
        let n = out.look_behind(456, &mut piece);
        let len = s.say_behind(456, &piece[..n], 300, &mut b);
        assert_eq!((n, word(&b, 24), &b[40..len]), (244, ours.wrapping_add(457), &said[456..]));
        assert_eq!(check(&b[20..len], around(US, THEM, TCP, len - 20)), 0);
        assert_eq!((out.look_behind(700, &mut piece), out.look_behind(701, &mut piece)), (0, 0));
        // the first alone is confirmed, then all; an empty word in between has the number behind everything sent
        let p = from_them(78, ours.wrapping_add(457), ACK, &[]);
        let c = s.take(&p, out.len(), 300).unwrap();
        out.drop_first(c.done);
        let n = out.look_behind(244, &mut piece);
        s.say_behind(244, &piece[..n], 300, &mut b);
        assert_eq!((c.done, n, word(&b, 24)), (456, 0, ours.wrapping_add(701)));
        let p = from_them(78, ours.wrapping_add(701), ACK, &[]);
        let c = s.take(&p, out.len(), 300).unwrap();
        assert_eq!(c.done, 244);
    }
}
