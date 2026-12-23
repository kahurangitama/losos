//! The little of IPv4 that tells whether a connection works: an echo (RFC 792) and a question for a name (RFC 1035).

const ECHO: u8 = 1;
const DATAGRAM: u8 = 17;
pub(crate) const HEAD: usize = 20;
const NAMES: u16 = 53;

pub type Address = [u8; 4];

fn sum(b: &[u8], from: u32) -> u32 {
    b.chunks(2).fold(from, |s, w| s + ((w[0] as u32) << 8 | *w.get(1).unwrap_or(&0) as u32))
}
pub(crate) fn check(b: &[u8], from: u32) -> u16 {
    let mut s = sum(b, from);
    while s > 0xffff {
        s = (s & 0xffff) + (s >> 16);
    }
    !s as u16
}
/// What the check of a datagram covers besides itself.
pub(crate) fn around(from: Address, to: Address, protocol: u8, len: usize) -> u32 {
    sum(&from, sum(&to, protocol as u32 + len as u32))
}

/// Puts the header before `len` bytes that are already at their place.
pub(crate) fn head(from: Address, to: Address, protocol: u8, id: u16, len: usize, out: &mut [u8]) -> usize {
    let all = HEAD + len;
    out[..HEAD].fill(0);
    (out[0], out[8], out[9]) = (0x45, 64, protocol);
    out[2..4].copy_from_slice(&(all as u16).to_be_bytes());
    out[4..6].copy_from_slice(&id.to_be_bytes());
    out[12..16].copy_from_slice(&from);
    out[16..20].copy_from_slice(&to);
    let c = check(&out[..HEAD], 0);
    out[10..12].copy_from_slice(&c.to_be_bytes());
    all
}

/// An echo request that carries `len` bytes; the length of the packet, 0 = no room.
pub fn ping(from: Address, to: Address, id: u16, number: u16, len: usize, out: &mut [u8]) -> usize {
    let Some(b) = out.get_mut(HEAD..HEAD + 8 + len) else { return 0 };
    b[..4].copy_from_slice(&[8, 0, 0, 0]);
    b[4..6].copy_from_slice(&id.to_be_bytes());
    b[6..8].copy_from_slice(&number.to_be_bytes());
    b[8..].iter_mut().enumerate().for_each(|(n, b)| *b = n as u8);
    let c = check(b, 0);
    b[2..4].copy_from_slice(&c.to_be_bytes());
    head(from, to, ECHO, number, 8 + len, out)
}

