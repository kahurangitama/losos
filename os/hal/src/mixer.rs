//! One scale of loudness for everything the phone plays, and one level for all that plays on it.

/// The loudest level; 0 is silence.
pub const STEPS: u8 = 16;
/// From one level to the next. Equal steps in decibels are heard as equal steps.
const STEP_DB: i32 = 2;

/// How far a level is below the loudest, in dB.
pub fn below(level: u8) -> i32 {
    (STEPS - level.min(STEPS)) as i32 * STEP_DB
}

/// The same as a factor, 255 = as it is.
pub fn gain(level: u8) -> u8 {
    const GAINS: [u8; STEPS as usize + 1] = [0, 8, 10, 13, 16, 20, 26, 32, 40, 51, 64, 81, 102, 128, 161, 203, 255];
    GAINS[level.min(STEPS) as usize]
}

/// What a level of older systems was, whose eight steps were of 2.6 to 6 dB.
pub fn from_eight(level: u8) -> u8 {
    [0, 3, 6, 8, 10, 12, 13, 15, 16][level.min(8) as usize]
}

/// The gains are in 1/256.
const ONE: i32 = 256;
/// The loudness aimed at, as the mean of the magnitudes: that of a usual MP3 (about -13 dB of full scale).
const AIM: i32 = 5_400;
/// Quiet sources are made up to four times as loud (12 dB), loud ones half (6 dB).
const MOST: i32 = 4 * ONE;
const LEAST: i32 = ONE / 2;
/// Below this mean there is a pause, not a quiet source: nothing is learned from it.
const PAUSE: i32 = 150;
/// No sample goes higher.
const CEILING: i32 = 30_000;
/// Samples looked at together.
pub const BLOCK: usize = 64;

/// Brings every source to the same loudness, slowly, so that music keeps its quiet and loud parts, and holds peaks under a ceiling at once.
pub struct Leveler {
    /// Mean magnitude over the last seconds, times 256; 0 = nothing heard yet.
    mean: i32,
    /// The slow gain times 256, and what the ceiling leaves of it.
    gain: i32,
    limit: i32,
}

impl Leveler {
    pub const fn new() -> Self {
        Leveler { mean: 0, gain: ONE << 8, limit: ONE }
    }

    /// The next samples of the source at `rate`, at most `BLOCK`, into `out`.
    pub fn run(&mut self, pcm: &[i16], rate: u32, out: &mut [i16]) {
        let n = pcm.len().min(out.len()).min(BLOCK);
        if n == 0 {
            return;
        }
        let (mut sum, mut peak) = (0i32, 1i32);
        for &s in &pcm[..n] {
            let s = (s as i32).abs();
            sum += s;
            peak = peak.max(s);
        }
        let now = sum / n as i32;
        // blocks in a second
        let per_s = (rate as i32 / n as i32).max(1);
        if now >= PAUSE {
            // the first sound counts at once, later about three seconds do
            self.mean = if self.mean == 0 { now << 8 } else { self.mean + ((now << 8) - self.mean) / (3 * per_s) };
            let want = (AIM * ONE / (self.mean >> 8).max(1)).clamp(LEAST, MOST) << 8;
            // down within half a second, up within two
            let by = if want < self.gain { per_s / 2 } else { 2 * per_s }.max(1);
            self.gain += (want - self.gain) / by;
        }
        let gain = self.gain >> 8;
        let most = (CEILING * ONE / (peak * gain / ONE).max(1)).min(ONE);
        let from = self.limit.min(most);
        self.limit = (from + 1 + 4 * ONE / per_s).min(most);
        let (a, b) = (gain * from, gain * self.limit);
        for (i, (o, &s)) in out.iter_mut().zip(&pcm[..n]).enumerate() {
            // 16 bits, times at most 4 * 256
            *o = (s as i32 * ((a + (b - a) * i as i32 / n as i32) >> 8) >> 8) as i16;
        }
    }
}

impl Default for Leveler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec::Vec;

    #[test]
    fn levels_are_even_steps() {
        assert_eq!((gain(0), gain(1), gain(STEPS), gain(200)), (0, 8, 255, 255));
        for l in 1..STEPS {
            let step = gain(l + 1) as f32 / gain(l) as f32;
            assert!((1.2..1.32).contains(&step), "{l}: {step}");
        }
        assert_eq!((below(16), below(1), below(0)), (0, 30, 32));
        assert_eq!((from_eight(0), from_eight(4), from_eight(8), from_eight(9)), (0, 10, 16, 16));
    }

    fn play(l: &mut Leveler, rate: u32, seconds: u32, mut f: impl FnMut(u32) -> i32) -> Vec<i32> {
        let all: Vec<i16> = (0..rate * seconds).map(|i| f(i) as i16).collect();
        let mut out = Vec::new();
        for c in all.chunks(BLOCK) {
            let mut b = [0; BLOCK];
            l.run(c, rate, &mut b);
            out.extend(b[..c.len()].iter().map(|s| *s as i32));
        }
        out
    }
    fn mean(s: &[i32]) -> i32 {
        (s.iter().map(|x| x.abs() as i64).sum::<i64>() / s.len() as i64) as i32
    }
    /// Triangles: the mean is half the peak.
    fn wave(peak: i32) -> impl FnMut(u32) -> i32 {
        move |i| { let p = (i % 80) as i32; peak * (if p < 40 { p - 20 } else { 60 - p }) / 20 }
    }

    #[test]
    fn quiet_and_loud_sources_end_up_alike() {
        for rate in [8000, 16_000, 44_100] {
            let ends: Vec<i32> = [3000, 6000, 12_000, 20_000].iter().map(|&p| {
                let out = play(&mut Leveler::new(), rate, 12, wave(p));
                assert!(out.iter().all(|s| s.abs() <= CEILING));
                mean(&out[out.len() - rate as usize..])
            }).collect();
            assert!(ends.iter().all(|e| (AIM * 9 / 10..=AIM * 11 / 10).contains(e)), "{rate}: {ends:?}");
        }
        // too quiet to be brought all the way, too loud too
        assert!((1900..2100).contains(&mean(&play(&mut Leveler::new(), 16_000, 12, wave(1000))[176_000..])));
    }

    #[test]
    fn a_peak_never_gets_through_and_a_pause_changes_nothing() {
        let mut l = Leveler::new();
        play(&mut l, 16_000, 8, wave(3000));
        let out = play(&mut l, 16_000, 1, wave(32_767));
        assert!(out.iter().all(|s| s.abs() <= CEILING) && out.iter().any(|s| s.abs() > CEILING * 9 / 10));
        let mut l = Leveler::new();
        play(&mut l, 16_000, 8, wave(3000));
        let was = l.gain;
        assert!(play(&mut l, 16_000, 20, |i| (i % 3) as i32 * 40 - 40).iter().all(|s| s.abs() <= 160));
        assert_eq!(l.gain, was);
    }
}
