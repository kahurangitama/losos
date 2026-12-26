//! The course of time on a packet channel (3GPP TS 45.002, 6.3.2.2; TS 44.060, 10.4.5): blocks of four frames, three in 13
//! frames, the 13th without one. And which blocks given to the DSP really went out.
use crate::rlc::BLOCK;

/// The part of a block a frame of the network is, 0-3.
pub fn part(frame: u32) -> Option<u8> {
    let at = frame % 13;
    (at < 12).then_some(at as u8 % 4)
}

/// The first frame of the block to answer in, `after` frames (see `rlc::Header`) after the block that asked.
pub fn answer(first: u32, after: u8) -> u32 {
    let at = first + after as u32;
    if part(at) == Some(0) { at } else { at + 1 }
}

/// The frame a starting time (T1 mod 32, T3, T2) means (TS 44.018, 10.5.2.38); one that has passed gives `now`.
pub fn start(now: u32, (t1, t3, t2): (u8, u8, u8)) -> u32 {
    const ROUND: u32 = 32 * 1326;
    let that = |f: &u32| f % 1326 % 51 == t3 as u32 && f % 1326 % 26 == t2 as u32 && f / 1326 % 32 == t1 as u32;
    // a quarter of a round ahead at most
    (now..now + ROUND / 4).find(that).unwrap_or(now)
}

type Block = [u8; BLOCK];

/// Blocks given to the DSP that wait for their turn, with frame and slot, and those to be given again. The DSP numbers them by
/// its own frames.
#[derive(Default)]
pub struct Handed {
    waiting: [Option<(u32, u8, Block)>; 16],
    again: [Option<Block>; 16],
}

impl Handed {
    pub fn add(&mut self, frame: u32, slot: u8, block: Block) {
        if let Some(w) = self.waiting.iter_mut().find(|w| w.is_none()) {
            *w = Some((frame, slot, block));
        }
    }
    /// How many wait in this slot, and the frame of the oldest.
    pub fn pending(&self, slot: u8) -> (u8, u32) {
        let mut all = self.waiting.iter().flatten().filter(|w| w.1 == slot);
        let first = all.next();
        (first.is_some() as u8 + all.count() as u8, first.map_or(0, |w| w.0))
    }
    /// Four for each of the `slots` we send in are under way.
    pub fn full(&self, slots: u8) -> bool {
        self.waiting.iter().flatten().count() >= self.waiting.len().min(4 * slots as usize)
    }
    fn missed(&mut self, block: Block) {
        if let Some(a) = self.again.iter_mut().find(|a| a.is_none()) {
            *a = Some(block);
        }
    }
    /// The DSP tells of the block in `frame` (only the lower 24 bits count, any frame of the block) whether it went out.
    /// Without a slot it is the first one of that frame. False = not one of ours.
    pub fn report(&mut self, frame: u32, slot: Option<u8>, sent: bool) -> bool {
        let Some(i) = self.waiting.iter().position(|w| w.is_some_and(|(f, s, _)| frame.wrapping_sub(f) & 0xff_ffff < 5 && slot.is_none_or(|slot| slot == s))) else { return false };
        let Some((.., block)) = self.waiting[i].take() else { return false };
        self.close(i);
        if !sent {
            self.missed(block);
        }
        true
    }
    /// The DSP is at frame `now`: what nobody told of for so long did not go out.
    pub fn tick(&mut self, now: u32) {
        while let Some((.., block)) = self.waiting[0].filter(|w| now > w.0 + 12) {
            self.waiting[0] = None;
            self.close(0);
            self.missed(block);
        }
    }
    fn close(&mut self, i: usize) {
        self.waiting[i..].rotate_left(1);
    }
    /// The oldest block to be given again.
    pub fn again(&mut self) -> Option<Block> {
        let b = self.again[0].take();
        self.again.rotate_left(1);
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time() {
        assert_eq!([0, 3, 4, 11, 12, 13].map(part), [Some(0), Some(3), Some(0), Some(3), None, Some(0)]);
        // every answer is due at the beginning of a block
        for first in [0, 4, 8] {
            for after in [13, 17, 21, 26] {
                let at = answer(first, after);
                assert!(part(at) == Some(0) && at - first - after as u32 <= 1, "{first} {after}");
            }
        }
        let f = 2_000_000u32;
        let told = (f / 1326 % 32, f % 51, f % 26);
        let told = (told.0 as u8, told.1 as u8, told.2 as u8);
        assert_eq!([f - 60, f, f - 5000].map(|now| start(now, told)), [f; 3]);
        assert_eq!(start(f + 3, told), f + 3);
    }

    #[test]
    fn what_was_not_sent_is_given_again() {
        let mut h = Handed::default();
        for i in 0..4 {
            assert!(!h.full(1));
            h.add(100 + 4 * i, 3, [i as u8; BLOCK]);
        }
        assert!(h.full(1) && !h.full(2));
        assert!(!h.report(100, Some(4), true));
        assert!(h.report(100, Some(3), true) && h.report(107, None, false) && !h.report(100, None, true));
        h.tick(121);
        assert_eq!(h.again(), Some([1; BLOCK]));
        assert_eq!(h.again(), Some([2; BLOCK]));
        assert_eq!(h.again(), None);
        assert!(h.report(112, None, true) && !h.full(1));
        h.tick(500);
        assert_eq!(h.again(), None);
        // the DSP tells 24 bits
        h.add(0x100_0002, 3, [9; BLOCK]);
        assert!(h.report(2, None, false) && h.again() == Some([9; BLOCK]));
        // two slots in the same frames
        h.add(600, 3, [1; BLOCK]);
        h.add(600, 4, [2; BLOCK]);
        assert_eq!((h.pending(3), h.pending(5)), ((1, 600), (0, 0)));
        assert!(h.report(601, Some(4), true) && !h.report(601, Some(4), true));
        h.tick(613);
        assert_eq!((h.again(), h.again()), (Some([1; BLOCK]), None));
    }
}