/// Ask the server `to` for the address of `name`; the length of the packet, 0 = not a name or no room.
pub fn ask(from: Address, to: Address, port: u16, id: u16, name: &str, out: &mut [u8]) -> usize {
    if name.is_empty() || name.len() > 253 || name.split('.').any(|l| l.is_empty() || l.len() > 63) {
        return 0;
    }
    let len = 8 + 12 + name.len() + 2 + 4;
    let Some(b) = out.get_mut(HEAD..HEAD + len) else { return 0 };
    b.fill(0);
    b[..2].copy_from_slice(&port.to_be_bytes());
    b[2..4].copy_from_slice(&NAMES.to_be_bytes());
    b[4..6].copy_from_slice(&(len as u16).to_be_bytes());
    b[8..10].copy_from_slice(&id.to_be_bytes());
    // the server may ask others; one question
    (b[10], b[13]) = (1, 1);
    let mut at = 20;
    for l in name.split('.') {
        b[at] = l.len() as u8;
        b[at + 1..][..l.len()].copy_from_slice(l.as_bytes());
        at += l.len() + 1;
    }
    // address, internet
    (b[at + 2], b[at + 4]) = (1, 1);
    let c = check(b, around(from, to, DATAGRAM, len));
    b[6..8].copy_from_slice(&if c == 0 { 0xffff } else { c }.to_be_bytes());
    head(from, to, DATAGRAM, id, len, out)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Came {
    Echo { from: Address, id: u16, number: u16 },
    /// To our question `id`: the first address, and the server's result (0 = good).
    Name { id: u16, address: Option<Address>, result: u8 },
    /// Our packet did not get there: kind and code.
    Failed(u8, u8),
    Other(u8),
}

/// The protocol, sender and contents of a packet for us; damaged ones and pieces are `None`.
pub(crate) fn inside(b: &[u8], us: Address) -> Option<(u8, Address, &[u8])> {
    let h = (*b.first()? as usize & 15) * 4;
    if b[0] >> 4 != 4 || h < HEAD || b.len() < h || check(&b[..h], 0) != 0 || b[16..20] != us || (b[6] & 0x3f, b[7]) != (0, 0) {
        return None;
    }
    Some((b[9], b[12..16].try_into().ok()?, b.get(h..u16::from_be_bytes([b[2], b[3]]) as usize)?))
}

/// Reads a packet for us.
pub fn read(b: &[u8], us: Address) -> Option<Came> {
    let (protocol, from, d) = inside(b, us)?;
    let word = |at: usize| d.get(at..at + 2).map(|w| u16::from_be_bytes([w[0], w[1]]));
    match protocol {
        ECHO if check(d, 0) != 0 => None,
        ECHO => Some(match *d.first()? {
            0 => Came::Echo { from, id: word(4)?, number: word(6)? },
            k @ (3 | 11) => Came::Failed(k, *d.get(1)?),
            _ => Came::Other(ECHO),
        }),
        DATAGRAM if word(0)? == NAMES => {
            let d = d.get(..word(4)? as usize)?;
            if word(6)? != 0 && check(d, around(from, us, DATAGRAM, d.len())) != 0 {
                return None;
            }
            answer(d.get(8..)?)
        }
        p => Some(Came::Other(p)),
    }
}

fn answer(d: &[u8]) -> Option<Came> {
    let word = |at: usize| d.get(at..at + 2).map(|w| u16::from_be_bytes([w[0], w[1]]));
    let (id, questions, answers) = (word(0)?, word(4)?, word(6)?);
    if d[2] & 0x80 == 0 {
        return None;
    }
    // past a name: labels, ended by nothing or by a reference to another name
    let skip = |mut at: usize| loop {
        match *d.get(at)? {
            0 => return Some(at + 1),
            n if n & 0xc0 == 0xc0 => return Some(at + 2),
            n => at += n as usize + 1,
        }
    };
    let mut at = 12;
    for _ in 0..questions {
        at = skip(at)? + 4;
    }
    let mut address = None;
    for _ in 0..answers {
        at = skip(at)?;
        let (kind, len) = (word(at)?, word(at + 8)? as usize);
        if (kind, len) == (1, 4) {
            address = d.get(at + 10..at + 14).and_then(|a| a.try_into().ok());
            break;
        }
        at += 10 + len;
    }
    Some(Came::Name { id, address, result: d[3] & 15 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    const US: Address = [10, 1, 2, 3];
    const THEM: Address = [8, 8, 4, 4];

    #[test]
    fn echo_there_and_back() {
        let mut b = [0; 128];
        let n = ping(US, THEM, 0x1234, 7, 33, &mut b);
        assert_eq!((n, check(&b[..20], 0), check(&b[20..n], 0)), (61, 0, 0));
        assert_eq!(b[..10], [0x45, 0, 0, 61, 0, 7, 0, 0, 64, 1]);
        // turned round by the far side
        b[12..16].copy_from_slice(&THEM);
        b[16..20].copy_from_slice(&US);
        b[20] = 0;
        b[22..24].fill(0);
        let c = check(&b[20..n], 0);
        b[22..24].copy_from_slice(&c.to_be_bytes());
        assert_eq!(read(&b[..n], US), Some(Came::Echo { from: THEM, id: 0x1234, number: 7 }));
        assert_eq!(read(&b[..n], THEM), None);
        for i in 0..n {
            b[i] ^= 0x10;
            assert!(!matches!(read(&b[..n], US), Some(Came::Echo { .. })), "{i}");
            b[i] ^= 0x10;
            read(&b[..i], US);
        }
        assert_eq!(ping(US, THEM, 0, 0, 200, &mut b), 0);
    }

    #[test]
    fn a_name_is_asked_and_read() {
        let mut b = [0; 128];
        let n = ask(US, THEM, 40000, 0xbeef, "example.com", &mut b);
        assert_eq!((n, check(&b[..20], 0)), (57, 0));
        assert_eq!(check(&b[20..n], around(US, THEM, DATAGRAM, n - 20)), 0);
        assert_eq!(&b[40..n], b"\x07example\x03com\0\0\x01\0\x01");
        assert_eq!(ask(US, THEM, 1, 1, "a..b", &mut b) + ask(US, THEM, 1, 1, "", &mut b), 0);

        let mut d: Vec<u8> = [0xbe, 0xef, 0x81, 0x80, 0, 1, 0, 2, 0, 0, 0, 0].into();
        d.extend(b"\x07example\x03com\0\0\x01\0\x01");
        // another name first, then the address
        d.extend([0xc0, 12, 0, 5, 0, 1, 0, 0, 0, 9, 0, 2, 0xc0, 12]);
        d.extend([0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 9, 0, 4, 93, 184, 1, 2]);
        let len = d.len() + 8;
        let mut p = std::vec![0; 20];
        p.extend([0, 53, 0x9c, 0x40, 0, len as u8, 0, 0]);
        p.extend(&d);
        let n = head(THEM, US, DATAGRAM, 1, len, &mut p);
        assert_eq!(read(&p[..n], US), Some(Came::Name { id: 0xbeef, address: Some([93, 184, 1, 2]), result: 0 }));
        for i in 0..n {
            read(&p[..i], US);
            p[i] ^= 0xff;
            read(&p[..n], US);
            p[i] ^= 0xff;
        }
    }
}
