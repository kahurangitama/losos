//! Making the phone known to the packet network (3GPP TS 24.008, 4.7 and 9.4): attach and what the network asks meanwhile.
//! Messages only, carried by `llc` frames for `SIGNALLING`. Only with the phone's own card and identity.
use crate::bcd::Digits;
use crate::mm::identity;

const MOBILITY: u8 = 8;
const NO_KEY: u8 = 7;

/// A message to the packet network.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Message {
    buf: [u8; 192],
    len: u8,
}
impl Message {
    pub(crate) fn new(parts: &[&[u8]]) -> Self {
        let mut m = Self { buf: [0; 192], len: 0 };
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

/// Optional fields of a message: `fixed` lists those without a length, with all their bytes.
pub(crate) fn field<'a>(mut b: &'a [u8], tag: u8, fixed: &[(u8, usize)]) -> Option<&'a [u8]> {
    while let Some(&t) = b.first() {
        let (from, to) = match fixed.iter().find(|f| f.0 == t) {
            _ if t & 0x80 != 0 => (0, 1),
            Some(f) => (1, f.1),
            None => (2, 2 + *b.get(1)? as usize),
        };
        let v = b.get(from..to)?;
        if t == tag {
            return Some(v);
        }
        b = &b[to..];
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Nothing,
    /// Give this to the card and its answer to `Packet::authenticated`.
    Authenticate { key: u8, random: [u8; 16] },
    Attached,
    /// Cause (TS 24.008, 10.5.5.14).
    Refused(u8),
    /// The network ends the stay; whether the phone is to attach again.
    Detached { again: bool },
    /// The network wants ciphering, which the phone has said it does not know.
    Ciphered,
}

/// What the phone is to the packet network.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packet {
    imsi: Digits,
    pub imei: Option<Digits>,
    pub imei_version: Option<Digits>,
    /// Temporary identity (P-TMSI), its signature and the routing area they hold in.
    pub temporary: Option<[u8; 4]>,
    signature: Option<[u8; 3]>,
    pub area: Option<[u8; 6]>,
    pub key: u8,
    /// Slots at once (multislot class).
    class: u8,
    /// Name on the radio path while there is no temporary identity.
    random: u32,
    pub attached: bool,
    reference: u8,
    wants_version: bool,
}

/// What the radio can do, for GSM 900 and 1800 (TS 24.008, 10.5.5.12a).
fn radio(class: u8) -> [u8; 8] {
    let mut bits = 0u64;
    let mut n = 0;
    let mut put = |v: u8, width: u32| {
        bits = bits << width | v as u64;
        n += width;
    };
    // extended GSM 900, 25 bits: 2 W, A5/1 only, early classmark, no more; class for GPRS, dynamic allocation only
    for (v, w) in [(1, 4), (25, 7), (3, 3), (1, 1), (0x40, 7), (1, 1), (0, 3), (1, 1), (0, 1), (1, 1), (class, 5), (0, 1), (0, 1)] {
        put(v, w);
    }
    // GSM 1800, 9 bits: 1 W, the rest as before
    for (v, w) in [(1, 1), (3, 4), (9, 7), (0, 3), (0, 1), (1, 1), (0, 3), (0, 1), (0, 1)] {
        put(v, w);
    }
    (bits << (64 - n)).to_be_bytes()
}

