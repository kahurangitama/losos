//! One call (GSM 04.08, 5 and 9.3): the messages between the phone and the network from the dialled number to the end.
//! Messages only; `register::Connection` carries them. The phone offers plain full rate speech.
use crate::bcd::Digits;
use crate::tpdu::Address;

const CALLS: u8 = 3;
const HYPERFRAME: u32 = 0x29_7000;
/// Only full rate, speech, GSM coding (GSM 04.08, 10.5.4.5).
const SPEECH: [u8; 3] = [4, 1, 0xa0];
/// Causes (GSM 04.08, annex H).
pub const NORMAL: u8 = 16;
pub const BUSY: u8 = 17;
pub const REJECTED: u8 = 21;
const TIMER: u8 = 102;
const WRONG_CALL: u8 = 81;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// The network has not taken the connection yet.
    Waiting,
    /// Our number is on its way; then the network works on it; then it rings there.
    Dialling,
    Proceeding,
    Ringing,
    /// Somebody calls us; we took the call, the network has not confirmed it.
    Incoming,
    Answering,
    Active,
    /// Our end of the call went out.
    Ending,
    Over,
}

/// Queues a message: its first byte, its type, the rest.
pub type Say<'a> = &'a mut dyn FnMut(u8, u8, &[&[u8]]);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Call {
    /// First byte of our messages: transaction and protocol.
    id: u8,
    pub phase: Phase,
    /// The other side; None = it does not say.
    pub number: Option<Address>,
    /// Why it ended; 0 = not yet, or unknown.
    pub cause: u8,
    /// The phase the clock runs for, and since when.
    timed: (Phase, u32),
    tones: Tones,
}

/// Keys whose tones go out one after another: start, its answer, stop, its answer, the next (GSM 04.08, 5.5.7).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Tones {
    keys: [u8; 16],
    len: u8,
    /// Frames since the first of them went out; 0 = none is on its way.
    waited: u16,
}
/// Frames to wait for an answer about a tone: 10 s.
const TONE_WAIT: u16 = 2167;

fn cause(c: u8) -> [u8; 3] {
    // from the user, GSM coding
    [2, 0xe0, 0x80 | c]
}

/// The element `id` with a length among those from `at` on.
fn element(m: &[u8], mut at: usize, id: u8) -> Option<&[u8]> {
    while let Some(&i) = m.get(at) {
        at += match i {
            0x80.. => 1,
            // signal
            0x34 => 2,
            _ => {
                let end = at + 2 + *m.get(at + 1)? as usize;
                if i == id {
                    return m.get(at + 2..end);
                }
                end - at
            }
        };
    }
    None
}

/// The value of a cause element.
fn read_cause(e: &[u8]) -> u8 {
    // the second byte is there when the first has no end mark
    let at = if e.first().is_some_and(|b| b & 0x80 == 0) { 2 } else { 1 };
    e.get(at).map_or(0, |c| c & 0x7f)
}

