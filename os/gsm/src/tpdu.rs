//! SMS transfer PDUs (GSM 03.40): what the phone sends (SUBMIT) and gets (DELIVER), and how a long text is split.
use crate::bcd::Digits;
use crate::gsm7;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Address {
    pub digits: Digits,
    /// Type of number and numbering plan: 0x91 international, 0x81 unknown.
    pub kind: u8,
}

impl Address {
    pub fn new(number: &str) -> Option<Self> {
        let (kind, rest) = match number.strip_prefix('+') {
            Some(r) => (0x91, r),
            None => (0x81, number),
        };
        let digits = Digits::new(rest)?;
        (!digits.is_empty()).then_some(Address { digits, kind })
    }
    pub fn international(&self) -> bool {
        self.kind & 0x70 == 0x10
    }
    /// Service centre form (a byte count that includes the type). Also returns the bytes used; `None` if empty or broken.
    pub fn from_smsc(b: &[u8]) -> Option<(Self, usize)> {
        let n = *b.first()? as usize;
        if !(2..=11).contains(&n) {
            return None;
        }
        let v = b.get(1..1 + n)?;
        Some((Address { digits: Digits::unpack(&v[1..]), kind: v[0] }, 1 + n))
    }
    /// The same form, written to `out`; returns its length.
    pub fn to_smsc(&self, out: &mut [u8]) -> Option<usize> {
        let n = self.digits.pack(out.get_mut(2..)?)?;
        out[0] = n as u8 + 1;
        out[1] = self.kind;
        Some(n + 2)
    }
}

/// Who sent a message: a number, or a name in the GSM alphabet ("Kyivstar").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sender<'a> {
    Number(Address),
    Name { packed: &'a [u8], septets: usize },
}

impl Sender<'_> {
    pub fn write(&self, out: &mut dyn FnMut(char)) {
        match self {
            Sender::Number(a) => {
                if a.international() {
                    out('+');
                }
                a.digits.as_str().chars().for_each(out);
            }
            Sender::Name { packed, septets } => {
                let mut d = gsm7::Decoder::default();
                (0..*septets).filter_map(|i| gsm7::get(packed, i)).for_each(|s| d.push(s, out));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Timestamp {
    pub year: u8,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// Quarters of an hour from GMT; the time above is local time there.
    pub zone: i8,
}

/// Part `part` of `parts` of the long message `reference`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Concat {
    pub reference: u16,
    pub part: u8,
    pub parts: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alphabet {
    Gsm7,
    Data,
    Ucs2,
}

/// TP-DCS to alphabet (03.38 §4). Compressed text counts as data.
pub fn alphabet(dcs: u8) -> Alphabet {
    match dcs >> 4 {
        0..=7 => match dcs >> 2 & 3 {
            _ if dcs & 0x20 != 0 => Alphabet::Data,
            1 => Alphabet::Data,
            2 => Alphabet::Ucs2,
            _ => Alphabet::Gsm7,
        },
        0xe => Alphabet::Ucs2,
        0xf if dcs & 4 != 0 => Alphabet::Data,
        _ => Alphabet::Gsm7,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Deliver<'a> {
    pub from: Sender<'a>,
    pub time: Timestamp,
    pub alphabet: Alphabet,
    pub concat: Option<Concat>,
    pub pid: u8,
    ud: &'a [u8],
    /// Septets (GSM alphabet) or bytes, header included.
    udl: usize,
    /// Bytes of the user data header with its length byte.
    header: usize,
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let r = self.0.get(..n)?;
        self.0 = &self.0[n..];
        Some(r)
    }
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
}

impl<'a> Deliver<'a> {
    /// Parse a DELIVER TPDU. `None` if it is another type or cut short.
    pub fn parse(tpdu: &'a [u8]) -> Option<Self> {
        let mut r = Reader(tpdu);
        let first = r.byte()?;
        if first & 3 != 0 {
            return None;
        }
        let digits = r.byte()? as usize;
        let kind = r.byte()?;
        if digits > 20 {
            return None;
        }
        let value = r.take(digits.div_ceil(2))?;
        let from = if kind & 0x70 == 0x50 {
            Sender::Name { packed: value, septets: digits * 4 / 7 }
        } else {
            Sender::Number(Address { digits: Digits::unpack(value), kind })
        };
        let pid = r.byte()?;
        let alphabet = alphabet(r.byte()?);
        let time = timestamp(r.take(7)?);
        let udl = r.byte()? as usize;
        let bytes = if alphabet == Alphabet::Gsm7 { (udl * 7).div_ceil(8) } else { udl };
        if bytes > 140 {
            return None;
        }
        let ud = r.take(bytes)?;
        let (mut header, mut concat) = (0, None);
        if first & 0x40 != 0 {
            header = *ud.first()? as usize + 1;
            concat = find_concat(ud.get(1..header)?);
        }
        Some(Deliver { from, time, alphabet, concat, pid, ud, udl, header })
    }

    /// The text of this part. Data messages have none (see `data`).
    pub fn text(&self, out: &mut dyn FnMut(char)) {
        match self.alphabet {
            Alphabet::Gsm7 => {
                let mut d = gsm7::Decoder::default();
                ((self.header * 8).div_ceil(7)..self.udl).filter_map(|i| gsm7::get(self.ud, i)).for_each(|s| d.push(s, out));
            }
            Alphabet::Ucs2 => {
                let units = self.data().chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]));
                char::decode_utf16(units).for_each(|c| out(c.unwrap_or('\u{fffd}')));
            }
            Alphabet::Data => {}
        }
    }
    /// User data after the header, as bytes.
    pub fn data(&self) -> &'a [u8] {
        &self.ud[self.header..]
    }
}

