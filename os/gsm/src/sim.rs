//! SIM card commands and files (GSM 11.11 / 3GPP TS 51.011), class 0xA0.
use crate::bcd::Digits;
use crate::t0::{self, exchange, Data, Port};

pub mod file {
    pub const MF: u16 = 0x3f00;
    pub const ICCID: u16 = 0x2fe2;
    pub const DF_GSM: u16 = 0x7f20;
    pub const IMSI: u16 = 0x6f07;
    pub const SPN: u16 = 0x6f46;
    pub const DF_TELECOM: u16 = 0x7f10;
    pub const ADN: u16 = 0x6f3a;
    pub const SMS: u16 = 0x6f3c;
    pub const SMSP: u16 = 0x6f42;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Link(t0::Error),
    NotFound,
    /// The PIN has to be entered first (or the access condition is never met).
    Locked,
    /// Wrong PIN, tries left.
    WrongPin,
    /// PIN blocked: needs the PUK.
    Blocked,
    /// Any other status word.
    Card(u16),
    /// The answer does not have the expected form.
    Format,
}

impl From<t0::Error> for Error {
    fn from(e: t0::Error) -> Self {
        Error::Link(e)
    }
}

/// An elementary file, from the answer to SELECT.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct File {
    pub size: u16,
    /// 0 for a transparent file.
    pub record: u8,
}

