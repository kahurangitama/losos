//! Blocks of a packet channel (3GPP TS 44.060): user data cut into numbered blocks and put together again, and the few
//! control messages a phone needs with coding CS-1.
use crate::gprs::Bits;

/// A block with coding CS-1, the first byte being the MAC header.
pub const BLOCK: usize = 23;
/// User data in a block without further headers; on the way down with the coding of most room.
const ROOM: usize = BLOCK - 3;
const MOST: usize = 50;
/// So many blocks may be under way; their numbers go round at 128.
const WINDOW: u8 = 64;
/// The longest LLC frame taken: 1520 bytes of data, headers and check.
pub const FRAME: usize = 1560;

/// Which blocks the other side has: everything before `next`, and of the 64 before it those with their bit set (bit 0 =
/// `next` - 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Acks {
    pub done: bool,
    pub next: u8,
    pub bitmap: u64,
}

impl Acks {
    fn read(r: &mut Bits) -> Self {
        let (done, next) = (r.flag(), r.take(7) as u8);
        // the first bit sent is the oldest block
        Self { done, next, bitmap: (r.take(32) as u64) << 32 | r.take(32) as u64 }
    }
    /// Some(got) for a block the report covers.
    pub fn has(&self, number: u8) -> Option<bool> {
        let back = self.next.wrapping_sub(number + 1) & 127;
        (back < WINDOW).then(|| self.bitmap >> back & 1 == 1)
    }
}

/// What the network says in a control block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    /// About our data; with the name of the phone it means when several may have asked at once.
    Acks { flow: u8, acks: Acks, name: Option<u32> },
    /// The flow is over.
    Release { flow: u8 },
    Receive(Order),
    /// A channel to send on, as asked for with `down_ack`.
    Send(Grant),
    /// Are you there? To be answered with an ordinary block, or with four access bursts.
    Poll { to: To, block: bool },
    Other(u8),
}

/// A block from the network.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Down<'a> {
    Data { flow: u8, number: u8, last: bool, rest: &'a [u8], ends: bool },
    Control(Control),
}

/// The part of the MAC header that is for everybody on the slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Header {
    /// Whose turn it is to send in the next block.
    pub turn: u8,
    /// An answer is wanted, this many frames after the first one of the block (one more when a frame without a block lies between).
    pub answer: Option<u8>,
}

pub fn header(b: &[u8]) -> Header {
    Header { turn: b[0] & 7, answer: (b[0] & 8 != 0).then(|| [13, 17, 21, 26][(b[0] >> 4 & 3) as usize]) }
}

/// `b` is as long as its coding has it: 23, 34, 40 or 54 bytes, the last one partly filling. Control blocks are 23 long.
pub fn read(b: &[u8]) -> Option<Down<'_>> {
    let room = match b.len() {
        BLOCK => ROOM,
        34 => 30,
        40 => 36,
        54 => MOST,
        _ => return None,
    };
    // the control header is there with payload type 2 only
    let mut r = match b[0] >> 6 {
        0 => {
            let (flow, number) = (b[1] >> 1 & 31, b[2] >> 1);
            return Some(Down::Data { flow, number, last: b[1] & 1 == 1, rest: &b[3..3 + room], ends: b[2] & 1 == 0 });
        }
        _ if room != ROOM => return None,
        1 => Bits::new(&b[1..]),
        2 => {
            // the first part and the final one: messages in two blocks are not put together
            if b[1] & 0x82 != 2 {
                return None;
            }
            // AC: one more byte names the flow the message is for
            Bits::new(&b[if b[1] & 1 == 1 { 3 } else { 2 }..])
        }
        _ => return None,
    };
    let kind = r.take(6) as u8;
    r.take(2);
    Some(Down::Control(match kind {
        0b00_1001 if r.take(2) == 0 => {
            let flow = r.take(5) as u8;
            if r.flag() {
                return Some(Down::Control(Control::Other(kind)));
            }
            r.take(2);
            let acks = Acks::read(&mut r);
            let name = r.flag().then(|| r.take(32));
            Control::Acks { flow, acks, name }
        }
        // the flow is named globally: 0 = up, 10 = down
        0b00_1000 if !r.flag() => Control::Release { flow: r.take(5) as u8 },
        0b00_0100 => whom(&mut r).map_or(Control::Other(kind), |to| Control::Poll { to, block: r.flag() }),
        0b00_1010 => grant(&mut r).map_or(Control::Other(kind), Control::Send),
        0b00_0010 => order(&mut r).map_or(Control::Other(kind), Control::Receive),
        _ => Control::Other(kind),
    }))
}

