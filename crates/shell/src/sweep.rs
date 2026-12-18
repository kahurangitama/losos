//! The audio sweep: a fixed series of output settings, each played with a marker beep in front, so that one recording of the
//! phone's output (a cable from the headset jack into a computer) can be cut into steps and compared with the ideal signal
//! by `tools/audio_sweep.py`. The two must agree on `STEPS` and the timings below.

pub const RATE: u32 = 16_000;
/// Samples per write; every phase is a whole number of them so that a step starts on a chunk boundary.
pub const CHUNK: usize = 256;

/// (Level 0..=8, analog Gain L/R, Digital, DAC mode). Gain H and the amplifier are left as they are.
pub const STEPS: [(u8, u8, u8, u8); 25] = [
    // level at the default gain
    (1, 4, 0, 0),
    (2, 4, 0, 0),
    (4, 4, 0, 0),
    (6, 4, 0, 0),
    (7, 4, 0, 0),
    (8, 4, 0, 0),
    // analog gain at level 6
    (6, 0, 0, 0),
    (6, 1, 0, 0),
    (6, 2, 0, 0),
    (6, 4, 0, 0),
    (6, 6, 0, 0),
    (6, 8, 0, 0),
    (6, 10, 0, 0),
    (6, 11, 0, 0),
    (6, 12, 0, 0),
    (6, 13, 0, 0),
    (6, 14, 0, 0),
    (6, 15, 0, 0),
    // digital gain at gain 12
    (6, 12, 0, 0),
    (6, 12, 1, 0),
    (6, 12, 2, 0),
    (6, 12, 3, 0),
    // DAC filter mode at gain 12
    (6, 12, 0, 1),
    (6, 12, 0, 2),
    (6, 12, 0, 0),
];

/// Silence (the new settings are applied at its start), marker beep, silence, signal.
pub const PHASES: [u32; 4] = [4608, 3328, 3072, 48128];
pub const MARKER_HZ: u32 = 1500;

#[derive(Clone, Copy)]
pub struct Sweep {
    pub step: usize,
    phase: usize,
    pos: u32,
}

impl Sweep {
    pub const fn new() -> Self {
        Sweep { step: 0, phase: 0, pos: 0 }
    }

    /// True when the next chunk starts a step: apply its settings now.
    pub fn at_step_start(&self) -> bool {
        self.phase == 0 && self.pos == 0
    }

    pub fn done(&self) -> bool {
        self.step >= STEPS.len()
    }

    /// Fill `out` (`CHUNK` samples) with the next piece of the sweep.
    pub fn fill(&mut self, out: &mut [i16]) {
        let level = STEPS[self.step].0 as i32;
        for s in out.iter_mut() {
            let t = self.pos;
            *s = match self.phase {
                1 => (sine(t.wrapping_mul(MARKER_HZ * (u32::MAX / RATE))) / 2) as i16,
                3 => {
                    let bass = sine(t.wrapping_mul(55 * (u32::MAX / RATE)));
                    let tone = sine(t.wrapping_mul(440 * (u32::MAX / RATE)));
                    ((bass * 6 + tone * 3) / 10 * level / 5).clamp(-32768, 32767) as i16
                }
                _ => 0,
            };
            self.pos += 1;
        }
        if self.pos >= PHASES[self.phase] {
            (self.pos, self.phase) = (0, self.phase + 1);
            if self.phase == PHASES.len() {
                (self.phase, self.step) = (0, self.step + 1);
            }
        }
    }
}

/// A sine of amplitude 16384 for a 32-bit phase: a parabola, bent towards a sine (error below 0.1 %; integer only, the CPU
/// has no FPU).
pub fn sine(phase: u32) -> i32 {
    let f = (phase >> 16) as i32; // 0..65535
    let p = if f < 32768 { f * (32768 - f) >> 14 } else { -((f - 32768) * (65536 - f) >> 14) };
    // p is 0..=16384 in magnitude: y = 0.775 p + 0.225 p |p| / 16384
    (p * 775 + (p * p.abs() >> 14) * 225) / 1000
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::prelude::v1::*;

    #[test]
    fn phases_are_whole_chunks_and_steps_run_to_the_end() {
        assert!(PHASES.iter().all(|&p| p as usize % CHUNK == 0));
        let (mut sw, mut buf, mut chunks) = (Sweep::new(), [0i16; CHUNK], 0usize);
        while !sw.done() {
            sw.fill(&mut buf);
            chunks += 1;
        }
        let per_step: u32 = PHASES.iter().sum::<u32>() / CHUNK as u32;
        assert_eq!(chunks, STEPS.len() * per_step as usize);
    }

    #[test]
    fn steps_start_on_a_chunk_boundary() {
        let (mut sw, mut buf, mut starts) = (Sweep::new(), [0i16; CHUNK], 0);
        while !sw.done() {
            if sw.at_step_start() {
                starts += 1;
            }
            sw.fill(&mut buf);
        }
        assert_eq!(starts, STEPS.len());
    }

    #[test]
    fn sine_is_a_sine() {
        let mut worst = 0.0f64;
        for i in 0..4096u32 {
            let want = 16384.0 * (core::f64::consts::TAU * i as f64 / 4096.0).sin();
            let got = sine(i << 20) as f64;
            worst = worst.max((got - want).abs());
        }
        assert!(worst < 40.0, "worst error {worst} of 16384");
    }
}
