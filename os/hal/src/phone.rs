//! The passport of a phone: what a board is made of, as words inside the firmware image. The installer (`tools/profile`) reads it from the
//! phone's own software and puts it there; an image without one is for the board it was built for.
//!
//! | word | |
//! |---|---|
//! | 0 | [`MAGIC`] |
//! | 1 | how many words there are |
//! | 2 | [`sum`] of the words from 3 on |
//! | 3 | parts that were tried on this board, `Part` |
//! | 4 | GPIOs, a byte each, 0xff = none: torch, power bank |
//! | then | number of pins, then register and value of each |
//! | then | number of lines, then GPIO + level << 8 of each |
//! | then | 20 words: the vendor's code of the key at each of 40 places, 0xffff = none |
//! | then | number of panels, then each: id, width + height << 16, chip select, three words of times, bytes of its commands, the commands |
//!
//! Commands: 0, then ms (2 bytes) = wait; n, then n bytes = a command and its data.
use crate::{LcdBus, McuTiming};

pub const MAGIC: u32 = u32::from_le_bytes(*b"LPHN");
/// Room for it in the image.
pub const WORDS: usize = 1024;
pub const PLACES: usize = 40;

/// What stays off until somebody has tried it on that board: the wrong line could do harm.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Camera = 0,
    Modem = 1,
    Bluetooth = 2,
    Sound = 3,
    /// The headset detector tells "none" when there is none. Without this the sound always goes to the loudspeaker.
    Jack = 4,
    /// The loudspeaker was heard with amplifier A only, not with B.
    AmplifierA = 5,
}

#[derive(Clone, Copy)]
pub struct Phone<'a> {
    w: &'a [u32],
    lines: usize,
    keys: usize,
    panels: usize,
}

#[derive(Clone, Copy)]
pub struct Panel<'a> {
    /// The answer to 04h, 24 bits.
    pub id: u32,
    pub width: u16,
    pub height: u16,
    pub select: u32,
    pub timing: McuTiming,
    steps: &'a [u32],
    bytes: usize,
}

pub fn sum(w: &[u32]) -> u32 {
    w.iter().fold(w.len() as u32, |a: u32, w| a.rotate_left(3).wrapping_add(*w))
}

impl<'a> Phone<'a> {
    /// None if there is no passport, or a damaged one.
    pub fn new(w: &'a [u32]) -> Option<Self> {
        let n = *w.get(1)? as usize;
        if w[0] != MAGIC || n < 28 || n > w.len() || w[2] != sum(&w[3..n]) {
            return None;
        }
        let w = &w[..n];
        let lines = 6usize.checked_add((w[5] as usize).checked_mul(2)?)?;
        let keys = lines.checked_add(1)?.checked_add(*w.get(lines)? as usize)?;
        let panels = keys.checked_add(PLACES / 2)?;
        let p = Phone { w, lines, keys, panels };
        // all of them have to be whole
        (p.panels().count() == *w.get(panels)? as usize).then_some(p)
    }
    pub fn has(&self, part: Part) -> bool {
        self.w[3] >> part as u32 & 1 != 0
    }
    fn gpio(&self, i: usize) -> Option<usize> {
        let g = self.w[4].to_le_bytes()[i];
        (g != 0xff).then_some(g as usize)
    }
    pub fn torch(&self) -> Option<usize> {
        self.gpio(0)
    }
    pub fn power_bank(&self) -> Option<usize> {
        self.gpio(1)
    }
    pub fn pins(&self) -> impl Iterator<Item = (u32, u32)> + 'a {
        self.w[6..self.lines].chunks_exact(2).map(|p| (p[0], p[1]))
    }
    /// GPIOs that are outputs from the start, and their levels.
    pub fn lines(&self) -> impl Iterator<Item = (usize, bool)> + 'a {
        self.w[self.lines + 1..self.keys].iter().map(|l| ((l & 0xff) as usize, l >> 8 & 1 != 0))
    }
    /// The vendor's code of the key at a place (column * 5 + row).
    pub fn key(&self, place: usize) -> Option<u16> {
        let w = *self.w[self.keys..self.panels].get(place / 2)?;
        Some((w >> (place % 2 * 16)) as u16).filter(|k| *k != 0xffff)
    }
    /// Rows and columns that have keys.
    pub fn matrix(&self) -> (u32, u32) {
        (0..PLACES).filter(|p| self.key(*p).is_some()).fold((0, 0), |(r, c), p| (r | 1 << (p % 5), c | 1 << (p / 5)))
    }
    pub fn panels(&self) -> impl Iterator<Item = Panel<'a>> + 'a {
        let (w, mut at) = (self.w, self.panels + 1);
        let mut left = w.get(self.panels).copied().unwrap_or(0);
        core::iter::from_fn(move || {
            if left == 0 {
                return None;
            }
            left -= 1;
            let h = w.get(at..at + 7)?;
            let bytes = h[6] as usize;
            let steps = w.get(at + 7..(at + 7).checked_add(bytes.div_ceil(4))?)?;
            at += 7 + steps.len();
            let two = |v: u32| (v as u16, (v >> 16) as u16);
            let ((width, height), (rcss, rlpw), (rhpw, wcss), (wlpw, whpw)) = (two(h[1]), two(h[3]), two(h[4]), two(h[5]));
            Some(Panel { id: h[0], width, height, select: h[2], timing: McuTiming { rcss, rlpw, rhpw, wcss, wlpw, whpw }, steps, bytes })
        })
    }
}

impl Panel<'_> {
    /// Send its commands.
    pub fn init(&self, bus: &mut impl LcdBus) {
        let byte = |i: usize| if i < self.bytes { (self.steps[i / 4] >> (i % 4 * 8)) as u8 } else { 0 };
        let mut at = 0;
        while at < self.bytes {
            let n = byte(at) as usize;
            if n == 0 {
                bus.delay_ms(byte(at + 1) as u32 | (byte(at + 2) as u32) << 8);
                at += 3;
                continue;
            }
            bus.write_cmd(byte(at + 1));
            (at + 2..at + 1 + n).for_each(|i| bus.write_data(&[byte(i)]));
            at += 1 + n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_one_is_none() {
        let mut w = [0u32; WORDS];
        assert!(Phone::new(&w).is_none());
        // no pins, one line, no keys, no panels
        w[0] = MAGIC;
        (w[1], w[4], w[5], w[6], w[7]) = (29, 0xffff_ff15, 0, 1, 0x0101);
        w[8..28].fill(u32::MAX);
        w[2] = sum(&w[3..29]);
        let p = Phone::new(&w).unwrap();
        assert_eq!((p.torch(), p.power_bank(), p.lines().next(), p.matrix(), p.panels().count()), (Some(21), None, Some((1, true)), (0, 0), 0));
        assert!(!p.has(Part::Modem));
        for i in 0..29 {
            let mut bad = w;
            bad[i] ^= 0x100;
            assert!(Phone::new(&bad).is_none(), "{i}");
        }
        // lengths that lie, with a right sum
        for (i, v) in [(1, 5000), (5, u32::MAX), (5, 11), (6, u32::MAX), (28, 1), (28, u32::MAX)] {
            let mut bad = w;
            bad[i] = v;
            bad[2] = sum(&bad[3..29]);
            assert!(Phone::new(&bad).is_none(), "{i} {v}");
        }
    }
}