impl File {
    pub fn records(&self) -> u8 {
        if self.record == 0 { 0 } else { (self.size / self.record as u16).min(255) as u8 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PinState {
    pub enabled: bool,
    pub tries: u8,
}

const CLA: u8 = 0xa0;

pub struct Sim<P> {
    pub port: P,
}

impl<P: Port> Sim<P> {
    pub fn new(port: P) -> Self {
        Sim { port }
    }

    fn run(&mut self, ins: u8, p1: u8, p2: u8, data: Data) -> Result<u16, Error> {
        let sw = exchange(&mut self.port, [CLA, ins, p1, p2], data)?.0;
        match sw {
            // 91xx: fine, and a SIM toolkit command waits; 9Fxx: fine, xx bytes to fetch
            0x9000 | 0x9100..=0x91ff | 0x9f00..=0x9fff => Ok(sw),
            0x9404 => Err(Error::NotFound),
            0x9804 if ins == 0x20 => Err(Error::WrongPin),
            0x9804 => Err(Error::Locked),
            0x9840 => Err(Error::Blocked),
            _ => Err(Error::Card(sw)),
        }
    }

    /// SELECT, then fetch the description of what was selected. Returns its length in `out`.
    fn select_raw(&mut self, id: u16, out: &mut [u8; 34]) -> Result<usize, Error> {
        let sw = self.run(0xa4, 0, 0, Data::Out(&id.to_be_bytes()))?;
        if sw >> 8 != 0x9f {
            return Err(Error::Format);
        }
        let n = (sw & 0xff).min(out.len() as u16) as usize;
        if n == 0 {
            return Err(Error::Format);
        }
        self.run(0xc0, 0, 0, Data::In(&mut out[..n]))?;
        Ok(n)
    }

    /// Select a directory (`file::MF`, `file::DF_*`) and get the state of its PIN.
    pub fn select_dir(&mut self, id: u16) -> Result<PinState, Error> {
        let mut r = [0; 34];
        let n = self.select_raw(id, &mut r)?;
        if n < 19 || !matches!(r[6], 1 | 2) {
            return Err(Error::Format);
        }
        Ok(PinState { enabled: r[13] & 0x80 == 0, tries: r[18] & 15 })
    }

    pub fn select_file(&mut self, id: u16) -> Result<File, Error> {
        let mut r = [0; 34];
        let n = self.select_raw(id, &mut r)?;
        if n < 14 || r[6] != 4 {
            return Err(Error::Format);
        }
        let record = match r[13] {
            0 => 0,
            1 | 3 if n >= 15 && r[14] != 0 => r[14],
            _ => return Err(Error::Format),
        };
        Ok(File { size: u16::from_be_bytes([r[2], r[3]]), record })
    }

    /// Read `out.len()` bytes of the selected transparent file.
    pub fn read(&mut self, offset: u16, out: &mut [u8]) -> Result<(), Error> {
        self.run(0xb0, (offset >> 8) as u8, offset as u8, Data::In(out)).map(|_| ())
    }
    /// Read record `n` (from 1) of the selected file; `out` must have the record length.
    pub fn read_record(&mut self, n: u8, out: &mut [u8]) -> Result<(), Error> {
        self.run(0xb2, n, 4, Data::In(out)).map(|_| ())
    }
    /// Overwrite record `n`; `data` must have the record length.
    pub fn write_record(&mut self, n: u8, data: &[u8]) -> Result<(), Error> {
        self.run(0xdc, n, 4, Data::Out(data)).map(|_| ())
    }

    /// Enter the PIN. Every wrong try counts: three block the card, so never call this without the user typing the PIN.
    pub fn verify_pin(&mut self, pin: &str) -> Result<(), Error> {
        let mut b = [0xff; 8];
        if !(4..=8).contains(&pin.len()) || !pin.bytes().all(|c| c.is_ascii_digit()) {
            return Err(Error::Format);
        }
        b[..pin.len()].copy_from_slice(pin.as_bytes());
        self.run(0x20, 0, 1, Data::Out(&b)).map(|_| ())
    }

    /// RUN GSM ALGORITHM (with `DF_GSM` selected): the network's challenge gives SRES and the cipher key Kc.
    pub fn authenticate(&mut self, rand: &[u8; 16]) -> Result<([u8; 4], [u8; 8]), Error> {
        let sw = self.run(0x88, 0, 0, Data::Out(rand))?;
        if sw != 0x9f0c {
            return Err(Error::Format);
        }
        let mut r = [0; 12];
        self.run(0xc0, 0, 0, Data::In(&mut r))?;
        let (mut sres, mut kc) = ([0; 4], [0; 8]);
        sres.copy_from_slice(&r[..4]);
        kc.copy_from_slice(&r[4..]);
        Ok((sres, kc))
    }

    /// The card's serial number; readable without a PIN. Selects the root directory.
    pub fn iccid(&mut self) -> Result<Digits, Error> {
        self.select_dir(file::MF)?;
        self.select_file(file::ICCID)?;
        let mut b = [0; 10];
        self.read(0, &mut b)?;
        Ok(Digits::unpack(&b))
    }

    /// Selects `DF_GSM`.
    pub fn imsi(&mut self) -> Result<Digits, Error> {
        self.select_dir(file::DF_GSM)?;
        self.select_file(file::IMSI)?;
        let mut b = [0; 9];
        self.read(0, &mut b)?;
        parse_imsi(&b).ok_or(Error::Format)
    }

    /// Operator name stored on the card, as SIM alphabet bytes for `alpha`. Returns its length; needs `DF_GSM` selected.
    pub fn operator_name(&mut self, out: &mut [u8; 16]) -> Result<usize, Error> {
        self.select_file(file::SPN)?;
        let mut b = [0; 17];
        self.read(0, &mut b)?;
        out.copy_from_slice(&b[1..]);
        Ok(out.iter().position(|&c| c == 0xff).unwrap_or(16))
    }

    /// The SMS centre's number from the first parameter record; `None` if the card has none. Needs `DF_TELECOM` selected.
    pub fn sms_centre(&mut self) -> Result<Option<crate::tpdu::Address>, Error> {
        let f = self.select_file(file::SMSP)?;
        if f.record < 28 {
            return Err(Error::Format);
        }
        let mut b = [0; 255];
        let b = &mut b[..f.record as usize];
        self.read_record(1, b)?;
        let p = &b[b.len() - 28..];
        // parameter indicators: bit 1 = 0 means the service centre address is there
        Ok(if p[0] & 2 != 0 { None } else { crate::tpdu::Address::from_smsc(&p[13..25]).map(|a| a.0) })
    }
}

/// EF_IMSI: a length byte, then digits, the first of which shares its byte with the type nibble.
pub fn parse_imsi(b: &[u8]) -> Option<Digits> {
    let n = *b.first()? as usize;
    let d = Digits::unpack_from(b.get(1..1 + n)?, 1);
    (6..=15).contains(&d.len()).then_some(d)
}

/// Text in a SIM file (GSM 11.11 annex B): GSM alphabet, one character per byte, or one of three UCS-2 forms.
pub fn alpha(b: &[u8], out: &mut dyn FnMut(char)) {
    let end = b.iter().position(|&c| c == 0xff).unwrap_or(b.len());
    let ucs = |u: u16| char::from_u32(u as u32).unwrap_or('\u{fffd}');
    let packed = |body: &[u8], base: u16, out: &mut dyn FnMut(char)| {
        for &c in body {
            if c & 0x80 != 0 { out(ucs(base.wrapping_add((c & 0x7f) as u16))) } else { crate::gsm7::decode(&[c], out) }
        }
    };
    match b.first() {
        // here 0xff may be half a character: only an 0xffff pair ends the text
        Some(0x80) => b[1..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).take_while(|&u| u != 0xffff).for_each(|u| out(ucs(u))),
        Some(0x81) if b.len() >= 3 => packed(&b[3..(3 + b[1] as usize).min(b.len())], (b[2] as u16) << 7, out),
        Some(0x82) if b.len() >= 4 => packed(&b[4..(4 + b[1] as usize).min(b.len())], u16::from_be_bytes([b[2], b[3]]), out),
        _ => crate::gsm7::decode(&b[..end], out),
    }
}