/// Whom a message on a packet channel is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Up(u8),
    Down(u8),
    Name(u32),
}

/// An order to receive a flow, given on a packet channel (TS 44.060, 11.2.7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Order {
    pub to: To,
    /// Bit 7 = slot 0.
    pub slots: u8,
    pub advance: Option<u8>,
    /// Training sequence and frequency, when they are told.
    pub fixed: Option<(u8, u16)>,
    /// On frequencies told in a way that is not known here; not read any further then.
    pub elsewhere: bool,
    /// What follows the slots, for the test page.
    pub rest: u64,
    pub flow: Option<u8>,
}

/// Leave to send, given on a packet channel (TS 44.060, 11.2.29).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grant {
    pub to: To,
    pub advance: Option<u8>,
    /// Training sequence and frequency, when they are told.
    pub fixed: Option<(u8, u16)>,
    pub coding: u8,
    pub four: bool,
    pub flow: Option<u8>,
    pub alpha: Option<u8>,
    /// In each slot: the turn the network calls us with, and gamma.
    pub turns: [Option<(u8, Option<u8>)>; 8],
    /// The first frame, as T1 mod 32, T3 and T2.
    pub start: Option<(u8, u8, u8)>,
}

fn grant(r: &mut Bits) -> Option<Grant> {
    if r.flag() {
        r.take(16);
    }
    let to = whom(r)?;
    // the form for EDGE and later
    if r.flag() {
        return None;
    }
    let coding = r.take(2) as u8;
    r.take(1);
    let advance = r.flag().then(|| r.take(6) as u8);
    if r.flag() {
        r.take(7);
    }
    let fixed = if r.flag() {
        let training = r.take(3) as u8;
        // hopping told anew is not followed
        if r.take(2) != 0 {
            return None;
        }
        Some((training, r.take(10) as u16))
    } else {
        None
    };
    // whenever the network calls; all slots at once is for other phones
    if r.take(2) != 1 || r.flag() {
        return None;
    }
    if r.flag() {
        r.take(5);
    }
    let four = r.flag();
    let flow = r.flag().then(|| r.take(5) as u8);
    if r.flag() {
        r.take(8);
    }
    let mut start = None;
    if r.flag() {
        // told as a distance: the network calls us when it is time
        if r.flag() {
            r.take(13);
        } else {
            start = Some((r.take(5) as u8, r.take(6) as u8, r.take(5) as u8));
        }
    }
    let power = r.flag();
    let alpha = power.then(|| r.take(4) as u8);
    let turns = core::array::from_fn(|_| r.flag().then(|| (r.take(3) as u8, power.then(|| r.take(5) as u8))));
    r.within().then_some(Grant { to, advance, fixed, coding, four, flow, alpha, turns, start })
}

fn whom(r: &mut Bits) -> Option<To> {
    Some(match r.flag() {
        false if r.flag() => To::Down(r.take(5) as u8),
        false => To::Up(r.take(5) as u8),
        true if r.flag() => return None,
        true => To::Name(r.take(32)),
    })
}

fn order(r: &mut Bits) -> Option<Order> {
    if r.flag() {
        r.take(16);
    }
    let to = whom(r)?;
    // the form for EDGE and later
    if r.flag() {
        return None;
    }
    r.take(4);
    let slots = r.take(8) as u8;
    let mut c = r.clone();
    let rest = (c.take(32) as u64) << 32 | c.take(32) as u64;
    let advance = r.flag().then(|| r.take(6) as u8);
    if r.flag() {
        r.take(7);
    }
    if r.flag() {
        r.take(6);
    }
    let (mut fixed, mut elsewhere) = (None, false);
    if r.flag() {
        let training = r.take(3) as u8;
        elsewhere = r.take(2) != 0;
        fixed = (!elsewhere).then(|| (training, r.take(10) as u16));
    }
    let flow = if !elsewhere && r.flag() { Some(r.take(5) as u8) } else { None };
    r.within().then_some(Order { to, slots, advance, fixed, elsewhere, flow, rest })
}

struct Writer {
    block: [u8; BLOCK],
    at: usize,
}

