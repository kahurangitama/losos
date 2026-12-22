use sc_gsm::atr::{Atr, Convention, Error as AtrError};
use sc_gsm::sim::{self, file, Error, Sim};
use sc_gsm::t0::{self, Port};
use std::collections::{HashMap, VecDeque};

/// A card that follows the T=0 rules strictly: it sends data only when asked, one procedure byte at a time.
#[derive(Default)]
struct Card {
    files: HashMap<u16, (Vec<u8>, u8)>, // content, record length
    current: u16,
    answer: Vec<u8>,
    header: Vec<u8>,
    body: Vec<u8>,
    tx: VecDeque<u8>,
    /// ask for data byte by byte (complemented INS), with a NULL before each
    slow: bool,
    pin: Option<&'static str>,
    tries: u8,
    commands: Vec<u8>,
}

impl Card {
    fn sw(&mut self, sw: u16) {
        self.tx.extend(sw.to_be_bytes());
        self.header.clear();
        self.body.clear();
    }
    fn reply(&mut self, data: &[u8]) {
        let ins = self.header[1];
        if self.slow {
            data.iter().for_each(|&b| self.tx.extend([0x60, !ins, b]));
        } else {
            self.tx.push_back(ins);
            self.tx.extend(data);
        }
        self.sw(0x9000);
    }
    fn byte(&mut self, b: u8) {
        if self.header.len() < 5 {
            self.header.push(b);
            if self.header.len() < 5 {
                return;
            }
            assert_eq!(self.header[0], 0xa0);
            self.commands.push(self.header[1]);
            let (p1, p2, n) = (self.header[2], self.header[3], self.header[4] as usize);
            match self.header[1] {
                0xa4 | 0x20 | 0x88 => self.tx.push_back(if self.slow { !self.header[1] } else { self.header[1] }),
                0xc0 => { let a = self.answer.clone(); self.reply(&a[..n]) }
                0xb0 | 0xb2 if self.pin.is_some() && self.current != file::ICCID => self.sw(0x9804),
                0xb0 => { let o = (p1 as usize) << 8 | p2 as usize; let d = self.files[&self.current].0[o..o + n].to_vec(); self.reply(&d) }
                0xb2 => { let o = (p1 as usize - 1) * n; let d = self.files[&self.current].0[o..o + n].to_vec(); self.reply(&d) }
                _ => self.sw(0x6d00),
            }
            return;
        }
        self.body.push(b);
        if self.body.len() < self.header[4] as usize {
            if self.slow {
                self.tx.push_back(!self.header[1]);
            }
            return;
        }
        match self.header[1] {
            0xa4 => {
                let id = u16::from_be_bytes([self.body[0], self.body[1]]);
                if id == file::MF || id >> 8 == 0x7f {
                    self.answer = vec![0; 22];
                    self.answer[6] = 2;
                    self.answer[13] = if self.pin.is_some() { 0 } else { 0x80 };
                    self.answer[18] = 0x80 | self.tries;
                } else if let Some((d, rec)) = self.files.get(&id) {
                    self.answer = vec![0; 15];
                    self.answer[2..4].copy_from_slice(&(d.len() as u16).to_be_bytes());
                    self.answer[6] = 4;
                    self.answer[13] = (*rec != 0) as u8;
                    self.answer[14] = *rec;
                } else {
                    return self.sw(0x9404);
                }
                self.current = id;
                self.sw(0x9f00 | self.answer.len() as u16)
            }
            0x20 => {
                let ok = self.pin.is_some_and(|p| self.body.starts_with(p.as_bytes()));
                if ok { self.pin = None } else { self.tries -= 1 }
                self.sw(if ok { 0x9000 } else if self.tries == 0 { 0x9840 } else { 0x9804 })
            }
            _ => { self.answer = (1..=12).collect(); self.sw(0x9f0c) }
        }
    }
}
impl Port for Card {
    fn send(&mut self, b: &[u8]) -> bool {
        assert!(self.tx.is_empty(), "sent while the card was talking");
        b.iter().for_each(|&b| self.byte(b));
        true
    }
    fn recv(&mut self) -> Option<u8> {
        self.tx.pop_front()
    }
}

fn card() -> Card {
    let mut c = Card { tries: 3, ..Card::default() };
    c.files.insert(file::ICCID, (vec![0x98, 0x83, 0x03, 0x10, 0x32, 0x54, 0x76, 0x98, 0x10, 0xf2], 0));
    c.files.insert(file::IMSI, (vec![8, 0x29, 0x55, 0x30, 0x10, 0x32, 0x54, 0x76, 0x98], 0));
    let mut spn = vec![1];
    spn.extend(b"Test");
    spn.resize(17, 0xff);
    c.files.insert(file::SPN, (spn, 0));
    let mut p = vec![0xff; 12 + 28];
    p[12] = 0xfd;
    p[25..33].copy_from_slice(&[7, 0x91, 0x83, 0x60, 0x27, 0x20, 0x11, 0x11]);
    c.files.insert(file::SMSP, (p, 40));
    c.files.insert(file::SMS, (vec![0; 176 * 10], 176));
    c
}