impl Call {
    /// A call to a number, at most 20 digits.
    pub fn to(number: Address) -> Self {
        Call { id: CALLS, phase: Phase::Waiting, number: Some(number), cause: 0, timed: (Phase::Waiting, 0), tones: Tones::default() }
    }
    /// The call a message of the network offers; it is confirmed and rings.
    pub fn offered(m: &[u8], say: Say) -> Option<Self> {
        if !Self::is_offer(m) {
            return None;
        }
        let number = element(m, 2, 0x5c).and_then(|e| {
            let digits = e.get(if e.first()? & 0x80 == 0 { 2.. } else { 1.. })?;
            Some(Address { digits: Digits::unpack(digits), kind: e[0] | 0x80 })
        });
        let number = number.filter(|n| !n.digits.is_empty());
        let id = m[0] | 0x80;
        say(id, 8, &[&SPEECH]);
        say(id, 1, &[]);
        Some(Call { id, phase: Phase::Incoming, number, cause: 0, timed: (Phase::Waiting, 0), tones: Tones::default() })
    }
    fn is_offer(m: &[u8]) -> bool {
        m.len() >= 2 && m[0] & 0x8f == CALLS && m[1] & 0x3f == 5
    }
    /// Answer to a message of a call that is not this one: a second call is told that we are busy.
    pub fn refuse(m: &[u8], say: Say) {
        if m.len() >= 2 && m[1] & 0x3f != 0x2a {
            let why = if Self::is_offer(m) { BUSY } else { WRONG_CALL };
            say(m[0] ^ 0x80, 0x2a, &[&[8], &cause(why)]);
        }
    }
    pub fn over(&self) -> bool {
        self.phase == Phase::Over
    }
    /// Whether voices are to be heard: from the connection on, before it only what the network plays.
    pub fn speaks(&self) -> bool {
        matches!(self.phase, Phase::Proceeding | Phase::Ringing | Phase::Answering | Phase::Active)
    }
    /// The network takes the connection: send the number.
    pub fn start(&mut self, say: Say) {
        let (Phase::Waiting, Some(n)) = (self.phase, self.number) else { return };
        let mut packed = [0; 10];
        let len = n.digits.pack(&mut packed).unwrap_or(0);
        self.phase = Phase::Dialling;
        say(self.id, 5, &[&SPEECH, &[0x5e, len as u8 + 1, n.kind], &packed[..len]]);
    }
    pub fn answer(&mut self, say: Say) {
        if self.phase == Phase::Incoming {
            self.phase = Phase::Answering;
            say(self.id, 7, &[]);
        }
    }
    pub fn hang_up(&mut self, say: Say) {
        self.end(if self.phase == Phase::Incoming { REJECTED } else { NORMAL }, say);
    }
    fn end(&mut self, why: u8, say: Say) {
        match self.phase {
            Phase::Ending | Phase::Over => return,
            Phase::Waiting => {
                // nothing to end yet but the request for the service
                self.phase = Phase::Over;
                say(5, 0x23, &[]);
            }
            _ => {
                self.phase = Phase::Ending;
                say(self.id, 0x25, &[&cause(why)]);
            }
        }
        self.cause = why;
    }
    /// The connection ended under the call, or was refused with a cause of its own.
    pub fn cut(&mut self) {
        self.phase = Phase::Over;
    }
    /// Send the tone of a key (0-9, * and #) into the call, after those that still wait.
    pub fn tone(&mut self, key: u8, say: Say) {
        let t = &mut self.tones;
        if self.phase == Phase::Active && matches!(key, b'0'..=b'9' | b'*' | b'#') && (t.len as usize) < t.keys.len() {
            t.keys[t.len as usize] = key;
            t.len += 1;
            self.next_tone(say);
        }
    }
    fn next_tone(&mut self, say: Say) {
        let t = &mut self.tones;
        if self.phase == Phase::Active && t.waited == 0 && t.len > 0 {
            let key = t.keys[0];
            t.keys.copy_within(1.., 0);
            (t.len, t.waited) = (t.len - 1, 1);
            say(self.id, 0x35, &[&[0x2c, key]]);
        }
    }
    /// A message of the network with this protocol.
    pub fn receive(&mut self, m: &[u8], say: Say) {
        if m.len() < 2 || m[0] ^ 0x80 != self.id {
            return Self::refuse(m, say);
        }
        let ending = matches!(self.phase, Phase::Ending | Phase::Over);
        match m[1] & 0x3f {
            0x02 if self.phase == Phase::Dialling => self.phase = Phase::Proceeding,
            0x01 if matches!(self.phase, Phase::Dialling | Phase::Proceeding) => self.phase = Phase::Ringing,
            0x07 if matches!(self.phase, Phase::Dialling | Phase::Proceeding | Phase::Ringing) => {
                self.phase = Phase::Active;
                say(self.id, 0x0f, &[]);
            }
            0x0f if self.phase == Phase::Answering => self.phase = Phase::Active,
            0x25 if self.phase != Phase::Over => {
                if !ending {
                    self.cause = m.get(3..).map_or(0, read_cause);
                }
                self.phase = Phase::Ending;
                say(self.id, 0x2d, &[&[8], &cause(NORMAL)]);
            }
            kind @ (0x2d | 0x2a) => {
                if !ending {
                    self.cause = element(m, 2, 8).map_or(0, read_cause);
                }
                self.phase = Phase::Over;
                if kind == 0x2d {
                    say(self.id, 0x2a, &[]);
                }
            }
            // the tone lasts from our start to our stop
            0x36 => say(self.id, 0x31, &[]),
            // stopped, or refused
            0x32 | 0x37 => {
                self.tones.waited = 0;
                self.next_tone(say);
            }
            // no other kind of call in the middle of this one
            0x17 => say(self.id, 0x13, &[&SPEECH[1..], &cause(79)]),
            0x34 => say(self.id, 0x3d, &[&cause(30), &[self.state()]]),
            _ => {}
        }
    }
    /// The state's number in the standard, network coding.
    fn state(&self) -> u8 {
        0xc0 | match self.phase {
            Phase::Waiting | Phase::Over => 0,
            Phase::Dialling => 1,
            Phase::Proceeding => 3,
            Phase::Ringing => 4,
            Phase::Incoming => 7,
            Phase::Answering => 8,
            Phase::Active => 10,
            Phase::Ending => 11,
        }
    }
    /// Call once for every frame: nothing waits for ever.
    pub fn clock(&mut self, frame: u32, say: Say) {
        if self.timed.0 != self.phase || self.timed.1 == 0 {
            self.timed = (self.phase, frame.max(1));
        }
        let seconds = match self.phase {
            Phase::Active => {
                if self.tones.waited > 0 {
                    self.tones.waited += 1;
                }
                if self.tones.waited > TONE_WAIT {
                    self.tones.waited = 0;
                    self.next_tone(say);
                }
                return;
            }
            Phase::Over => return,
            Phase::Ringing | Phase::Incoming => 180,
            Phase::Proceeding => 60,
            _ => 30,
        };
        if (frame + HYPERFRAME - self.timed.1) % HYPERFRAME <= seconds * 1000 * 13 / 60 || frame == 0 {
            return;
        }
        if self.phase == Phase::Ending {
            self.phase = Phase::Over;
            say(self.id, 0x2a, &[&[8], &cause(TIMER)]);
        } else {
            self.end(TIMER, say);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn with(f: impl FnOnce(Say)) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        f(&mut |first, kind, rest| {
            let mut m = std::vec![first, kind];
            rest.iter().for_each(|r| m.extend(*r));
            out.push(m);
        });
        out
    }

    #[test]
    fn a_call_out() {
        let mut c = Call::to(Address::new("+10000000001").unwrap());
        assert_eq!(with(|s| c.start(s)), [[3, 5, 4, 1, 0xa0, 0x5e, 7, 0x91, 1, 0, 0, 0, 0, 0xf1]]);
        for (m, phase) in [(2, Phase::Proceeding), (1, Phase::Ringing)] {
            assert!(with(|s| c.receive(&[0x83, m], s)).is_empty());
            assert_eq!(c.phase, phase);
        }
        assert_eq!(with(|s| c.receive(&[0x83, 7], s)), [[3, 0x0f]]);
        assert_eq!(c.phase, Phase::Active);
        // tones, the next one only after the one before
        assert_eq!(with(|s| c.tone(b'5', s)), [[3, 0x35, 0x2c, b'5']]);
        assert!(with(|s| c.tone(b'*', s)).is_empty() && with(|s| c.tone(b'#', s)).is_empty() && with(|s| c.tone(b'a', s)).is_empty());
        assert_eq!(with(|s| c.receive(&[0x83, 0x36, 0x2c, b'5'], s)), [[3, 0x31]]);
        assert_eq!(with(|s| c.receive(&[0x83, 0x32], s)), [[3, 0x35, 0x2c, b'*']]);
        // refused, and one without an answer
        assert_eq!(with(|s| c.receive(&[0x83, 0x37, 8, 2, 0xe0, 0x90], s)), [[3, 0x35, 0x2c, b'#']]);
        with(|s| c.tone(b'0', s));
        assert_eq!(with(|s| (1..=TONE_WAIT as u32).for_each(|f| c.clock(f, s))), [[3, 0x35, 0x2c, b'0']]);
        assert!(with(|s| c.receive(&[0x83, 0x32], s)).is_empty());
        assert_eq!(with(|s| c.hang_up(s)), [[3, 0x25, 2, 0xe0, 0x90]]);
        assert!(with(|s| c.hang_up(s)).is_empty());
        assert_eq!(with(|s| c.receive(&[0x83, 0x2d], s)), [[3, 0x2a]]);
        assert!(c.over() && c.cause == NORMAL);
    }

    #[test]
    fn the_other_side_ends_it() {
        let mut c = Call::to(Address::new("100").unwrap());
        with(|s| c.start(s));
        assert_eq!(with(|s| c.receive(&[0x83, 0x25, 2, 0xe1, 0x91], s)), [[3, 0x2d, 8, 2, 0xe0, 0x90]]);
        with(|s| c.receive(&[0x83, 0x2a], s));
        assert!(c.over() && c.cause == BUSY);
        // refused at once, with the cause behind another element
        let mut c = Call::to(Address::new("100").unwrap());
        with(|s| c.start(s));
        with(|s| c.receive(&[0x83, 0x2a, 0x1c, 1, 0, 8, 3, 0x60, 0x80, 0x81], s));
        assert!(c.over() && c.cause == 1);
    }

    const OFFER: [u8; 15] = [0x13, 5, 4, 1, 0xa0, 0x34, 1, 0x5c, 6, 0x11, 0x81, 1, 0, 0, 0xf1];

    #[test]
    fn a_call_in() {
        let mut call = None;
        assert_eq!(with(|s| call = Call::offered(&OFFER, s)), [&[0x93, 8, 4, 1, 0xa0][..], &[0x93, 1]]);
        let mut c = call.unwrap();
        let n = c.number.unwrap();
        assert!(n.international() && n.digits.as_str() == "1000001");
        assert_eq!(with(|s| c.answer(s)), [[0x93, 7]]);
        with(|s| c.receive(&[0x13, 0x0f], s));
        assert_eq!(c.phase, Phase::Active);
        // a second one meanwhile
        assert_eq!(with(|s| c.receive(&[0x23, 5, 4, 1, 0xa0], s)), [[0xa3, 0x2a, 8, 2, 0xe0, 0x91]]);
        assert_eq!(c.phase, Phase::Active);
        // not taken
        with(|s| call = Call::offered(&OFFER, s));
        assert_eq!(with(|s| call.as_mut().unwrap().hang_up(s)), [[0x93, 0x25, 2, 0xe0, 0x95]]);
        // no number, and broken ones
        assert!(Call::offered(&[3, 5], &mut |_, _, _| ()).unwrap().number.is_none());
        for n in 0..OFFER.len() {
            with(|s| {
                Call::offered(&OFFER[..n], s);
            });
        }
    }

    #[test]
    fn nothing_waits_for_ever() {
        let mut c = Call::to(Address::new("100").unwrap());
        with(|s| c.start(s));
        assert!((1..6500).all(|f| with(|s| c.clock(f, s)).is_empty()));
        assert_eq!(with(|s| c.clock(6502, s)), [[3, 0x25, 2, 0xe0, 0x80 | TIMER]]);
        assert!((6503..13000).all(|f| with(|s| c.clock(f, s)).is_empty()));
        with(|s| c.clock(13_010, s));
        assert!(c.over());
    }
}