impl Writer {
    /// A control block, filled up as the standard has it.
    fn new(kind: u32) -> Self {
        let mut w = Self { block: [0x2b; BLOCK], at: 8 };
        w.block[0] = 0x40;
        w.put(kind, 6);
        w
    }
    fn put(&mut self, v: u32, width: u32) {
        for i in (0..width).rev() {
            let m = 0x80 >> (self.at % 8);
            let b = &mut self.block[self.at / 8];
            *b = *b & !m | if v >> i & 1 == 1 { m } else { 0 };
            self.at += 1;
        }
    }
}

/// The answer to a poll that has nothing else to say.
pub fn control_ack(name: u32) -> [u8; BLOCK] {
    let mut w = Writer::new(1);
    w.put(name, 32);
    // all of the message was received
    w.put(3, 2);
    w.block
}

/// How a phone tells what it has got, and asks for a channel up for so many bytes along with it.
pub fn down_ack(flow: u8, acks: &Acks, want: Option<u16>) -> [u8; BLOCK] {
    let mut w = Writer::new(2);
    w.put(flow as u32, 5);
    w.put(acks.done as u32, 1);
    w.put(acks.next as u32, 7);
    w.put((acks.bitmap >> 32) as u32, 32);
    w.put(acks.bitmap as u32, 32);
    w.put(want.is_some() as u32, 1);
    if let Some(bytes) = want {
        // any throughput, highest priority, blocks acknowledged, an ordinary frame
        w.put(1, 8);
        w.put(bytes as u32, 16);
    }
    // the quality of the channel is not measured: no level, best quality, no interference
    w.put(0, 6 + 3 + 6 + 8);
    w.block
}

#[derive(Clone, Copy, Default)]
struct Piece {
    from: u16,
    len: u8,
    /// Carries the name of the phone. A block sent again looks as it did the first time.
    named: bool,
}

/// One LLC frame on its way up.
pub struct Up<'a> {
    data: &'a [u8],
    flow: u8,
    name: u32,
    known: bool,
    /// The countdown starts at this many blocks. From then on the network counts on their number, so whether they
    /// carry the name is settled too.
    countdown: u8,
    settled: Option<bool>,
    /// Blocks are counted from 0 on; `base` is the oldest not confirmed, `fresh` the next new one, `cut` its place.
    pieces: [Piece; WINDOW as usize],
    base: u16,
    fresh: u16,
    cut: usize,
    /// Confirmed ones from `base` on, and where to go on repeating.
    got: u64,
    again: u16,
}

fn room(named: bool) -> usize {
    ROOM - if named { 4 } else { 0 }
}

