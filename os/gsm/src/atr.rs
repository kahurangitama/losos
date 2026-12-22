//! Answer to reset (ISO 7816-3 §8). The bytes are taken one at a time because only the bytes themselves say how many follow.

pub const MAX: usize = 33;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Convention {
    Direct,
    Inverse,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The first byte is no TS character: wrong convention, wrong speed, or no card.
    BadTs(u8),
    TooLong,
}

#[derive(Clone, Copy, Debug)]
pub struct Atr {
    buf: [u8; MAX],
    len: usize,
    /// Total length known so far; grows with every TDi.
    want: usize,
    /// Position of the next T0/TDi that is still to be read.
    next_td: usize,
    history: usize,
    check: bool,
    /// Extra guard time N from TC1.
    pub guard: u8,
    /// Fi/Di from TA1 (0x11 = 372/1, the default).
    pub speed: u8,
    /// TA2 is there: the card insists on the parameters of the ATR.
    pub specific: bool,
}

impl Default for Atr {
    fn default() -> Self {
        Atr { buf: [0; MAX], len: 0, want: 2, next_td: 1, history: 0, check: false, guard: 0, speed: 0x11, specific: false }
    }
}

impl Atr {
    /// Take the next byte. `Ok(true)`: the ATR is complete.
    pub fn push(&mut self, b: u8) -> Result<bool, Error> {
        if self.len == 0 && b != 0x3b && b != 0x3f {
            return Err(Error::BadTs(b));
        }
        if self.len == MAX {
            return Err(Error::TooLong);
        }
        let at = self.len;
        self.buf[at] = b;
        self.len += 1;
        if at == self.next_td && at > 0 {
            if at == 1 {
                self.history = (b & 15) as usize;
            } else if b & 15 != 0 {
                self.check = true; // a protocol other than T=0 is offered: TCK follows
            }
            let n = (b >> 4).count_ones() as usize;
            // TA, TB, TC, TD follow in this order, those whose bit is set
            self.next_td = if b & 0x80 != 0 { at + n } else { usize::MAX };
            self.want = at + 1 + n;
            if self.next_td == usize::MAX {
                self.want += self.history + self.check as usize;
            }
            if self.want > MAX {
                return Err(Error::TooLong);
            }
        }
        if self.len == self.want && self.len > 1 && self.next_td == usize::MAX {
            self.read_parameters();
            return Ok(true);
        }
        Ok(false)
    }

    fn read_parameters(&mut self) {
        let (mut at, mut level) = (1, 1);
        loop {
            let y = self.buf[at] >> 4;
            let mut p = at;
            for bit in 0..3 {
                if y >> bit & 1 == 1 {
                    p += 1;
                    match (level, bit) {
                        (1, 0) => self.speed = self.buf[p],
                        (1, 2) => self.guard = self.buf[p],
                        (2, 0) => self.specific = true,
                        _ => {}
                    }
                }
            }
            if y & 8 == 0 {
                return;
            }
            at = p + 1;
            level += 1;
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
    pub fn convention(&self) -> Convention {
        if self.buf[0] == 0x3f { Convention::Inverse } else { Convention::Direct }
    }
    /// The check byte fits (always true for a card that only speaks T=0, which sends none).
    pub fn checksum_ok(&self) -> bool {
        !self.check || self.buf[1..self.len].iter().fold(0, |x, b| x ^ b) == 0
    }
}
