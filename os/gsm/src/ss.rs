//! One USSD dialogue (GSM 04.80, 04.90): a code such as *111# goes out, the network answers with a text or asks for more.
//! Messages only; the connection under it takes `message` and hands over what comes.
use crate::gsm7;
use crate::tpdu::{alphabet, Alphabet};

const SERVICES: u8 = 0x0b;
const HYPERFRAME: u32 = 0x29_7000;
/// The longest text, in bytes (GSM 03.38, 5).
pub const TEXT: usize = 160;
/// Room for any message of ours.
pub const MESSAGE: usize = 200;
/// Message types.
const RELEASE: u8 = 0x2a;
const FACILITY: u8 = 0x3a;
const REGISTER: u8 = 0x3b;
/// Operations: ours, the network's question, its notice.
const PROCESS: u8 = 59;
const REQUEST: u8 = 60;
const NOTIFY: u8 = 61;
/// Tags of the components.
const INVOKE: u8 = 0xa1;
const RESULT: u8 = 0xa2;
const ERROR: u8 = 0xa3;
const REJECT: u8 = 0xa4;
const INTEGER: u8 = 2;
const OCTETS: u8 = 4;
const SEQUENCE: u8 = 0x30;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// The network has not taken the connection yet.
    Waiting,
    /// It works on what we sent.
    Asked,
    /// It shows a text and waits for the user's answer.
    Menu,
    /// The end, with its last text if there was one.
    Done,
    /// It said no; the error of GSM 04.80, 3.6.6, 0 = none given.
    Refused(u8),
    /// No answer in time.
    Silent,
    /// The user stopped it, or the connection broke.
    Stopped,
}

pub struct Dialogue {
    /// First byte of our messages: transaction and protocol.
    id: u8,
    pub phase: Phase,
    /// Counts the texts that came.
    pub texts: u8,
    /// The number of the network's question.
    question: u8,
    text: [u8; TEXT],
    len: u8,
    dcs: u8,
    out: [u8; MESSAGE],
    out_len: u8,
    /// Say goodbye after `out`.
    release: bool,
    timed: (Phase, u32),
}

/// One element: its tag, its value and what follows.
fn element(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&[tag, len], rest) = b.split_first_chunk()?;
    let (len, rest) = match len {
        0..=0x7f => (len as usize, rest),
        0x81 => (*rest.first()? as usize, &rest[1..]),
        _ => return None,
    };
    Some((tag, rest.get(..len)?, &rest[len..]))
}
fn tagged(b: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    element(b).filter(|e| e.0 == tag).map(|e| (e.1, e.2))
}
/// The components in a message from byte `at` on, among elements with one-byte lengths.
fn facility(m: &[u8], mut at: usize) -> Option<&[u8]> {
    loop {
        let (id, len) = (*m.get(at)?, *m.get(at + 1)? as usize);
        let value = m.get(at + 2..at + 2 + len)?;
        if id == 0x1c {
            return Some(value);
        }
        at += 2 + len;
    }
}