impl<'a> Up<'a> {
    /// 1 to `FRAME` bytes. The name goes along until the network has repeated it.
    pub fn new(data: &'a [u8], flow: u8, name: u32, countdown: u8) -> Option<Self> {
        (1..=FRAME).contains(&data.len()).then_some(Self {
            data,
            flow,
            name,
            known: false,
            countdown: countdown.min(14),
            settled: None,
            pieces: [Piece::default(); WINDOW as usize],
            base: 0,
            fresh: 0,
            cut: 0,
            got: 0,
            again: 0,
        })
    }
    /// The network has everything.
    pub fn done(&self) -> bool {
        self.cut == self.data.len() && self.base == self.fresh
    }
    /// The network knows who is sending.
    pub fn known(&self) -> bool {
        self.known
    }
    /// The next block to send: new ones first, then those not confirmed in turn.
    pub fn next(&mut self) -> Option<[u8; BLOCK]> {
        if self.cut < self.data.len() && self.fresh < self.base + WINDOW as u16 {
            let named = self.settled.unwrap_or(!self.known);
            let len = (self.data.len() - self.cut).min(room(named));
            self.pieces[self.fresh as usize % WINDOW as usize] = Piece { from: self.cut as u16, len: len as u8, named };
            self.cut += len;
            self.fresh += 1;
            return Some(self.block(self.fresh - 1));
        }
        let open = |n: &u16| self.got >> (n - self.base) & 1 == 0;
        let n = (self.again.max(self.base)..self.fresh).find(open).or_else(|| (self.base..self.fresh).find(open))?;
        self.again = n + 1;
        Some(self.block(n))
    }
    /// A block made here is not confirmed yet.
    pub fn open(&self, block: &[u8; BLOCK]) -> bool {
        (self.base..self.fresh).any(|n| n as u8 & 127 == block[2] >> 1 && self.got >> (n - self.base) & 1 == 0)
    }
    fn block(&mut self, n: u16) -> [u8; BLOCK] {
        let Piece { from, len, named } = self.pieces[n as usize % WINDOW as usize];
        let (from, len) = (from as usize, len as usize);
        // what is still to be cut, and what was cut after this one
        let after = (self.data.len() - self.cut).div_ceil(room(named)) + (self.fresh - 1 - n) as usize;
        let count = if after <= self.countdown as usize {
            self.settled.get_or_insert(named);
            after as u8
        } else {
            15
        };
        // the frame ends inside the block: its length is told
        let short = len < room(named);
        let mut b = [0x2b; BLOCK];
        b[0] = count << 2;
        b[1] = self.flow << 1 | named as u8;
        b[2] = (n as u8) << 1 | !short as u8;
        let mut at = 3;
        if short {
            b[at] = (len as u8) << 2 | 1;
            at += 1;
        }
        if named {
            b[at..at + 4].copy_from_slice(&self.name.to_be_bytes());
            at += 4;
        }
        b[at..at + len].copy_from_slice(&self.data[from..from + len]);
        b
    }
    /// What the network has. `false`: it names another phone, which has won the channel.
    pub fn acks(&mut self, acks: &Acks, name: Option<u32>) -> bool {
        match name {
            Some(theirs) if theirs != self.name => return false,
            Some(_) => self.known = true,
            None => {}
        }
        for n in self.base..self.fresh {
            if acks.done || acks.has(n as u8 & 127) == Some(true) {
                self.got |= 1 << (n - self.base);
            }
        }
        let whole = self.got.trailing_ones();
        self.base += whole as u16;
        self.got = self.got.checked_shr(whole).unwrap_or(0);
        true
    }
}

/// LLC frames on their way down.
pub struct Receiver {
    flow: u8,
    /// Blocks waiting for an earlier one: whether lengths come first, how much data, then the data.
    blocks: [[u8; MOST + 2]; WINDOW as usize],
    /// The next number to read out, and one past the highest seen; bit 0 of `got` = `base` is there.
    base: u8,
    next: u8,
    got: u64,
    last: Option<u8>,
    frame: [u8; FRAME],
    len: usize,
    /// The frame was longer than the room for it.
    spoilt: bool,
}

