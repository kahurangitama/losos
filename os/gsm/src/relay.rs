//! Short message control and relay layers (GSM 04.11): the envelope an SMS TPDU travels in between phone and network.
use crate::tpdu::Address;

const PD_SMS: u8 = 9;
/// Longest CP-DATA this module builds: 3 bytes CP, 2 RP, 1 + 12 addresses, 1 + 158 TPDU.
pub const MAX: usize = 180;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cp<'a> {
    Data(&'a [u8]),
    Ack,
    Error(u8),
}

/// Split a layer 3 message of the SMS protocol into transaction identifier (with its flag, 0..=15) and content.
pub fn parse_cp(m: &[u8]) -> Option<(u8, Cp<'_>)> {
    if m.first()? & 15 != PD_SMS {
        return None;
    }
    let cp = match *m.get(1)? {
        1 => Cp::Data(m.get(3..3 + *m.get(2)? as usize)?),
        4 => Cp::Ack,
        16 => Cp::Error(*m.get(2)?),
        _ => return None,
    };
    Some((m[0] >> 4, cp))
}

pub fn cp_ack(ti: u8) -> [u8; 2] {
    [ti << 4 | PD_SMS, 4]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rp<'a> {
    /// Network to phone: a DELIVER or STATUS-REPORT TPDU.
    Data { reference: u8, centre: Option<Address>, tpdu: &'a [u8] },
    Ack { reference: u8 },
    Error { reference: u8, cause: u8 },
}

/// Parse a relay message that came from the network.
pub fn parse_rp(m: &[u8]) -> Option<Rp<'_>> {
    let reference = *m.get(1)?;
    match m[0] & 7 {
        1 => {
            let (centre, n) = match *m.get(2)? {
                0 => (None, 1),
                _ => Address::from_smsc(&m[2..]).map(|(a, n)| (Some(a), n))?,
            };
            // the destination address is empty in this direction
            let rest = m.get(2 + n..)?;
            let skip = 1 + *rest.first()? as usize;
            let len = *rest.get(skip)? as usize;
            Some(Rp::Data { reference, centre, tpdu: rest.get(skip + 1..skip + 1 + len)? })
        }
        3 => Some(Rp::Ack { reference }),
        5 => Some(Rp::Error { reference, cause: *m.get(3)? & 0x7f }),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Message {
    buf: [u8; MAX],
    len: usize,
}

impl Message {
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
    fn cp_data(ti: u8, rp: &[&[u8]]) -> Option<Self> {
        let mut m = Message { buf: [0; MAX], len: 3 };
        for part in rp {
            m.buf.get_mut(m.len..m.len + part.len())?.copy_from_slice(part);
            m.len += part.len();
        }
        m.buf[..3].copy_from_slice(&[ti << 4 | PD_SMS, 1, (m.len - 3) as u8]);
        Some(m)
    }
}

/// A copy of a received CP message, None if it is longer than any this module knows.
pub fn keep(m: &[u8]) -> Option<Message> {
    let mut k = Message { buf: [0; MAX], len: m.len() };
    k.buf.get_mut(..m.len())?.copy_from_slice(m);
    Some(k)
}

/// CP-DATA carrying an SMS from the phone to the service centre.
pub fn send(ti: u8, reference: u8, centre: &Address, tpdu: &[u8]) -> Option<Message> {
    let mut sc = [0; 12];
    let n = centre.to_smsc(&mut sc)?;
    // empty originator address, then the service centre
    Message::cp_data(ti, &[&[0, reference, 0], &sc[..n], &[u8::try_from(tpdu.len()).ok()?], tpdu])
}

/// CP-DATA with the acknowledgement of a received SMS.
pub fn acknowledge(ti: u8, reference: u8) -> Option<Message> {
    Message::cp_data(ti, &[&[2, reference]])
}

/// CP-DATA refusing a received SMS, e.g. cause 22 = memory full.
pub fn refuse(ti: u8, reference: u8, cause: u8) -> Option<Message> {
    Message::cp_data(ti, &[&[4, reference, 1, cause]])
}
