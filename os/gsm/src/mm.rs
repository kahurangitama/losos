//! Making the phone known to the network (GSM 04.08, 4.4 and 9.2): location updating and what the network asks meanwhile.
//! Messages only; the link below is `lapdm`, the key comes from the card.
use crate::bcd::Digits;

const RADIO: u8 = 6;
const MOBILITY: u8 = 5;
/// "No key" in place of a key number.
const NO_KEY: u8 = 7;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Message {
    buf: [u8; 32],
    len: u8,
}
impl Message {
    pub(crate) fn new(parts: &[&[u8]]) -> Self {
        let mut m = Self::default();
        for b in parts.iter().flat_map(|p| p.iter()) {
            if let Some(to) = m.buf.get_mut(m.len as usize) {
                *to = *b;
                m.len += 1;
            }
        }
        m
    }
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }
}

/// Why the phone reports its place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    Moved = 0,
    Periodic = 1,
    SwitchedOn = 2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// Nothing for the caller but the reply, if any.
    Nothing,
    /// Give this to the card and its answer to `Phone::authenticated`.
    Authenticate { key: u8, random: [u8; 16] },
    /// Cipher both ways with A5/n first, then send the reply: it already goes out ciphered (GSM 04.08, 3.4.7.2). None = stay in clear.
    Cipher(Option<u8>),
    Registered,
    /// The network takes the service we asked for.
    Accepted,
    /// Cause (GSM 04.08, annex G). The stored identity and area are gone where the standard says so.
    Refused(u8),
    /// The network ends the connection.
    Release(u8),
}

/// What the phone is to the network. Survives a restart if the caller stores it (on the card).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Phone {
    pub imsi: Digits,
    /// Serial number, 15 digits, and with the software version, 16. None = not told.
    pub imei: Option<Digits>,
    pub imei_version: Option<Digits>,
    /// Temporary identity (TMSI) and the area it holds in, as sent.
    pub temporary: Option<[u8; 4]>,
    pub area: Option<[u8; 5]>,
    pub key: u8,
    /// Abilities (classmark 2). The first byte is also sent alone (classmark 1).
    pub abilities: [u8; 3],
    /// Number of the next message, one bit.
    sequence: bool,
}

/// An identity with its length in front. Digits: type 1 = IMSI, 2 = IMEI, 3 = IMEI with version.
pub(crate) fn identity(digits: &Digits, kind: u8) -> ([u8; 10], usize) {
    let mut b = [0xff; 10];
    let mut packed = [0xff; 10];
    let s = digits.as_str().as_bytes();
    let n = s.len().min(17);
    for (i, d) in s[..n].iter().enumerate() {
        let (at, v) = ((i + 1) / 2, d & 15);
        packed[at] = if i % 2 == 0 { packed[at] & 15 | v << 4 } else { packed[at] & 0xf0 | v };
    }
    packed[0] = packed[0] & 0xf0 | (n as u8 & 1) << 3 | kind;
    let len = n / 2 + 1;
    b[0] = len as u8;
    b[1..1 + len].copy_from_slice(&packed[..len]);
    (b, len + 1)
}

impl Phone {
    pub fn new(imsi: Digits) -> Self {
        // phase 2, early classmark, A5/1, 2 W at 900 MHz; short messages can be received; no A5/2, A5/3, no classmark 3
        Self { imsi, imei: None, imei_version: None, temporary: None, area: None, key: NO_KEY, abilities: [0x33, 0x18, 0], sequence: false }
    }
    /// Whether an identity in a message (without its length) names this phone.
    pub fn is(&self, i: &[u8]) -> bool {
        match i.first().map(|b| b & 7) {
            Some(4) => i.len() == 5 && self.temporary.is_some_and(|t| i[1..] == t),
            Some(1) => {
                let (b, n) = identity(&self.imsi, 1);
                i == &b[1..n]
            }
            _ => false,
        }
    }
    /// The temporary identity if there is one, else the card's number.
    fn best(&self) -> ([u8; 10], usize) {
        match self.temporary {
            Some([a, b, c, d]) => ([5, 0xf4, a, b, c, d, 0, 0, 0, 0], 6),
            None => identity(&self.imsi, 1),
        }
    }
    fn mobility(&mut self, kind: u8, rest: &[&[u8]]) -> Message {
        self.numbered(MOBILITY, kind, rest)
    }
    /// The number of the next message, in its place in the second byte.
    pub fn number(&mut self) -> u8 {
        self.sequence = !self.sequence;
        (!self.sequence as u8) << 6
    }
    /// A message with a number, which calls and mobility messages share (GSM 04.07, 11.2.3.2.3).
    pub fn numbered(&mut self, first: u8, kind: u8, rest: &[&[u8]]) -> Message {
        let mut m = Message::new(&[&[first, kind | self.number()]]);
        for part in rest {
            m = Message::new(&[m.bytes(), part]);
        }
        m
    }