impl Receiver {
    pub const fn new(flow: u8) -> Self {
        Self { flow, blocks: [[0; MOST + 2]; WINDOW as usize], base: 0, next: 0, got: 0, last: None, frame: [0; FRAME], len: 0, spoilt: false }
    }
    pub fn done(&self) -> bool {
        self.last.is_some_and(|l| self.base == (l + 1) & 127)
    }
    pub fn acks(&self) -> Acks {
        let ahead = self.next.wrapping_sub(self.base) & 127;
        // everything before `base` was received
        let bitmap = (0..WINDOW).filter(|&back| back >= ahead || self.got >> (ahead - 1 - back) & 1 == 1).fold(0, |m, back| m | 1 << back);
        Acks { done: self.done(), next: self.next, bitmap }
    }
    /// Takes a block and hands out the frames it completes.
    pub fn take(&mut self, block: &Down, mut frame: impl FnMut(&[u8])) {
        let Down::Data { flow, number, last, rest, ends } = *block else { return };
        let ahead = number.wrapping_sub(self.base) & 127;
        if flow != self.flow || ahead >= WINDOW || rest.len() > MOST {
            return;
        }
        let slot = &mut self.blocks[(number % WINDOW) as usize];
        (slot[0], slot[1]) = (ends as u8, rest.len() as u8);
        slot[2..2 + rest.len()].copy_from_slice(rest);
        self.got |= 1 << ahead;
        if last {
            self.last = Some(number);
        }
        if ahead >= self.next.wrapping_sub(self.base) & 127 {
            self.next = (number + 1) & 127;
        }
        while self.got & 1 == 1 {
            let b = self.blocks[(self.base % WINDOW) as usize];
            self.read(b[0] == 1, &b[2..2 + b[1] as usize], self.last == Some(self.base), &mut frame);
            self.got >>= 1;
            self.base = (self.base + 1) & 127;
        }
    }
    fn read(&mut self, lengths: bool, b: &[u8], last: bool, frame: &mut impl FnMut(&[u8])) {
        let mut data = if lengths { b.iter().position(|l| l & 1 == 1).map_or(b.len(), |n| n + 1) } else { 0 };
        for l in &b[..data] {
            let (len, more) = ((l >> 2) as usize, l & 2 != 0);
            if len == 0 {
                // the frame fills the block and goes on in the next one
                break;
            }
            let end = (data + len).min(b.len());
            self.add(&b[data..end]);
            self.finish(frame);
            data = end;
            if !more {
                return;
            }
        }
        self.add(&b[data..]);
        if last {
            self.finish(frame);
        }
    }
    fn add(&mut self, b: &[u8]) {
        match self.frame.get_mut(self.len..self.len + b.len()) {
            Some(to) => {
                to.copy_from_slice(b);
                self.len += b.len();
            }
            None => self.spoilt = true,
        }
    }
    fn finish(&mut self, frame: &mut impl FnMut(&[u8])) {
        if self.len > 0 && !self.spoilt {
            frame(&self.frame[..self.len]);
        }
        (self.len, self.spoilt) = (0, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{vec, vec::Vec};

    const NAME: u32 = 0xc123_4567;

    /// A network's side: keeps the user data of every block, some lost on the way, and confirms now and then.
    fn send(data: &[u8], lost: impl Fn(usize) -> bool) -> Vec<u8> {
        let mut up = Up::new(data, 5, NAME, 6).unwrap();
        let mut have: Vec<Option<Vec<u8>>> = vec![None; 200];
        let (mut sent, mut last) = (0, None);
        while !up.done() {
            sent += 1;
            assert!(sent < 1000);
            let b = up.next().unwrap();
            assert_eq!(b[1] >> 1, 5);
            // the number as the window has it
            let n = (up.base..up.fresh).find(|n| (*n & 127) as u8 == b[2] >> 1).unwrap() as usize;
            if !lost(sent) {
                let mut rest = &b[3..];
                let short = (b[2] & 1 == 0).then(|| (rest[0] >> 2) as usize);
                rest = &rest[short.is_some() as usize..];
                if b[1] & 1 == 1 {
                    assert_eq!(rest[..4], NAME.to_be_bytes());
                    rest = &rest[4..];
                }
                let piece = rest[..short.unwrap_or(rest.len())].to_vec();
                assert!(have[n].as_ref().is_none_or(|h| *h == piece));
                have[n] = Some(piece);
                match b[0] >> 2 & 15 {
                    15 => {}
                    // the promised number of blocks never changes
                    c => assert_eq!(*last.get_or_insert(n + c as usize), n + c as usize),
                }
            }
            let next = have.iter().rposition(|h| h.is_some()).map_or(0, |n| n + 1);
            let whole = last.is_some_and(|l| have[..=l].iter().all(|h| h.is_some()));
            if sent % 9 == 0 || whole {
                let bitmap = (0..64.min(next)).filter(|b| have[next - 1 - b].is_some()).fold(0, |m, b| m | 1u64 << b);
                assert!(up.acks(&Acks { done: whole, next: next as u8 & 127, bitmap }, Some(NAME)));
            }
        }
        have.into_iter().flatten().flatten().collect()
    }

    #[test]
    fn a_frame_goes_up_through_losses() {
        let data: Vec<u8> = (0..FRAME).map(|n| (n * 7 + n / 251) as u8).collect();
        for len in [1, 15, 16, 17, 31, 32, 33, 48, 100, 112, 113, 160, 500, 1279, 1280, FRAME] {
            for lost in [|_| false, |n| n % 5 == 2, |n| n % 3 != 0] as [fn(usize) -> bool; 3] {
                assert_eq!(send(&data[..len], lost), data[..len], "{len}");
            }
        }
        assert!(Up::new(&[], 0, 0, 6).is_none() && Up::new(&[0; FRAME + 1], 0, 0, 6).is_none());
    }

    #[test]
    fn another_phone_may_win() {
        let mut up = Up::new(&[1, 2, 3], 5, NAME, 6).unwrap();
        let first = up.next().unwrap();
        assert_eq!(first[..11], [0, 11, 0, 13, 0xc1, 0x23, 0x45, 0x67, 1, 2, 3]);
        assert_eq!(up.next(), Some(first));
        assert!(!up.acks(&Acks { done: true, ..Acks::default() }, Some(NAME + 1)));
        assert!(!up.done() && !up.known());
    }

    fn down(number: u8, last: bool, lengths: &[u8], data: &[u8]) -> [u8; BLOCK] {
        let mut b = [0x2b; BLOCK];
        b[..3].copy_from_slice(&[7, 9 << 1 | last as u8, number << 1 | lengths.is_empty() as u8]);
        b[3..3 + lengths.len()].copy_from_slice(lengths);
        b[3 + lengths.len()..][..data.len()].copy_from_slice(data);
        b
    }

    #[test]
    fn frames_come_down_in_any_order() {
        let d: Vec<u8> = (0..100).collect();
        // 30 bytes, 5 bytes, then 19 that end with the block (told in the next one: length 0), and 3 more
        let blocks = [
            down(0, false, &[], &d[..20]),
            down(1, false, &[10 << 2 | 2, 5 << 2 | 3], &d[20..38]),
            down(2, false, &[1], &d[38..57]),
            down(3, true, &[3 << 2 | 1], &d[57..60]),
        ];
        let want = [&d[..30], &d[30..35], &d[35..60]];
        for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 3, 0, 2]] {
            let mut r = Receiver::new(9);
            let mut out: Vec<Vec<u8>> = vec![];
            for (i, n) in order.into_iter().enumerate() {
                assert!(!r.done());
                for _ in 0..2 {
                    r.take(&read(&blocks[n]).unwrap(), |f| out.push(f.to_vec()));
                }
                if i == 0 && n == 3 {
                    let a = r.acks();
                    assert_eq!((a.next, a.bitmap & 15, a.has(3), a.has(2)), (4, 1, Some(true), Some(false)));
                }
            }
            assert!(r.done() && r.acks().done);
            assert_eq!(out, want);
        }
        // a last block that is full ends the frame too; another flow is not ours
        let mut r = Receiver::new(9);
        let mut n = 0;
        r.take(&read(&down(0, true, &[], &d[..20])).unwrap(), |f| n = f.len());
        assert_eq!(n, 20);
        let mut r = Receiver::new(8);
        r.take(&read(&blocks[0]).unwrap(), |_| panic!());
        assert_eq!(r.next, 0);
    }

