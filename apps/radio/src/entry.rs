//! Names typed on the digit keys: press again for the next letter.
use crate::stations::Name;

const TAP_MS: u32 = 900;
const UK: [&str; 10] = [" 0", ".,-!'1", "абвгґ2", "деєжз3", "иіїйкл4", "мноп5", "рсту6", "фхцч7", "шщь8", "юя9"];
const EN: [&str; 10] = [" 0", ".,-!'1", "abc2", "def3", "ghi4", "jkl5", "mno6", "pqrs7", "tuv8", "wxyz9"];

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Uk,
    En,
    Digits,
}

pub struct Entry {
    pub mode: Mode,
    /// The key being tapped, the letter it is at, when it was pressed.
    tap: Option<(u8, usize, u32)>,
}

impl Entry {
    pub const fn new() -> Self {
        Entry { mode: Mode::Uk, tap: None }
    }
    pub fn next_mode(&mut self) {
        self.tap = None;
        self.mode = match self.mode {
            Mode::Uk => Mode::En,
            Mode::En => Mode::Digits,
            Mode::Digits => Mode::Uk,
        };
    }
    pub fn mode_name(&self) -> &'static str {
        match self.mode {
            Mode::Uk => "Абв",
            Mode::En => "Abc",
            Mode::Digits => "123",
        }
    }
    pub fn erase(&mut self, name: &mut Name) {
        self.tap = None;
        name.pop();
    }
    pub fn press(&mut self, name: &mut Name, digit: u8, now: u32) {
        let letters = match self.mode {
            Mode::Digits => {
                name.push((b'0' + digit) as char);
                return;
            }
            Mode::Uk => UK[digit as usize],
            Mode::En => EN[digit as usize],
        };
        let at = match self.tap {
            Some((k, i, t)) if k == digit && now.wrapping_sub(t) < TAP_MS => {
                name.pop();
                (i + 1) % letters.chars().count()
            }
            _ => 0,
        };
        let c = letters.chars().nth(at).unwrap_or(' ');
        let first = name.as_str().chars().last().is_none_or(|c| c == ' ');
        self.tap = name.push(if first { upper(c) } else { c }).then_some((digit, at, now));
    }
}

fn upper(c: char) -> char {
    let u = match c {
        'a'..='z' | 'а'..='я' => c as u32 - 32,
        'є' | 'і' | 'ї' => c as u32 - 80,
        'ґ' => c as u32 - 1,
        _ => return c,
    };
    char::from_u32(u).unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_choose_letters() {
        let (mut e, mut n) = (Entry::new(), Name::EMPTY);
        // Ніч 5: н (55), і (44), ч (7777), space, 5 in digits
        for (k, t) in [(5, 0), (5, 100), (4, 200), (4, 300), (7, 400), (7, 500), (7, 600), (7, 700), (0, 800)] {
            e.press(&mut n, k, t);
        }
        assert_eq!(n.as_str(), "Ніч ");
        e.press(&mut n, 4, 900);
        e.press(&mut n, 4, 1000);
        e.press(&mut n, 4, 1100);
        e.press(&mut n, 2, 1200);
        e.press(&mut n, 2, 1200 + TAP_MS); // too late: a new letter
        assert_eq!(n.as_str(), "Ніч Їаа");
        e.erase(&mut n);
        e.next_mode();
        e.press(&mut n, 9, 5000);
        e.next_mode();
        e.press(&mut n, 9, 5001);
        assert_eq!(n.as_str(), "Ніч Їаw9");
    }

    #[test]
    fn a_full_name_ends_the_tap() {
        let (mut e, mut n) = (Entry::new(), Name::EMPTY);
        for i in 0..20 {
            e.press(&mut n, 2, i * 2000);
        }
        let before = n;
        e.press(&mut n, 3, 50_000);
        e.press(&mut n, 3, 50_100);
        assert_eq!(n, before);
    }

    #[test]
    fn capitals() {
        assert_eq!("аяєіїґz1".chars().map(upper).collect::<String>(), "АЯЄІЇҐZ1");
    }
}
