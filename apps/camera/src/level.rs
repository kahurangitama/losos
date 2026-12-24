//! Brings the sound of a film to a level that can be heard: the microphone gives speech at only a few hundred of 32767.

/// What the loudest sample of a block is raised to.
const LOUD: i32 = 16_000;
/// The most it is raised by, in 1/256. In a quiet room there is only noise (peaks below `NOISE`), which is raised less.
const MOST: i32 = 14 * 256;
const NOISE: i32 = 110;
const MOST_NOISE: i32 = 4 * 256;
/// Samples over which the gain comes down when something loud starts.
const DOWN: i32 = 32;

pub struct Level(i32);

impl Level {
    pub const fn new() -> Self {
        Level(MOST_NOISE)
    }

    /// Down at once, up slowly (twice as loud in 0.7 s at blocks of 32 ms).
    pub fn run(&mut self, pcm: &mut [i16]) {
        let peak = pcm.iter().map(|x| (*x as i32).abs()).max().unwrap_or(0);
        let most = if peak < NOISE { MOST_NOISE } else { MOST };
        let want = (LOUD * 256 / peak.max(1)).min(most);
        let from = self.0;
        // after speech the noise comes back slowly too
        let to = if want > from { (from + from / 32 + 1).min(want) } else if peak < NOISE { from - (from - want) / 16 } else { want };
        let ramp = if to < from { DOWN } else { pcm.len() as i32 };
        for (i, x) in pcm.iter_mut().enumerate() {
            let gain = from + (to - from) * (i as i32).min(ramp) / ramp;
            *x = (*x as i32 * gain >> 8).clamp(-32_767, 32_767) as i16;
        }
        self.0 = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blocks of a tone with this peak; the peak of the last one that comes out.
    fn tone(l: &mut Level, peak: i32, blocks: usize) -> i32 {
        let mut out = 0;
        for _ in 0..blocks {
            let mut b: [i16; 512] = core::array::from_fn(|i| if i / 20 % 2 == 0 { peak as i16 } else { -peak as i16 });
            l.run(&mut b);
            out = b[DOWN as usize..].iter().map(|x| (*x as i32).abs()).max().unwrap();
        }
        out
    }

    #[test]
    fn speech_is_raised_noise_is_not_and_claps_do_not_clip() {
        let mut l = Level::new();
        assert!(tone(&mut l, 840, 90) > 11_000);
        assert!(tone(&mut l, 6000, 1) <= LOUD);
        assert!(tone(&mut l, 32_767, 1) <= LOUD);
        assert!(tone(&mut l, 840, 120) > 11_000);
        assert!(tone(&mut l, 60, 200) <= 300);
        l.run(&mut []);
    }
}