#[test]
fn reads_the_identity_files() {
    for slow in [false, true] {
        let mut s = Sim::new(Card { slow, ..card() });
        assert_eq!(s.iccid().unwrap().as_str(), "8938300123456789012");
        assert_eq!(s.imsi().unwrap().as_str(), "255030123456789");
        let mut name = [0; 16];
        let n = s.operator_name(&mut name).unwrap();
        assert_eq!(&name[..n], b"Test");
        assert!(!s.select_dir(file::DF_TELECOM).unwrap().enabled);
        assert_eq!(s.sms_centre().unwrap().unwrap().digits.as_str(), "380672021111".to_string());
        assert_eq!(s.select_file(file::SMS).unwrap().records(), 10);
        assert_eq!(s.select_file(0x6fff), Err(Error::NotFound));
        assert_eq!(s.authenticate(&[0; 16]).unwrap(), ([1, 2, 3, 4], [5, 6, 7, 8, 9, 10, 11, 12]));
        assert!(!s.port.commands.contains(&0x20), "nothing but verify_pin may try a PIN");
    }
}

#[test]
fn pin_is_needed_and_counted() {
    let mut s = Sim::new(Card { pin: Some("1234"), ..card() });
    let p = s.select_dir(file::MF).unwrap();
    assert!(p.enabled && p.tries == 3);
    assert!(s.iccid().is_ok());
    assert_eq!(s.imsi(), Err(Error::Locked));
    assert_eq!(s.verify_pin("12"), Err(Error::Format)); // refused here, costs no try
    assert_eq!(s.verify_pin("0000"), Err(Error::WrongPin));
    assert_eq!(s.port.tries, 2);
    assert_eq!(s.verify_pin("1234"), Ok(()));
    assert!(s.imsi().is_ok());
}

struct Script(VecDeque<u8>);
impl Port for Script {
    fn send(&mut self, _: &[u8]) -> bool {
        true
    }
    fn recv(&mut self) -> Option<u8> {
        self.0.pop_front()
    }
}
fn read4(bytes: &[u8]) -> Result<t0::Status, t0::Error> {
    t0::exchange(&mut Script(bytes.iter().copied().collect()), [0xa0, 0xb0, 0, 0], t0::Data::In(&mut [0; 4]))
}

#[test]
fn broken_cards_end_in_an_error() {
    assert_eq!(read4(&[]), Err(t0::Error::Timeout));
    assert_eq!(read4(&[0xb0, 1, 2]), Err(t0::Error::Timeout));
    assert_eq!(read4(&[0x33]), Err(t0::Error::Procedure(0x33)));
    assert_eq!(read4(&[0x60; 100]), Err(t0::Error::Stuck));
    assert_eq!(read4(&[0xb0, 1, 2, 3, 4, 0xb0]), Err(t0::Error::Procedure(0xb0)));
    assert_eq!(read4(&[0x60, 0x94, 0x04]), Ok(t0::Status(0x9404)));
}

fn atr(bytes: &[u8]) -> Atr {
    let mut a = Atr::default();
    for (i, &b) in bytes.iter().enumerate() {
        assert_eq!(a.push(b), Ok(i + 1 == bytes.len()), "byte {i}");
    }
    a
}

#[test]
fn atr_lengths_and_parameters() {
    let a = atr(&[0x3b, 0x00]);
    assert_eq!((a.speed, a.guard, a.convention()), (0x11, 0, Convention::Direct));
    // TA1 TC1, 2 historical bytes, inverse convention
    let a = atr(&[0x3f, 0x52, 0x95, 0x05, 1, 2]);
    assert_eq!((a.speed, a.guard, a.convention(), a.specific), (0x95, 5, Convention::Inverse, false));
    // TA1 TD1(T=0) TD2(T=15) TA3, 1 historical byte, TCK
    let mut b = vec![0x3b, 0x91, 0x96, 0x80, 0x1f, 0xc7, 0x80];
    b.push(b[1..].iter().fold(0, |x, v| x ^ v));
    let a = atr(&b);
    assert!(a.checksum_ok() && a.speed == 0x96);
    *b.last_mut().unwrap() ^= 1;
    assert!(!atr(&b).checksum_ok());
    assert_eq!(Atr::default().push(0x03), Err(AtrError::BadTs(3)));
}

#[test]
fn sim_text_forms() {
    let get = |b: &[u8]| { let mut s = String::new(); sim::alpha(b, &mut |c| s.push(c)); s };
    assert_eq!(get(b"Anna\xff\xff"), "Anna");
    assert_eq!(get(&[0x80, 0x04, 0x1e, 0x04, 0x3b, 0xff, 0xff]), "Ол");
    assert_eq!(get(&[0x81, 3, 0x08, 0x9e, b'a', 0xbb, 0xff]), "Оaл");
    assert_eq!(get(&[0x82, 2, 0x04, 0x10, 0x80, 0x81]), "АБ");
}