impl Packet {
    pub fn new(imsi: Digits, class: u8, random: u32) -> Self {
        Self { imsi, imei: None, imei_version: None, temporary: None, signature: None, area: None, key: NO_KEY, class, random, attached: false, reference: 0, wants_version: false }
    }
    /// The name on the radio path (TLLI, TS 23.003, 2.6): from the temporary identity in its own area, elsewhere marked as
    /// foreign, else random.
    pub fn name(&self, here: Option<[u8; 6]>) -> u32 {
        match self.temporary.map(u32::from_be_bytes) {
            Some(t) if self.area.is_some() && here == self.area => t | 0xc000_0000,
            Some(t) => t & 0x3fff_ffff | 0x8000_0000,
            None => self.random & 0x07ff_ffff | 0x7800_0000,
        }
    }
    fn best(&self) -> ([u8; 10], usize) {
        match self.temporary {
            Some([a, b, c, d]) => ([5, 0xf4, a, b, c, d, 0, 0, 0, 0], 6),
            None => identity(&self.imsi, 1),
        }
    }
    /// For packet data only: calls and SMS stay with `mm`.
    pub fn attach(&self) -> Message {
        let (id, n) = self.best();
        let area = self.area.unwrap_or([0x00, 0xf1, 0x10, 0xff, 0xfe, 0xff]);
        // no GEA/1; SMS over dedicated channels; pages as for calls
        let m = Message::new(&[&[MOBILITY, 1, 1, 0x48, self.key << 4 | 1, 0x0a, 0], &id[..n], &area, &[8], &radio(self.class)]);
        match self.signature.filter(|_| self.temporary.is_some()) {
            Some(s) => Message::new(&[m.bytes(), &[0x19], &s]),
            None => m,
        }
    }
    /// The phone goes; not answered.
    pub fn leaving(&self) -> Message {
        match self.temporary {
            Some([a, b, c, d]) => Message::new(&[&[MOBILITY, 5, 9, 0x18, 5, 0xf4, a, b, c, d]]),
            None => Message::new(&[&[MOBILITY, 5, 9]]),
        }
    }
    /// The card's answer to `Event::Authenticate`.
    pub fn authenticated(&mut self, key: u8, answer: [u8; 4]) -> Message {
        self.key = key;
        self.response(Some(answer))
    }
    fn response(&self, answer: Option<[u8; 4]>) -> Message {
        let mut m = Message::new(&[&[MOBILITY, 0x13, self.reference]]);
        if let Some(a) = answer {
            m = Message::new(&[m.bytes(), &[0x22], &a]);
        }
        if let Some(v) = self.imei_version.filter(|_| self.wants_version) {
            let (id, n) = identity(&v, 3);
            m = Message::new(&[m.bytes(), &[0x23], &id[..n]]);
        }
        m
    }
    fn renamed(&mut self, id: &[u8]) -> bool {
        match *id {
            [0xf4, a, b, c, d] => {
                self.temporary = Some([a, b, c, d]);
                true
            }
            _ => false,
        }
    }
    fn forget(&mut self) {
        (self.temporary, self.signature, self.area, self.key, self.attached) = (None, None, None, NO_KEY, false);
    }