impl Dialogue {
    /// A code of the user; `None` if it is empty or too long.
    pub fn new(code: &str) -> Option<Self> {
        let mut d = Self::empty(SERVICES);
        d.ask(REGISTER, INVOKE, 1, PROCESS, code)?;
        Some(d)
    }
    fn empty(id: u8) -> Self {
        Dialogue { id, phase: Phase::Waiting, texts: 0, question: 0, text: [0; TEXT], len: 0, dcs: 0, out: [0; MESSAGE], out_len: 0, release: false, timed: (Phase::Waiting, 0) }
    }
    /// A dialogue the network begins, with a notice or a question.
    pub fn offered(m: &[u8]) -> Option<Self> {
        if m.len() < 2 || m[0] & 0x8f != SERVICES || m[1] & 0x3f != REGISTER {
            return None;
        }
        let mut d = Self::empty(m[0] | 0x80);
        d.phase = Phase::Asked;
        d.components(facility(m, 2).unwrap_or(&[]));
        Some(d)
    }
    pub fn over(&self) -> bool {
        !matches!(self.phase, Phase::Waiting | Phase::Asked | Phase::Menu)
    }
    /// The network's last text.
    pub fn text(&self, out: &mut dyn FnMut(char)) {
        let mut b = &self.text[..self.len as usize];
        let mut decoder = gsm7::Decoder::default();
        // 0x10: a language and a line end before the text; 0x11: a language in two bytes, then UCS-2
        let skip = if self.dcs == 0x10 { 3 } else { 0 };
        let ucs2 = self.dcs == 0x11 || self.dcs >> 4 != 1 && self.dcs >> 4 != 0 && alphabet(self.dcs) == Alphabet::Ucs2;
        if ucs2 {
            if self.dcs == 0x11 {
                b = b.get(2..).unwrap_or(&[]);
            }
            let units = b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]));
            char::decode_utf16(units).for_each(|c| out(c.unwrap_or('\u{fffd}')));
        } else if self.dcs >> 4 < 4 || alphabet(self.dcs) == Alphabet::Gsm7 {
            let count = b.len() * 8 / 7;
            // seven spare bits at the end are filled with a line end
            let count = count - (count % 8 == 0 && count > 0 && gsm7::get(b, count - 1) == Some(b'\r')) as usize;
            (skip..count).filter_map(|i| gsm7::get(b, i)).for_each(|s| decoder.push(s, out));
        }
    }
    /// The next message to send, once. The caller puts the sequence bit into its second byte.
    pub fn message(&mut self, to: &mut [u8]) -> Option<usize> {
        if self.phase == Phase::Waiting {
            return None;
        }
        if self.out_len > 0 {
            let n = core::mem::take(&mut self.out_len) as usize;
            to.get_mut(..n)?.copy_from_slice(&self.out[..n]);
            return Some(n);
        }
        if core::mem::take(&mut self.release) {
            to.get_mut(..2)?.copy_from_slice(&[self.id, RELEASE]);
            return Some(2);
        }
        None
    }
    /// The network takes the connection: the code may go.
    pub fn start(&mut self) {
        if self.phase == Phase::Waiting {
            self.phase = Phase::Asked;
        }
    }
    /// The user's answer to a menu; false if it does not fit or nobody asked.
    pub fn answer(&mut self, text: &str) -> bool {
        let ok = self.phase == Phase::Menu && self.ask(FACILITY, RESULT, self.question, REQUEST, text).is_some();
        if ok {
            self.phase = Phase::Asked;
        }
        ok
    }
    /// The user has enough. Before `start` the caller has to give up the connection itself.
    pub fn stop(&mut self) {
        self.end(Phase::Stopped);
    }
    fn end(&mut self, how: Phase) {
        if !self.over() {
            self.release = self.phase != Phase::Waiting;
            if !self.release {
                // the code must not go any more
                self.out_len = 0;
            }
            self.phase = how;
        }
    }
    /// The connection ended under it.
    pub fn cut(&mut self) {
        if !self.over() {
            self.phase = Phase::Stopped;
        }
        (self.out_len, self.release) = (0, false);
    }
    /// A message of the network with this protocol.
    pub fn receive(&mut self, m: &[u8]) {
        if m.len() < 2 || m[0] ^ 0x80 != self.id || self.over() {
            return;
        }
        match m[1] & 0x3f {
            FACILITY => {
                if let Some(c) = m.get(2).and_then(|&n| m.get(3..3 + n as usize)) {
                    self.components(c);
                }
            }
            RELEASE => {
                self.components(facility(m, 2).unwrap_or(&[]));
                // a notice may have been all of it; a question can no longer be answered
                self.phase = match self.phase {
                    Phase::Asked | Phase::Menu if self.len > 0 => Phase::Done,
                    Phase::Asked | Phase::Menu | Phase::Waiting => Phase::Refused(0),
                    p => p,
                };
                (self.out_len, self.release) = (0, false);
            }
            _ => {}
        }
    }
    fn components(&mut self, mut c: &[u8]) {
        while let Some((tag, body, rest)) = element(c) {
            self.component(tag, body);
            c = rest;
        }
    }
    fn component(&mut self, tag: u8, body: &[u8]) -> Option<()> {
        let (id, mut b) = tagged(body, INTEGER)?;
        let id = *id.first()?;
        match tag {
            RESULT if id == 1 => {
                if let Some((op, arg)) = tagged(b, SEQUENCE).and_then(|s| tagged(s.0, INTEGER)) {
                    if op == [PROCESS] {
                        self.keep(arg);
                    }
                }
                self.end(Phase::Done);
            }
            ERROR => self.end(Phase::Refused(tagged(b, INTEGER)?.0.first().copied()?)),
            REJECT => self.end(Phase::Refused(0)),
            INVOKE => {
                // the number of a linked operation
                if let Some((_, rest)) = tagged(b, 0x80) {
                    b = rest;
                }
                let (op, arg) = tagged(b, INTEGER)?;
                match *op.first()? {
                    REQUEST => {
                        self.keep(arg);
                        self.question = id;
                        self.phase = Phase::Menu;
                    }
                    NOTIFY => {
                        self.keep(arg);
                        self.put(&[self.id, FACILITY, 5, RESULT, 3, INTEGER, 1, id]);
                    }
                    // unknown operation
                    _ => self.put(&[self.id, FACILITY, 8, REJECT, 6, INTEGER, 1, id, 0x81, 1, 1]),
                }
            }
            _ => {}
        }
        Some(())
    }
    /// Remember a text of the network.
    fn keep(&mut self, arg: &[u8]) -> Option<()> {
        let (dcs, rest) = tagged(tagged(arg, SEQUENCE)?.0, OCTETS)?;
        let (text, _) = tagged(rest, OCTETS)?;
        self.dcs = *dcs.first()?;
        let n = text.len().min(TEXT);
        self.text[..n].copy_from_slice(&text[..n]);
        self.len = n as u8;
        self.texts = self.texts.wrapping_add(1);
        Some(())
    }
    fn put(&mut self, m: &[u8]) {
        self.out[..m.len()].copy_from_slice(m);
        self.out_len = m.len() as u8;
    }
    /// Build a message with a text of ours: the packed alphabet if it has all the characters, UCS-2 otherwise.
    fn ask(&mut self, kind: u8, tag: u8, id: u8, op: u8, text: &str) -> Option<()> {
        let (mut t, mut septets) = ([0u8; TEXT], 0);
        let plain = text.chars().all(|c| gsm7::encode(c).is_some());
        let n = if plain {
            for c in text.chars() {
                let (s, k) = gsm7::encode(c)?;
                for &s in &s[..k] {
                    if septets == TEXT * 8 / 7 {
                        return None;
                    }
                    gsm7::put(&mut t, septets, s);
                    septets += 1;
                }
            }
            if septets % 8 == 7 {
                gsm7::put(&mut t, septets, b'\r');
            }
            (septets * 7).div_ceil(8)
        } else {
            let mut n = 0;
            for u in text.encode_utf16() {
                t.get_mut(n..n + 2)?.copy_from_slice(&u.to_be_bytes());
                n += 2;
            }
            n
        };
        if n == 0 {
            return None;
        }
        // from the inside out: each wrap puts a tag and a length in front
        let mut b = [0u8; MESSAGE];
        let mut at = b.len() - n;
        b[at..].copy_from_slice(&t[..n]);
        let end = b.len();
        let mut front = |bytes: &[u8], wrap: bool| {
            if wrap {
                let len = end - at;
                at -= 1;
                b[at] = len as u8;
                if len > 0x7f && bytes != [0x1c] && bytes != [kind] {
                    at -= 1;
                    b[at] = 0x81;
                }
            }
            at -= bytes.len();
            b[at..at + bytes.len()].copy_from_slice(bytes);
        };
        front(&[OCTETS], true);
        front(&[OCTETS, 1, if plain { 0x0f } else { 0x48 }], false);
        front(&[SEQUENCE], true);
        front(&[INTEGER, 1, op], false);
        if tag == RESULT {
            front(&[SEQUENCE], true);
        }
        front(&[INTEGER, 1, id], false);
        front(&[tag], true);
        if kind == REGISTER {
            front(&[0x1c], true);
            front(&[self.id, kind], false);
        } else {
            front(&[kind], true);
            front(&[self.id], false);
        }
        let len = end - at;
        self.out[..len].copy_from_slice(&b[at..]);
        if kind == REGISTER {
            // we understand the second phase of the services
            self.out[len..len + 3].copy_from_slice(&[0x7f, 1, 0]);
        }
        self.out_len = (len + if kind == REGISTER { 3 } else { 0 }) as u8;
        Some(())
    }
    /// Call once for every frame: nothing waits for ever.
    pub fn clock(&mut self, frame: u32) {
        if self.timed.0 != self.phase || self.timed.1 == 0 {
            self.timed = (self.phase, frame.max(1));
        }
        let seconds = match self.phase {
            Phase::Waiting => 30,
            Phase::Asked => 60,
            // the user reads and types
            Phase::Menu => 300,
            _ => return,
        };
        if frame != 0 && (frame + HYPERFRAME - self.timed.1) % HYPERFRAME > seconds * 1000 * 13 / 60 {
            self.end(Phase::Silent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{string::String, vec, vec::Vec};

    fn sent(d: &mut Dialogue) -> Vec<u8> {
        let mut b = [0; 251];
        d.message(&mut b).map_or(vec![], |n| b[..n].to_vec())
    }
    fn text(d: &Dialogue) -> String {
        let mut s = String::new();
        d.text(&mut |c| s.push(c));
        s
    }
    fn wrap(tag: u8, body: &[u8]) -> Vec<u8> {
        let mut v = vec![tag];
        if body.len() > 127 {
            v.push(0x81);
        }
        v.push(body.len() as u8);
        v.extend(body);
        v
    }
    /// What the network says: operation, coding, text.
    fn said(tag: u8, id: u8, op: u8, dcs: u8, t: &[u8]) -> Vec<u8> {
        let arg = wrap(SEQUENCE, &[&[OCTETS, 1, dcs][..], &wrap(OCTETS, t)].concat());
        let op = [&[INTEGER, 1, op][..], &arg].concat();
        let op = if tag == RESULT { wrap(SEQUENCE, &op) } else { op };
        wrap(tag, &[&[INTEGER, 1, id][..], &op].concat())
    }
    fn message(kind: u8, c: &[u8]) -> Vec<u8> {
        let head = if kind == FACILITY { vec![0x8b, kind, c.len() as u8] } else { vec![0x8b, kind, 0x1c, c.len() as u8] };
        [head, c.to_vec()].concat()
    }
    fn asked(code: &str) -> Dialogue {
        let mut d = Dialogue::new(code).unwrap();
        assert!(sent(&mut d).is_empty(), "not before the network agrees");
        d.start();
        assert!(!sent(&mut d).is_empty());
        d
    }

    #[test]
    fn a_code_and_its_answer() {
        let mut d = Dialogue::new("*100#").unwrap();
        d.start();
        let m = sent(&mut d);
        assert_eq!(m[..19], [0x0b, 0x3b, 0x1c, 0x14, 0xa1, 0x12, 2, 1, 1, 2, 1, 0x3b, 0x30, 0x0a, 4, 1, 0x0f, 4, 5]);
        assert_eq!(m[24..], [0x7f, 1, 0]);
        assert_eq!((0..5).map(|i| gsm7::get(&m[19..24], i).unwrap()).collect::<Vec<_>>(), b"*100#");
        // Cyrillic, longer than 127 bytes
        let long = "Баланс 12.50 грн. ".repeat(4);
        let bytes: Vec<u8> = long.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        d.receive(&message(RELEASE, &said(RESULT, 1, PROCESS, 0x48, &bytes)));
        assert_eq!((d.phase, text(&d)), (Phase::Done, long));
        assert!(sent(&mut d).is_empty());
    }

    #[test]
    fn a_menu_is_answered() {
        let mut d = asked("*111#");
        d.receive(&message(FACILITY, &said(INVOKE, 7, REQUEST, 0x0f, &[0x31])));
        assert_eq!((d.phase, text(&d)), (Phase::Menu, "1".into()));
        assert!(!d.answer(""));
        assert!(d.answer("2") && !d.answer("3"));
        assert_eq!(sent(&mut d), [0x0b, 0x3a, 0x12, 0xa2, 0x10, 2, 1, 7, 0x30, 0x0b, 2, 1, 0x3c, 0x30, 6, 4, 1, 0x0f, 4, 1, 0x32]);
        // the answer without an end of the network's own
        d.receive(&message(FACILITY, &said(RESULT, 1, PROCESS, 0x0f, &[0x35])));
        assert_eq!((d.phase, text(&d), sent(&mut d)), (Phase::Done, "5".into(), vec![0x0b, 0x2a]));
        // left by the user
        let mut d = asked("*111#");
        d.receive(&message(FACILITY, &said(INVOKE, 7, REQUEST, 0x0f, &[0x31])));
        d.stop();
        assert_eq!((d.phase, sent(&mut d)), (Phase::Stopped, vec![0x0b, 0x2a]));
    }

    #[test]
    fn refused_and_silent() {
        let mut d = asked("*9#");
        d.receive(&message(RELEASE, &[ERROR, 6, 2, 1, 1, 2, 1, 72]));
        assert_eq!(d.phase, Phase::Refused(72));
        let mut d = asked("*9#");
        d.receive(&[0x8b, RELEASE, 8, 2, 0xe0, 0x90]);
        assert_eq!(d.phase, Phase::Refused(0));
        let mut d = asked("*9#");
        (1..=13_001).for_each(|f| d.clock(f));
        assert_eq!(d.phase, Phase::Asked);
        d.clock(13_002);
        assert_eq!((d.phase, sent(&mut d)), (Phase::Silent, vec![0x0b, 0x2a]));
    }

    #[test]
    fn the_network_begins() {
        let mut m = message(REGISTER, &said(INVOKE, 3, NOTIFY, 0x0f, &[0x31]));
        m[0] = 0x0b;
        let mut d = Dialogue::offered(&m).unwrap();
        assert_eq!((text(&d), sent(&mut d)), ("1".into(), vec![0x8b, 0x3a, 5, 0xa2, 3, 2, 1, 3]));
        d.receive(&[0x0b, RELEASE]);
        assert_eq!(d.phase, Phase::Done);
    }

    #[test]
    fn broken_messages_and_lengths() {
        let m = message(FACILITY, &said(INVOKE, 7, REQUEST, 0x48, &[4; 140]));
        for n in 0..m.len() {
            let mut d = asked("*1#");
            d.receive(&m[..n]);
            let mut b = m[..n].to_vec();
            if n > 3 {
                b[2] = (n - 3) as u8;
            }
            d.receive(&b);
            text(&d);
        }
        for n in 1..200 {
            let code = "1".repeat(n);
            assert_eq!(Dialogue::new(&code).is_some(), n <= TEXT * 8 / 7, "{n}");
            assert_eq!(Dialogue::new(&"я".repeat(n)).is_some(), n <= TEXT / 2, "{n}");
        }
        // seven septets leave room for one more: a line end goes there and is not shown
        let mut d = asked("*1#");
        let mut t = [0; 7];
        (0..7).for_each(|i| gsm7::put(&mut t, i, b'1'));
        gsm7::put(&mut t, 7, b'\r');
        d.receive(&message(FACILITY, &said(INVOKE, 7, REQUEST, 0x0f, &t)));
        assert_eq!(text(&d), "1111111");
    }
}
