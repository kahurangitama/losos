//! Calculator engine: fixed-point decimal (value * 10^4 in an i64), no floating point.
//! Up to 8 typed digits (max 4 after the point); results up to 9 integer digits, else Error.
//! Operators execute immediately (2 + 3 x 4 = 20), like a basic pocket calculator.

pub const S: i64 = 10_000;
const LIMIT: i64 = 10_000_000_000_000; // |value| < 10^9 (scaled by S)
const MAX_DIGITS: u8 = 8;
const MAX_FRAC: u8 = 4;
const POW10: [i64; 5] = [1, 10, 100, 1000, 10_000];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

impl Op {
    pub fn symbol(self) -> &'static str {
        match self {
            Op::Add => "+",
            Op::Sub => "-",
            Op::Mul => "x",
            Op::Div => "/",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    Digit(u8),
    Point,
    Neg,
    Back,
    Clear,
    Op(Op),
    Equals,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Entry,
    Result,
    Error,
}

pub struct Calc {
    mode: Mode,
    acc: i64,
    op: Option<Op>,
    mant: i64, // typed digits as an integer
    frac: u8,  // digits typed after the point
    point: bool,
    nd: u8, // significant typed digits
    neg: bool,
}

fn apply(a: i64, op: Op, b: i64) -> Option<i64> {
    let r = match op {
        Op::Add => a.checked_add(b)?,
        Op::Sub => a.checked_sub(b)?,
        Op::Mul => {
            let p = a as i128 * b as i128;
            let r = (p.abs() + (S / 2) as i128) / S as i128;
            (if p < 0 { -r } else { r }) as i64
        }
        Op::Div => {
            if b == 0 {
                return None;
            }
            let n = a.abs() as i128 * S as i128 + (b.abs() / 2) as i128;
            let r = n / b.abs() as i128;
            (if (a < 0) != (b < 0) { -r } else { r }) as i64
        }
    };
    (r.abs() < LIMIT).then_some(r)
}

impl Calc {
    pub const fn new() -> Self {
        Calc { mode: Mode::Entry, acc: 0, op: None, mant: 0, frac: 0, point: false, nd: 0, neg: false }
    }

    fn reset_entry(&mut self) {
        self.mant = 0;
        self.frac = 0;
        self.point = false;
        self.nd = 0;
        self.neg = false;
    }

    fn entry_value(&self) -> i64 {
        let v = self.mant * POW10[(MAX_FRAC - self.frac) as usize];
        if self.neg { -v } else { v }
    }

    /// Start typing a fresh number if the display currently shows a result.
    fn begin_entry(&mut self) {
        if self.mode == Mode::Error {
            *self = Calc::new();
        } else if self.mode == Mode::Result {
            self.reset_entry();
            self.mode = Mode::Entry;
        }
    }

    pub fn press(&mut self, i: Input) {
        match i {
            Input::Digit(d) => {
                self.begin_entry();
                if self.mant == 0 && !self.point {
                    self.mant = d as i64;
                    self.nd = (d != 0) as u8;
                } else if self.nd < MAX_DIGITS && (!self.point || self.frac < MAX_FRAC) {
                    self.mant = self.mant * 10 + d as i64;
                    self.nd += 1;
                    self.frac += self.point as u8;
                }
            }
            Input::Point => {
                self.begin_entry();
                self.point = true;
            }
            Input::Neg => match self.mode {
                Mode::Entry => self.neg = !self.neg,
                Mode::Result => self.acc = -self.acc,
                Mode::Error => {}
            },
            Input::Back => match self.mode {
                Mode::Entry => {
                    if self.frac > 0 {
                        self.mant /= 10;
                        self.frac -= 1;
                        self.nd = self.nd.saturating_sub(1);
                    } else if self.point {
                        self.point = false;
                    } else {
                        self.mant /= 10;
                        self.nd = self.nd.saturating_sub(1);
                    }
                }
                Mode::Error => *self = Calc::new(),
                Mode::Result => {}
            },
            Input::Clear => *self = Calc::new(),
            Input::Op(o) => {
                if self.mode == Mode::Error {
                    return;
                }
                if self.mode == Mode::Entry {
                    let b = self.entry_value();
                    match self.op {
                        Some(p) => match apply(self.acc, p, b) {
                            Some(r) => self.acc = r,
                            None => {
                                self.mode = Mode::Error;
                                return;
                            }
                        },
                        None => self.acc = b,
                    }
                    self.mode = Mode::Result;
                }
                self.op = Some(o);
            }
            Input::Equals => {
                if self.mode != Mode::Entry {
                    return;
                }
                let b = self.entry_value();
                match self.op.take() {
                    Some(p) => match apply(self.acc, p, b) {
                        Some(r) => {
                            self.acc = r;
                            self.mode = Mode::Result;
                        }
                        None => self.mode = Mode::Error,
                    },
                    None => {
                        self.acc = b;
                        self.mode = Mode::Result;
                    }
                }
            }
        }
    }