    pub fn receive(&mut self, m: &[u8]) -> (Option<Message>, Event) {
        self.handle(m).unwrap_or((None, Event::Nothing))
    }
    fn handle(&mut self, m: &[u8]) -> Option<(Option<Message>, Event)> {
        const FIXED: [(u8, usize); 4] = [(0x19, 4), (0x17, 2), (0x25, 2), (0x21, 17)];
        if m.first()? & 15 != MOBILITY {
            return None;
        }
        let say = |b: &[u8]| Some(Message::new(&[b]));
        Some(match *m.get(1)? {
            // accepted, for packet data
            2 => {
                if m.get(2)? & 1 == 0 {
                    return None;
                }
                self.area = Some(m.get(5..11)?.try_into().ok()?);
                let rest = &m[11..];
                self.signature = field(rest, 0x19, &FIXED).and_then(|s| s.try_into().ok());
                let named = field(rest, 0x18, &FIXED).is_some_and(|i| self.renamed(i));
                self.attached = true;
                (if named || field(rest, 0x23, &FIXED).is_some() { say(&[MOBILITY, 3]) } else { None }, Event::Attached)
            }
            4 => {
                let cause = *m.get(2)?;
                // illegal phone or card, unknown to the network, not allowed there (TS 24.008, 4.7.3.1.4)
                if matches!(cause, 3 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15) {
                    self.forget();
                }
                self.attached = false;
                (None, Event::Refused(cause))
            }
            5 => {
                self.attached = false;
                (say(&[MOBILITY, 6]), Event::Detached { again: m.get(2)? & 7 == 1 })
            }
            0x10 => {
                let n = *m.get(2)? as usize;
                let id = m.get(3..3 + n)?;
                let area = m.get(3 + n..9 + n)?.try_into().ok()?;
                if !self.renamed(id) {
                    return None;
                }
                self.area = Some(area);
                self.signature = field(m.get(10 + n..)?, 0x19, &FIXED).and_then(|s| s.try_into().ok());
                (say(&[MOBILITY, 0x11]), Event::Nothing)
            }
            0x12 => {
                let (asks, reference) = (*m.get(2)?, *m.get(3)? >> 4);
                (self.reference, self.wants_version) = (reference, asks >> 4 & 7 == 1);
                if asks & 7 != 0 {
                    return Some((None, Event::Ciphered));
                }
                let rest = &m[4..];
                let key = rest.iter().find(|b| *b & 0xf0 == 0x80).filter(|_| rest.first() != Some(&0x21)).or(rest.get(17));
                match field(rest, 0x21, &FIXED) {
                    Some(r) => (None, Event::Authenticate { key: key.map_or(NO_KEY, |k| k & 7), random: r.try_into().ok()? }),
                    None => (Some(self.response(None)), Event::Nothing),
                }
            }
            0x14 => {
                self.forget();
                (None, Event::Refused(3))
            }
            0x15 => {
                let kind = m.get(2)? & 7;
                let (id, n) = match kind {
                    1 => identity(&self.imsi, 1),
                    2 => identity(&self.imei?, 2),
                    3 => identity(&self.imei_version?, 3),
                    4 if self.temporary.is_some() => self.best(),
                    _ => ([1, 0, 0, 0, 0, 0, 0, 0, 0, 0], 2),
                };
                (Some(Message::new(&[&[MOBILITY, 0x16], &id[..n]])), Event::Nothing)
            }
            // status and information
            _ => (None, Event::Nothing),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone() -> Packet {
        Packet::new(Digits::new("001010123456789").unwrap(), 12, 0xffff_ffff)
    }

    #[test]
    fn asks_to_attach() {
        let p = phone();
        assert_eq!(p.name(None), 0x7fff_ffff);
        let m = p.attach();
        assert_eq!(m.bytes()[..7], [8, 1, 1, 0x48, 0x71, 0x0a, 0]);
        assert_eq!(m.bytes()[7..16], [8, 0x09, 0x10, 0x10, 0x10, 0x32, 0x54, 0x76, 0x98]);
        assert_eq!(m.bytes()[16..23], [0x00, 0xf1, 0x10, 0xff, 0xfe, 0xff, 8]);
        assert_eq!(m.bytes().len(), 31);
        // read back as the network does: 900 with its length, the class; then 1800
        let r = u64::from_be_bytes(m.bytes()[23..].try_into().unwrap());
        let at = |from: u32, width: u32| r >> (64 - from - width) & ((1 << width) - 1);
        assert_eq!((at(0, 4), at(4, 7), at(11, 3), at(14, 8)), (1, 25, 3, 0xc0));
        assert_eq!((at(22, 1), at(23, 3), at(26, 3), at(29, 5), at(34, 2)), (1, 0, 0b101, 12, 0));
        assert_eq!((at(36, 1), at(37, 4), at(41, 7), at(48, 9), at(57, 7)), (1, 3, 9, 0b0000_1000_0, 0));
    }

    #[test]
    fn attaches() {
        let mut p = phone();
        // authentication with key 2, reference 5, the version of the phone wanted
        let mut a = [0u8; 22];
        a[..5].copy_from_slice(&[8, 0x12, 0x10, 0x50, 0x21]);
        a[5..21].copy_from_slice(&[0x85; 16]);
        a[21] = 0x82;
        assert_eq!(p.receive(&a), (None, Event::Authenticate { key: 2, random: [0x85; 16] }));
        assert_eq!(p.authenticated(2, [1, 2, 3, 4]).bytes(), [8, 0x13, 5, 0x22, 1, 2, 3, 4]);
        p.imei_version = Digits::new("1234567890123456");
        assert_eq!(p.authenticated(2, [1, 2, 3, 4]).bytes()[8..12], [0x23, 9, 0x13, 0x32]);
        let accept = [8, 2, 1, 0x49, 4, 0, 0xf1, 0x10, 0, 1, 7, 0x19, 0xa, 0xb, 0xc, 0x17, 0x16, 0x18, 5, 0xf4, 0x12, 0x34, 0x56, 0x78];
        let (reply, e) = p.receive(&accept);
        assert_eq!((reply.unwrap().bytes(), e), (&[8u8, 3][..], Event::Attached));
        let here = Some([0, 0xf1, 0x10, 0, 1, 7]);
        assert_eq!((p.name(here), p.name(None)), (0xd234_5678, 0x9234_5678));
        // the next time by the temporary identity, with key and signature
        let m = p.attach();
        assert_eq!(m.bytes()[4..13], [0x21, 0x0a, 0, 5, 0xf4, 0x12, 0x34, 0x56, 0x78]);
        assert_eq!(m.bytes()[m.bytes().len() - 4..], [0x19, 0xa, 0xb, 0xc]);
        assert_eq!(p.receive(&[8, 5, 1]), (Some(Message::new(&[&[8, 6]])), Event::Detached { again: true }));
        // refused for good: everything is forgotten
        assert_eq!(p.receive(&[8, 4, 7]), (None, Event::Refused(7)));
        assert_eq!((p.temporary, p.key), (None, NO_KEY));
    }

    #[test]
    fn answers_who_it_is() {
        let mut p = phone();
        assert_eq!(p.receive(&[8, 0x15, 1]).0.unwrap().bytes()[..4], [8, 0x16, 8, 9]);
        assert_eq!(p.receive(&[8, 0x15, 2]), (None, Event::Nothing));
        assert_eq!(p.receive(&[8, 0x12, 1, 0x30]), (None, Event::Ciphered));
        assert_eq!(p.receive(&[8, 0x12, 0, 0x30]).0.unwrap().bytes(), [8, 0x13, 3]);
        let renamed = [8, 0x10, 5, 0xf4, 1, 2, 3, 4, 0, 0xf1, 0x10, 0, 1, 7, 0];
        assert_eq!(p.receive(&renamed).0.unwrap().bytes(), [8, 0x11]);
        assert_eq!(p.temporary, Some([1, 2, 3, 4]));
        for n in 0..renamed.len() {
            assert_eq!(phone().receive(&renamed[..n]), (None, Event::Nothing));
        }
    }
}