    #[test]
    fn reads_and_writes_control_blocks() {
        let mut w = Writer::new(0b00_1001);
        // page mode, 00, flow, no EGPRS, coding, all there, 3 expected next, blocks 0 and 2
        for (v, n) in [(0, 2), (0, 2), (5, 5), (0, 1), (0, 2), (0, 1), (3, 7), (0, 32), (5, 32), (1, 1), (NAME, 32)] {
            w.put(v, n);
        }
        // answer wanted 13 frames on, turn 6
        w.block[0] = 0x4e;
        assert_eq!(header(&w.block), Header { turn: 6, answer: Some(13) });
        let acks = Acks { done: false, next: 3, bitmap: 5 };
        assert_eq!(read(&w.block), Some(Down::Control(Control::Acks { flow: 5, acks, name: Some(NAME) })));
        assert_eq!([0, 1, 2, 3].map(|n| acks.has(n)), [Some(true), Some(false), Some(true), None]);
        // the same behind the longer header, with and without a flow in it, and as the first of two blocks
        for (head, whole) in [(&[0x86, 0x02][..], true), (&[0x86, 0x03, 0x0a], true), (&[0x86, 0x00], false)] {
            let mut b = [0x2b; BLOCK];
            b[..head.len()].copy_from_slice(head);
            b[head.len()..].copy_from_slice(&w.block[1..][..BLOCK - head.len()]);
            assert_eq!(read(&b).is_some_and(|d| matches!(d, Down::Control(Control::Acks { flow: 5, name: Some(NAME), .. }))), whole);
        }
        // "all received" and the filling behind it
        assert_eq!(control_ack(NAME)[..7], [0x40, 0x07, 0x04, 0x8d, 0x15, 0x9f, 0x2b]);
        let b = down_ack(9, &Acks { done: true, next: 4, bitmap: 1 }, None);
        let mut r = Bits::new(&b[1..]);
        assert_eq!([6, 5, 1, 7, 32, 32, 1].map(|n| r.take(n)), [2, 9, 1, 4, 0, 1, 0]);
    }