fn timestamp(b: &[u8]) -> Timestamp {
    let v = |b: u8| (b & 15) * 10 + (b >> 4);
    let quarter = v(b[6] & !8) as i8;
    Timestamp { year: v(b[0]), month: v(b[1]), day: v(b[2]), hour: v(b[3]), minute: v(b[4]), second: v(b[5]), zone: if b[6] & 8 != 0 { -quarter } else { quarter } }
}

/// Look for the concatenation element (8- or 16-bit reference) in a user data header.
fn find_concat(mut h: &[u8]) -> Option<Concat> {
    while h.len() >= 2 {
        let (id, n) = (h[0], h[1] as usize);
        let v = h.get(2..2 + n)?;
        let c = match (id, v) {
            (0, &[r, parts, part]) => Some(Concat { reference: r as u16, part, parts }),
            (8, &[r1, r0, parts, part]) => Some(Concat { reference: u16::from_be_bytes([r1, r0]), part, parts }),
            _ => None,
        };
        // a part number outside 1..=parts makes the element void (03.40 §9.2.3.24.1)
        if let Some(c) = c.filter(|c| c.part >= 1 && c.part <= c.parts) {
            return Some(c);
        }
        h = &h[2 + n..];
    }
    None
}

/// A finished SUBMIT TPDU (at most 1 + 1 + 12 + 1 + 1 + 1 + 1 + 140 bytes).
#[derive(Clone, Copy, Debug)]
pub struct Submit {
    buf: [u8; 158],
    len: usize,
}

impl Submit {
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

/// How a text goes out: its alphabet and number of parts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plan {
    pub alphabet: Alphabet,
    pub parts: u8,
    /// Characters (septets or UCS-2 units) still free in the last part.
    pub left: u8,
}

fn cost(c: char, a: Alphabet) -> usize {
    if a == Alphabet::Gsm7 { gsm7::encode(c).map_or(0, |e| e.1) } else { c.len_utf16() }
}
fn limits(a: Alphabet) -> (usize, usize) {
    if a == Alphabet::Gsm7 { (160, 153) } else { (70, 67) }
}

/// Byte range of the next part of `text` when a part holds `room` units; characters are never torn apart.
fn next_part(text: &str, a: Alphabet, room: usize) -> (usize, usize) {
    let mut used = 0;
    for (i, c) in text.char_indices() {
        let n = cost(c, a);
        if used + n > room {
            return (i, used);
        }
        used += n;
    }
    (text.len(), used)
}

