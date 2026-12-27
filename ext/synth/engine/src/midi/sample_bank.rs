//! PCM8 multisample playback. Data separately licensed; see assets/soundfont.
use super::sample_data::{DRUMS, PROGRAMS, REGIONS};
pub use super::sample_data::PCM_LEN;
use crate::tables::FREQ_MHZ;
pub const REGION_COUNT: usize = REGIONS.len();
/// Where the samples are. The whole file need not be in memory: `find` is asked before a note starts.
pub trait Bank {
    /// Position in `pcm` of the samples of `region`; `None` leaves the note out.
    /// What was found must stay there while a voice may use it.
    fn find(&mut self, region: u16) -> Option<u32>;
    fn pcm(&self) -> &[u8];
}
/// All of `samples.pcm`.
#[derive(Clone, Copy)]
pub struct Whole<'a>(pub &'a [u8]);
impl Bank for Whole<'_> {
    fn find(&mut self, region: u16) -> Option<u32> {
        waveform(region).map(|w| w.0)
    }
    fn pcm(&self) -> &[u8] {
        self.0
    }
}
/// Offset and length of the samples of a region in `samples.pcm`. Regions can share them.
pub fn waveform(region: u16) -> Option<(u32, u16)> {
    REGIONS.get(region as usize).map(|r| (r.offset, r.len))
}
/// The region that sounds for a note.
pub fn region_for(program: u8, key: u8, drum: bool) -> Option<u16> {
    if drum {
        DRUMS.get(key.checked_sub(35)? as usize).copied()
    } else {
        let register = (key.saturating_add(6).saturating_sub(36) / 12).min(4);
        PROGRAMS.get(program as usize).map(|p| p[register as usize])
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Region {
    pub offset: u32,
    pub len: u16,
    pub loop_start: u16,
    pub loop_end: u16,
    pub root: u8,
    pub tune: i16,
    pub scale: u16,
    pub attack: u16,
    pub decay: u16,
    pub sustain: u8,
    pub release: u16,
    pub cutoff_a: u16,
    pub cutoff_b: u16,
    pub filter_ms: u16,
}
#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub region: u16,
    /// Its first sample in the memory of the bank.
    at: u32,
    pos: u32,
    inc: u32,
    filtered: i32,
    alpha_a: u16,
    alpha_b: u16,
    color: u16,
    color_step: u16,
}
impl Sample {
    pub const EMPTY: Self = Self {
        region: u16::MAX,
        at: 0,
        pos: 0,
        inc: 0,
        filtered: 0,
        alpha_a: 0,
        alpha_b: 0,
        color: 0,
        color_step: 0,
    };
    pub fn new(region: u16, at: u32, key: u8, rate: u32, cents: i32) -> Self {
        let mut s = Self {
            region,
            at,
            pos: 0,
            inc: 0,
            filtered: 0,
            alpha_a: 0,
            alpha_b: 0,
            color: 0,
            color_step: 0,
        };
        s.retune(key, rate, cents);
        let r = s.region();
        let coeff = |hz: u16| {
            let a = hz as u32 * 6;
            if hz as u32 >= rate / 2 {
                32767
            } else {
                (32767 * a / (rate + a)) as u16
            }
        };
        s.alpha_a = coeff(r.cutoff_a);
        s.alpha_b = coeff(r.cutoff_b);
        s.color = 32767;
        s.color_step = (32767 / ((rate * r.filter_ms as u32 / 1000).max(1))).max(1) as u16;
        s
    }
    #[inline]
    pub fn region(&self) -> &'static Region {
        &REGIONS[self.region as usize]
    }
    pub fn retune(&mut self, key: u8, rate: u32, cents: i32) {
        if self.region == u16::MAX {
            return;
        }
        let r = self.region();
        // Relative cents avoid incorrectly clipping a bend or source correction
        // at MIDI note 0/127. SF2 scale tuning is cents per MIDI key.
        let relative = (i32::from(key) - i32::from(r.root)) * i32::from(r.scale)
            + cents + i32::from(r.tune);
        let octave = relative.div_euclid(1200).clamp(-24, 24);
        let rem = relative.rem_euclid(1200);
        let i = 60 + (rem / 100) as usize;
        let frac = (rem % 100) as u64;
        let lo = FREQ_MHZ[i] as u64;
        let hi = FREQ_MHZ[i + 1] as u64;
        let f = lo + (hi - lo) * frac / 100;
        let mut numerator = f * 16000 * 65536;
        let mut denominator = FREQ_MHZ[60] as u64 * u64::from(rate);
        if octave >= 0 {
            numerator = numerator.saturating_mul(1u64 << octave);
        } else {
            denominator = denominator.saturating_mul(1u64 << -octave);
        }
        self.inc = (numerator / denominator).clamp(1, 1024 * 65536) as u32;
    }
    #[inline]
    pub fn next(&mut self, modulation: i32, pcm: &[u8]) -> Option<i32> {
        let r = self.region();
        let index = self.pos >> 16;
        if index >= u32::from(r.len) {
            return None;
        }
        let frac = ((self.pos >> 8) & 255) as i32;
        let a = pcm[(self.at + index) as usize] as i8 as i32;
        let next = if r.loop_end != 0 && index + 1 >= u32::from(r.loop_end) {
            u32::from(r.loop_start)
        } else {
            (index + 1).min(u32::from(r.len) - 1)
        };
        let b = pcm[(self.at + next) as usize] as i8 as i32;
        let v = (a << 8) + (b - a) * frac;
        // Most GM programs have no vibrato or modulation. Retain the exact
        // previous formula for all nonzero modulation; inc is always >= 1.
        let increment = if modulation == 0 {
            self.inc
        } else {
            (self.inc as i32 + ((self.inc >> 12) as i32 * modulation >> 4)).max(1) as u32
        };
        self.pos = self.pos.saturating_add(increment);
        if r.loop_end != 0 {
            let end = u32::from(r.loop_end) << 16;
            let start = u32::from(r.loop_start) << 16;
            if self.pos >= end {
                let over = self.pos - end;
                let span = end - start;
                self.pos = start + if over < span { over } else { over % span };
            }
        }
        let b = i32::from(self.alpha_b);
        let alpha = if self.color == 0 { b } else {
            let a = b + (((i32::from(self.alpha_a) - b) * i32::from(self.color)) >> 15);
            self.color = self.color.saturating_sub(self.color_step);
            a
        };
        self.filtered += ((v - self.filtered) * alpha) >> 15;
        Some(self.filtered)
    }
}

#[cfg(test)]
mod pitch_tests {
    use super::*;
    #[test]
    fn sampled_pitch_bend_and_octaves() {
        let mut s = Sample::new(region_for(0, 60, false).unwrap(), 0, 60, 22050, 0);
        let base = s.inc;
        s.retune(60, 22050, 1200);
        assert!(s.inc.abs_diff(base * 2) <= 2);
        s.retune(60, 22050, -1200);
        assert!((s.inc * 2).abs_diff(base) <= 2);
        s.retune(60, 22050, 200);
        let ratio = u64::from(s.inc) * 1000 / u64::from(base);
        assert!((1121..=1124).contains(&ratio));
        s.retune(127, 22050, 0);
        let high = s.inc;
        s.retune(127, 22050, 100);
        assert!(s.inc > high, "bend must not clip at MIDI key 127");
    }
    #[test]
    fn source_scale_tuning_is_respected() {
        let mut s = Sample::new(region_for(115, 60, false).unwrap(), 0, 60, 22050, 0);
        assert_eq!(s.region().scale, 50);
        let base = s.inc;
        s.retune(72, 22050, 0);
        let ratio = u64::from(s.inc) * 1000 / u64::from(base);
        assert!((1412..=1416).contains(&ratio));
    }
}