    /// Operand/operator waiting for the number being typed (shown above the display).
    pub fn pending(&self) -> Option<(i64, Op)> {
        match (self.op, self.mode) {
            (Some(o), Mode::Entry | Mode::Result) => Some((self.acc, o)),
            _ => None,
        }
    }

    /// Text for the main display line.
    pub fn display<'a>(&self, buf: &'a mut [u8; 24]) -> &'a str {
        match self.mode {
            Mode::Error => "Error",
            Mode::Result => format_value(self.acc, buf),
            Mode::Entry => {
                let mut n = 0;
                if self.neg {
                    buf[n] = b'-';
                    n += 1;
                }
                let p = POW10[self.frac as usize];
                n = put_u64(buf, n, (self.mant / p) as u64, 1);
                if self.point {
                    buf[n] = b'.';
                    n += 1;
                    if self.frac > 0 {
                        n = put_u64(buf, n, (self.mant % p) as u64, self.frac as usize);
                    }
                }
                core::str::from_utf8(&buf[..n]).unwrap_or("?")
            }
        }
    }
}

/// Write `v` zero-padded to `min_width` digits at `buf[at..]`; returns the new length.
fn put_u64(buf: &mut [u8; 24], at: usize, mut v: u64, min_width: usize) -> usize {
    let mut tmp = [0u8; 20];
    let mut n = 0;
    while v > 0 || n < min_width {
        tmp[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    for i in 0..n {
        buf[at + i] = tmp[n - 1 - i];
    }
    at + n
}

/// Format a scaled value, trimming trailing fractional zeros.
pub fn format_value(v: i64, buf: &mut [u8; 24]) -> &str {
    let mut n = 0;
    if v < 0 {
        buf[n] = b'-';
        n += 1;
    }
    let a = v.unsigned_abs();
    n = put_u64(buf, n, a / S as u64, 1);
    let mut f = a % S as u64;
    if f != 0 {
        let mut w = MAX_FRAC as usize;
        while f % 10 == 0 {
            f /= 10;
            w -= 1;
        }
        buf[n] = b'.';
        n += 1;
        n = put_u64(buf, n, f, w);
    }
    core::str::from_utf8(&buf[..n]).unwrap_or("?")
}

#[cfg(test)]
mod tests {
    use super::*;
    use Input::*;

    fn run(seq: &[Input]) -> std::string::String {
        let mut c = Calc::new();
        for &i in seq {
            c.press(i);
        }
        let mut b = [0u8; 24];
        c.display(&mut b).to_string()
    }
    fn num(s: &str) -> std::vec::Vec<Input> {
        s.chars().map(|ch| if ch == '.' { Point } else { Digit(ch as u8 - b'0') }).collect()
    }
    fn calc(parts: &[&str]) -> std::string::String {
        // parts alternate: number, op char (+-*/), number, ..., ending with "="
        let mut seq = vec![];
        for p in parts {
            match *p {
                "+" => seq.push(Op(super::Op::Add)),
                "-" => seq.push(Op(super::Op::Sub)),
                "*" => seq.push(Op(super::Op::Mul)),
                "/" => seq.push(Op(super::Op::Div)),
                "=" => seq.push(Equals),
                "n" => seq.push(Neg),
                n => seq.extend(num(n)),
            }
        }
        run(&seq)
    }

    #[test]
    fn typing_and_display() {
        assert_eq!(calc(&["0"]), "0");
        assert_eq!(calc(&["007"]), "7");
        assert_eq!(calc(&["3."]), "3.");
        assert_eq!(calc(&["3.0"]), "3.0");
        assert_eq!(calc(&[".5"]), "0.5");
        assert_eq!(calc(&["12.3456789"]), "12.3456"); // 4 decimals max
        assert_eq!(calc(&["123456789"]), "12345678"); // 8 digits max
        assert_eq!(calc(&["5", "n"]), "-5");
    }

    #[test]
    fn basic_arithmetic() {
        assert_eq!(calc(&["2", "+", "3", "="]), "5");
        assert_eq!(calc(&["10", "-", "4", "="]), "6");
        assert_eq!(calc(&["7", "*", "6", "="]), "42");
        assert_eq!(calc(&["10", "/", "4", "="]), "2.5");
        assert_eq!(calc(&["5", "-", "8", "="]), "-3");
    }

    #[test]
    fn decimals_are_exact_and_rounded() {
        assert_eq!(calc(&["0.1", "+", "0.2", "="]), "0.3");
        assert_eq!(calc(&["1", "/", "3", "="]), "0.3333");
        assert_eq!(calc(&["2", "/", "3", "="]), "0.6667");
        assert_eq!(calc(&["1.5", "*", "1.5", "="]), "2.25");
        assert_eq!(calc(&["0.0001", "*", "0.5", "="]), "0.0001"); // 0.00005 rounds half up
        assert_eq!(calc(&["5", "n", "/", "3", "="]), "-1.6667");
        assert_eq!(calc(&["5", "/", "3", "n", "="]), "-1.6667");
    }

    #[test]
    fn operators_execute_immediately() {
        assert_eq!(calc(&["2", "+", "3", "*", "4", "="]), "20");
        // intermediate result shown when the next operator is pressed
        assert_eq!(calc(&["2", "+", "3", "*"]), "5");
        // pressing another operator just replaces the pending one
        assert_eq!(calc(&["6", "+", "*", "2", "="]), "12");
        // continue from a result
        assert_eq!(calc(&["2", "+", "3", "=", "*", "4", "="]), "20");
        // digit after '=' starts a new number
        assert_eq!(calc(&["2", "+", "3", "=", "9"]), "9");
    }

    #[test]
    fn errors_and_limits() {
        assert_eq!(calc(&["7", "/", "0", "="]), "Error");
        assert_eq!(calc(&["99999999", "*", "99999999", "="]), "Error"); // > 9 integer digits
        assert_eq!(calc(&["99999999", "+", "99999999", "="]), "199999998");
        // Error clears on the next digit; operators ignored meanwhile
        assert_eq!(calc(&["7", "/", "0", "=", "+", "5"]), "5");
    }

    #[test]
    fn backspace_and_clear() {
        let mut s = num("12.34");
        s.push(Back);
        assert_eq!(run(&s), "12.3");
        s.push(Back);
        s.push(Back);
        assert_eq!(run(&s), "12");
        s.push(Back);
        s.push(Back);
        assert_eq!(run(&s), "0");
        assert_eq!(run(&[Digit(5), Op(super::Op::Add), Digit(3), Clear]), "0");
        let mut c = Calc::new();
        c.press(Digit(5));
        c.press(Op(super::Op::Add));
        assert_eq!(c.pending(), Some((5 * S, super::Op::Add)));
    }

    #[test]
    fn negative_formatting() {
        let mut b = [0u8; 24];
        assert_eq!(format_value(-12_5000, &mut b), "-12.5");
        assert_eq!(format_value(1, &mut b), "0.0001");
        assert_eq!(format_value(0, &mut b), "0");
        assert_eq!(format_value(10_050_000, &mut b), "1005");
        assert_eq!(format_value(1_0500, &mut b), "1.05");
    }
}