    /// First message of a new connection: report where the phone is.
    pub fn location_update(&mut self, reason: Reason) -> Message {
        self.sequence = false;
        let (id, n) = self.best();
        // an area that does not exist when none is known
        let area = self.area.unwrap_or([0x00, 0xf1, 0x10, 0xff, 0xfe]);
        let first = self.abilities[0];
        self.mobility(8, &[&[self.key << 4 | reason as u8], &area, &[first], &id[..n]])
    }
    /// The only message of a new connection: the phone is being switched off (IMSI detach, GSM 04.08, 9.2.12).
    pub fn leaving(&mut self) -> Message {
        self.sequence = false;
        let (id, n) = self.best();
        let first = self.abilities[0];
        self.mobility(1, &[&[first], &id[..n]])
    }
    /// First message of a new connection: we want to send a short message (GSM 04.08, 9.2.9).
    pub fn short_message(&mut self) -> Message {
        self.service(4)
    }
    /// First message of a new connection: we want to call somebody.
    pub fn call(&mut self) -> Message {
        self.service(1)
    }
    /// First message of a new connection: we want to use a service of the network (supplementary services).
    pub fn services(&mut self) -> Message {
        self.service(8)
    }
    fn service(&mut self, kind: u8) -> Message {
        self.sequence = false;
        let (id, n) = self.best();
        let abilities = self.abilities;
        self.mobility(0x24, &[&[self.key << 4 | kind, 3], &abilities, &id[..n]])
    }
    /// First message of a new connection: we were paged.
    pub fn paging_answer(&mut self) -> Message {
        self.sequence = false;
        let (id, n) = self.best();
        Message::new(&[&[RADIO, 0x27, self.key, 3], &self.abilities, &id[..n]])
    }
    /// The card's answer to `Event::Authenticate`.
    pub fn authenticated(&mut self, key: u8, answer: [u8; 4]) -> Message {
        self.key = key;
        self.mobility(0x14, &[&answer])
    }