/// `None` if the text needs more than 255 parts.
pub fn plan(text: &str) -> Option<Plan> {
    let a = if text.chars().all(|c| gsm7::encode(c).is_some()) { Alphabet::Gsm7 } else { Alphabet::Ucs2 };
    let (single, multi) = limits(a);
    let (end, used) = next_part(text, a, single);
    if end == text.len() {
        return Some(Plan { alphabet: a, parts: 1, left: (single - used) as u8 });
    }
    let (mut rest, mut parts, mut left) = (text, 0u8, 0);
    while !rest.is_empty() {
        let (end, used) = next_part(rest, a, multi);
        rest = &rest[end..];
        parts = parts.checked_add(1)?;
        left = multi - used;
    }
    Some(Plan { alphabet: a, parts, left: left as u8 })
}

/// Build part `part` (from 1) of `text` to `to`. `message_ref` is TP-MR (one per part), `concat_ref` is the same for all parts.
/// `report` asks the network for a delivery report.
pub fn submit(to: &Address, text: &str, plan: &Plan, part: u8, message_ref: u8, concat_ref: u8, report: bool) -> Option<Submit> {
    if part == 0 || part > plan.parts {
        return None;
    }
    let long = plan.parts > 1;
    let (single, multi) = limits(plan.alphabet);
    let mut rest = text;
    for _ in 1..part {
        rest = &rest[next_part(rest, plan.alphabet, multi).0..];
    }
    let (end, used) = next_part(rest, plan.alphabet, if long { multi } else { single });
    let body = &rest[..end];

    let mut s = Submit { buf: [0; 158], len: 0 };
    let b = &mut s.buf;
    b[0] = 0x01 | 0x10 | (report as u8) << 5 | (long as u8) << 6; // SUBMIT, relative validity period
    b[1] = message_ref;
    b[2] = to.digits.len() as u8;
    b[3] = to.kind;
    let n = 4 + to.digits.pack(&mut b[4..14])?;
    b[n] = 0; // PID: plain SMS
    b[n + 1] = if plan.alphabet == Alphabet::Ucs2 { 8 } else { 0 };
    b[n + 2] = 0xa7; // valid for a day
    let ud = &mut b[n + 4..];
    let header = if long { 6 } else { 0 };
    if long {
        ud[..6].copy_from_slice(&[5, 0, 3, concat_ref, plan.parts, part]);
    }
    let bytes = if plan.alphabet == Alphabet::Gsm7 {
        let first = (header * 8usize).div_ceil(7);
        let mut i = first;
        for c in body.chars() {
            let (e, k) = gsm7::encode(c)?;
            for &x in &e[..k] {
                gsm7::put(ud, i, x);
                i += 1;
            }
        }
        b[n + 3] = (first + used) as u8;
        (i * 7).div_ceil(8)
    } else {
        for (i, u) in body.encode_utf16().enumerate() {
            ud[header + i * 2..header + i * 2 + 2].copy_from_slice(&u.to_be_bytes());
        }
        let len = header + used * 2;
        b[n + 3] = len as u8;
        len
    };
    s.len = n + 4 + bytes;
    Some(s)
}

/// State of a message slot on the SIM (first byte of an EF_SMS record).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Free,
    Read,
    Unread,
    Sent,
    Unsent,
}

/// Split an EF_SMS record (176 bytes) into its state and TPDU; the TPDU is empty for a free slot.
pub fn sim_record(rec: &[u8]) -> Option<(Slot, &[u8])> {
    let slot = match rec.first()? & 7 {
        1 => Slot::Read,
        3 => Slot::Unread,
        5 => Slot::Sent,
        7 => Slot::Unsent,
        _ => return Some((Slot::Free, &[])),
    };
    // the service centre comes first, possibly empty
    let n = *rec.get(1)? as usize;
    Some((slot, rec.get(2 + n..).filter(|_| n <= 11)?))
}