    #[test]
    fn a_poll_as_the_network_sent_it() {
        for (byte, flow) in [(0x5a, 13), (0x46, 3)] {
            let mut b = [0x2b; BLOCK];
            b[..3].copy_from_slice(&[0x48, 0x10, byte]);
            assert_eq!(read(&b), Some(Down::Control(Control::Poll { to: To::Down(flow), block: false })));
            assert_eq!(header(&b).answer, Some(13));
        }
    }

    #[test]
    fn survives_any_block() {
        let mut x = 1u32;
        let mut r = Receiver::new(3);
        for _ in 0..50_000 {
            let mut b: [u8; BLOCK] = core::array::from_fn(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            });
            b[1] = b[1] & 1 | 3 << 1;
            header(&b);
            if let Some(d) = read(&b) {
                r.take(&d, |f| assert!(f.len() <= FRAME));
                r.acks();
            }
        }
    }

    #[test]
    fn an_order_to_receive() {
        let mut w = Writer::new(0b00_0010);
        for (v, n) in [(0, 2), (0, 1), (2, 2), (NAME, 32), (0, 1), (1, 2), (0, 1), (0, 1), (0x10, 8), (1, 1), (3, 6), (0, 1), (0, 1), (1, 1), (5, 3), (0, 2), (32, 10), (1, 1), (9, 5)] {
            w.put(v, n);
        }
        w.block[0] = 0x40;
        let Some(Down::Control(Control::Receive(o))) = read(&w.block) else { panic!() };
        assert_eq!((o.to, o.slots, o.advance, o.fixed, o.elsewhere, o.flow), (To::Name(NAME), 0x10, Some(3), Some((5, 32)), false, Some(9)));
    }

    #[test]
    fn open_blocks() {
        let data = [7; 50];
        let mut up = Up::new(&data, 5, NAME, 6).unwrap();
        let b = up.next().unwrap();
        assert!(up.open(&b));
        assert!(up.acks(&Acks { done: false, next: 1, bitmap: 1 }, Some(NAME)) && !up.open(&b));
    }
    #[test]
    fn reads_leave_to_send() {
        // power told: flow 9, turn 5 and gamma 12 in slot 2
        let mut w = Writer::new(0b00_1010);
        for (v, n) in [(0, 2), (0, 1), (1, 2), (7, 5), (0, 1), (0, 2), (1, 1), (1, 1), (33, 6), (0, 1), (0, 1), (1, 2), (0, 1), (0, 1), (0, 1), (1, 1), (9, 5), (0, 1), (0, 1), (1, 1), (6, 4), (0, 2), (1, 1), (5, 3), (12, 5), (0, 5)] {
            w.put(v, n);
        }
        let Some(Down::Control(Control::Send(g))) = read(&w.block) else { panic!() };
        assert_eq!((g.to, g.advance, g.fixed, g.four, g.flow, g.alpha), (To::Down(7), Some(33), None, false, Some(9), Some(6)));
        assert_eq!(g.turns, [None, None, Some((5, Some(12))), None, None, None, None, None]);
        // by name, with a frequency, a start and no power
        let mut w = Writer::new(0b00_1010);
        for (v, n) in [(0, 2), (0, 1), (2, 2), (0xc123_4567, 32), (0, 1), (0, 2), (1, 1), (0, 1), (0, 1), (1, 1), (3, 3), (0, 2), (32, 10), (1, 2), (0, 1), (0, 1), (1, 1), (1, 1), (4, 5), (0, 1), (1, 1), (0, 1), (3, 5), (40, 6), (7, 5), (0, 1), (0, 6), (1, 1), (2, 3), (0, 1)] {
            w.put(v, n);
        }
        let Some(Down::Control(Control::Send(g))) = read(&w.block) else { panic!() };
        assert_eq!((g.to, g.fixed, g.four, g.flow, g.start), (To::Name(0xc123_4567), Some((3, 32)), true, Some(4), Some((3, 40, 7))));
        assert_eq!(g.turns[6], Some((2, None)));
    }
    #[test]
    fn asks_to_send_along_with_the_report() {
        let b = down_ack(9, &Acks { done: false, next: 4, bitmap: 15 }, Some(0));
        let mut r = Bits::new(&b[1..]);
        assert_eq!((r.take(6), r.take(5), r.flag(), r.take(7)), (2, 9, false, 4));
        r.take(64);
        assert_eq!((r.flag(), r.take(8), r.take(16)), (true, 1, 0));
    }
}