    /// A message of the network on the connection: what to send back and what happened.
    pub fn receive(&mut self, m: &[u8]) -> (Option<Message>, Event) {
        self.handle(m).unwrap_or((None, Event::Nothing))
    }
    fn handle(&mut self, m: &[u8]) -> Option<(Option<Message>, Event)> {
        let kind = *m.get(1)?;
        match (m[0] & 15, kind) {
            (MOBILITY, 0x12) => {
                let random = m.get(3..19)?.try_into().ok()?;
                Some((None, Event::Authenticate { key: m[2] & 7, random }))
            }
            (MOBILITY, 0x18) => {
                let wanted = *m.get(2)? & 7;
                let digits = match wanted {
                    1 => Some(self.imsi),
                    2 => self.imei,
                    3 => self.imei_version,
                    _ => None,
                };
                let (id, n) = match (wanted, digits) {
                    (_, Some(d)) => identity(&d, wanted),
                    (4, _) if self.temporary.is_some() => self.best(),
                    _ => ([1, 0xf0, 0, 0, 0, 0, 0, 0, 0, 0], 2),
                };
                Some((Some(self.mobility(0x19, &[&id[..n]])), Event::Nothing))
            }
            (MOBILITY, 0x02) => {
                let area = m.get(2..7)?.try_into().ok()?;
                let changed = m.get(7) == Some(&0x17) && self.identified(m.get(8..)?);
                self.area = Some(area);
                Some((changed.then(|| self.mobility(0x1b, &[])), Event::Registered))
            }
            (MOBILITY, 0x1a) => {
                let area = m.get(2..7)?.try_into().ok()?;
                if !self.identified(m.get(7..)?) {
                    return None;
                }
                self.area = Some(area);
                Some((Some(self.mobility(0x1b, &[])), Event::Nothing))
            }
            (MOBILITY, 0x04) => {
                let cause = *m.get(2)?;
                // unknown or barred card or phone, or barred network or area
                if matches!(cause, 2 | 3 | 6 | 11 | 12 | 13 | 15) {
                    self.forget();
                }
                Some((None, Event::Refused(cause)))
            }
            (MOBILITY, 0x21) => Some((None, Event::Accepted)),
            (MOBILITY, 0x22) => {
                let cause = *m.get(2)?;
                // not known here (register again), or an illegal phone
                if matches!(cause, 4 | 6) {
                    self.forget();
                }
                Some((None, Event::Refused(cause)))
            }
            // authentication failed: as an illegal phone
            (MOBILITY, 0x11) => {
                self.forget();
                Some((None, Event::Refused(3)))
            }
            (RADIO, 0x35) => {
                let mode = *m.get(2)?;
                if mode & 1 != 0 && !self.ciphers(mode >> 1 & 7) {
                    // status: protocol error, unspecified
                    return Some((Some(Message::new(&[&[RADIO, 0x12, 0x6f]])), Event::Nothing));
                }
                let version = self.imei_version.filter(|_| mode & 0x10 != 0).map(|d| identity(&d, 3));
                let reply = match &version {
                    Some((id, n)) => Message::new(&[&[RADIO, 0x32, 0x17], &id[..*n]]),
                    None => Message::new(&[&[RADIO, 0x32]]),
                };
                Some((Some(reply), Event::Cipher((mode & 1 != 0).then_some((mode >> 1 & 7) + 1))))
            }
            (RADIO, 0x13) => Some((Some(Message::new(&[&[RADIO, 0x16, 3], &self.abilities])), Event::Nothing)),
            (RADIO, 0x0d) => Some((None, Event::Release(*m.get(2)?))),
            _ => None,
        }
    }
    /// Take over the identity (its length in front) the network gives: a temporary one, or the card's number, which ends it.
    fn identified(&mut self, i: &[u8]) -> bool {
        let Some(i) = i.first().and_then(|&n| i.get(1..1 + n as usize)) else { return false };
        match i {
            [t, a, b, c, d] if t & 7 == 4 => self.temporary = Some([*a, *b, *c, *d]),
            _ if self.is(i) => self.temporary = None,
            _ => return false,
        }
        true
    }
    /// Whether the abilities name A5/(n + 1).
    fn ciphers(&self, n: u8) -> bool {
        match n {
            0 => self.abilities[0] & 8 == 0,
            1 | 2 => self.abilities[2] & n != 0,
            _ => false,
        }
    }
    fn forget(&mut self) {
        (self.temporary, self.area, self.key) = (None, None, NO_KEY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lapdm::{self, FRAME, Link};

    fn phone() -> Phone {
        Phone::new(Digits::new("001010123456789").unwrap())
    }
    const IMSI: [u8; 9] = [8, 0x09, 0x10, 0x10, 0x10, 0x32, 0x54, 0x76, 0x98];

    #[test]
    fn reports_with_the_best_identity() {
        let mut p = phone();
        let m = p.location_update(Reason::SwitchedOn);
        assert_eq!(m.bytes()[..9], [5, 8, 0x72, 0, 0xf1, 0x10, 0xff, 0xfe, 0x33]);
        assert_eq!(m.bytes()[9..], IMSI);
        // it has to fit the frame that opens the link
        assert!(m.bytes().len() <= 20);
        (p.temporary, p.area, p.key) = (Some([1, 2, 3, 4]), Some([9; 5]), 2);
        assert_eq!(p.location_update(Reason::Periodic).bytes(), [5, 8, 0x21, 9, 9, 9, 9, 9, 0x33, 5, 0xf4, 1, 2, 3, 4]);
        assert_eq!(p.leaving().bytes(), [5, 1, 0x33, 5, 0xf4, 1, 2, 3, 4]);
        assert_eq!(p.paging_answer().bytes(), [6, 0x27, 2, 3, 0x33, 0x18, 0, 5, 0xf4, 1, 2, 3, 4]);
    }

    #[test]
    fn answers_who_it_is() {
        let mut p = phone();
        p.imei_version = Digits::new("1234567890123456");
        let (m, _) = p.receive(&[5, 0x18, 1]);
        assert_eq!(m.unwrap().bytes()[..2], [5, 0x19]);
        assert_eq!(m.unwrap().bytes()[2..], IMSI);
        // the second message on the connection has the number bit set; no serial number known
        assert_eq!(p.receive(&[5, 0x18, 2]).0.unwrap().bytes(), [5, 0x59, 1, 0xf0]);
        let (m, e) = p.receive(&[6, 0x35, 0x11]);
        assert_eq!(e, Event::Cipher(Some(1)));
        assert_eq!(m.unwrap().bytes(), [6, 0x32, 0x17, 9, 0x13, 0x32, 0x54, 0x76, 0x98, 0x10, 0x32, 0x54, 0xf6]);
        assert_eq!(p.receive(&[6, 0x35, 0]).1, Event::Cipher(None));
        // A5/3 only once it is announced, A5/4 never
        assert_eq!(p.receive(&[6, 0x35, 5]).0.unwrap().bytes(), [6, 0x12, 0x6f]);
        p.abilities[2] = 2;
        assert_eq!(p.receive(&[6, 0x35, 5]).1, Event::Cipher(Some(3)));
        assert_eq!(p.receive(&[6, 0x35, 7]).1, Event::Nothing);
    }

    #[test]
    fn a_refusal_forgets_only_where_it_must() {
        let mut p = phone();
        p.temporary = Some([1; 4]);
        assert_eq!(p.receive(&[5, 4, 17]).1, Event::Refused(17));
        assert!(p.temporary.is_some());
        assert_eq!(p.receive(&[5, 4, 2]).1, Event::Refused(2));
        assert_eq!((p.temporary, p.key), (None, NO_KEY));
    }

    #[test]
    fn cut_messages_do_nothing() {
        let accept = [5, 2, 0, 0xf1, 0x10, 0, 1, 0x17, 5, 0xf4, 1, 2, 3, 4];
        for kind in 0..=255u8 {
            for pd in [5, 6] {
                for n in 0..accept.len() {
                    let mut m = accept;
                    (m[0], m[1]) = (pd, kind);
                    phone().receive(&m[..n]);
                }
            }
        }
        assert_eq!(phone().receive(&accept[..6]), (None, Event::Nothing));
    }

    /// The other end of the link, as little of it as one registration needs.
    struct Network {
        vs: u8,
        vr: u8,
    }
    impl Network {
        fn command(&mut self, info: &[u8]) -> [u8; FRAME] {
            let mut f = [0x2b; FRAME];
            f[..3].copy_from_slice(&[3, self.vr << 5 | self.vs << 1, (info.len() as u8) << 2 | 1]);
            f[3..3 + info.len()].copy_from_slice(info);
            self.vs = (self.vs + 1) & 7;
            f
        }
        /// Deliver a message, take the phone's acknowledgement and, if it has one, its reply.
        fn say(&mut self, l: &mut Link, p: &mut Phone, m: &[u8]) -> (Option<Message>, Event) {
            assert_eq!(l.receive(&self.command(m)), lapdm::Event::Message);
            let got = l.message();
            let result = p.receive(got);
            assert_eq!(l.next_frame().unwrap()[1], self.vs << 5 | 1);
            if let Some(m) = result.0 {
                self.hear(l, &m);
            }
            result
        }
        fn hear(&mut self, l: &mut Link, m: &Message) {
            assert!(l.send(m.bytes()));
            let f = l.next_frame().unwrap();
            assert_eq!((f[1] >> 1 & 7, &f[3..3 + (f[2] >> 2) as usize]), (self.vr, m.bytes()));
            self.vr = (self.vr + 1) & 7;
            let mut ack = [0x2b; FRAME];
            ack[..3].copy_from_slice(&[1, self.vr << 5 | 1, 1]);
            l.receive(&ack);
        }
    }

    #[test]
    fn registers_over_the_link() {
        let (mut p, mut l, mut n) = (phone(), Link::new(0), Network { vs: 0, vr: 0 });
        assert!(l.connect(p.location_update(Reason::SwitchedOn).bytes()));
        let mut f = l.next_frame().unwrap();
        // the network's answer repeats the message
        f[1] = 0x73;
        assert_eq!(l.receive(&f), lapdm::Event::Connected);
        let mut ask = [7; 19];
        ask[..3].copy_from_slice(&[5, 0x12, 3]);
        assert_eq!(n.say(&mut l, &mut p, &ask).1, Event::Authenticate { key: 3, random: [7; 16] });
        let answer = p.authenticated(3, [0xa, 0xb, 0xc, 0xd]);
        assert_eq!(answer.bytes(), [5, 0x54, 0xa, 0xb, 0xc, 0xd]);
        n.hear(&mut l, &answer);
        assert_eq!(n.say(&mut l, &mut p, &[6, 0x35, 1]).1, Event::Cipher(Some(1)));
        let (done, e) = n.say(&mut l, &mut p, &[5, 2, 0, 0xf1, 0x10, 0, 1, 0x17, 5, 0xf4, 1, 2, 3, 4]);
        assert_eq!((done.unwrap().bytes(), e), (&[5, 0x1b][..], Event::Registered));
        assert_eq!((p.temporary, p.area, p.key), (Some([1, 2, 3, 4]), Some([0, 0xf1, 0x10, 0, 1]), 3));
        assert_eq!(n.say(&mut l, &mut p, &[6, 0x0d, 0]).1, Event::Release(0));
    }
}
