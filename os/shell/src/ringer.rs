//! The phone's own sounds: a new message and a call that comes in, its own tunes or MIDI files of the user. They follow the system volume.
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::System;

/// Notes: Hz (0 = silence) and ms.
pub(crate) type Tune = &'static [(u16, u16)];

pub(crate) const MESSAGE: Tune = &[(880, 110), (0, 40), (1175, 110), (0, 40), (1568, 220)];
pub(crate) const CALL: Tune = &[(784, 180), (0, 30), (988, 180), (0, 30), (1175, 180), (0, 30), (1568, 360), (0, 250), (1175, 180), (0, 30), (1568, 360), (0, 1400)];

const RATE: u32 = 16_000;
/// A third of full scale: with the system volume at its top the speaker still has room.
const PEAK: i32 = 11_000;
/// Each note swells and fades this long, so that it does not click.
const EDGE: u32 = RATE / 100;
/// The driver's queue is empty by then.
const DRAIN_MS: u32 = 300;

/// Of a MIDI file that plays once, at most this much is heard.
const ONCE: u32 = 10 * RATE;

#[derive(Default)]
pub(crate) struct Ringer {
    /// The synthesizer makes the sound; `tune` is what is heard if it cannot go on.
    midi: bool,
    made: u32,
    tune: Option<Tune>,
    again: bool,
    note: usize,
    /// Samples made of the current note.
    done: u32,
    phase: u32,
    /// When the last sample was queued.
    ended: Option<u32>,
}

impl Ringer {
    /// `again`: from the start until `stop`. `file`: a MIDI file to be played instead; empty = none. `program`: as loud as
    /// programs are, not as calls.
    pub fn start<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, tune: Tune, file: &str, again: bool, program: bool) {
        self.stop(sys);
        if sys.ring_volume() == 0 && !program {
            return;
        }
        // first the file: reading it takes a moment, in which nothing would be played
        let midi = !file.is_empty() && sys.tone_open(file, RATE, again).is_ok();
        if !sys.sound_open(RATE, !program) {
            sys.tone_close();
        } else {
            *self = Self { tune: Some(tune), midi, again, ..Self::default() };
            self.tick(sys);
        }
    }

    pub fn stop<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>) {
        if self.tune.take().is_some() {
            sys.sound_close();
            sys.tone_close();
        }
    }

    pub fn is_ringing(&self) -> bool {
        self.tune.is_some()
    }

    /// Keep the queue full; to be called at least every 100 ms.
    pub fn tick<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>) {
        if self.tune.is_none() {
            return;
        }
        let now = sys.platform.millis();
        if let Some(t) = self.ended {
            if now.wrapping_sub(t) >= DRAIN_MS {
                self.stop(sys);
            }
            return;
        }
        let mut pcm = [0i16; 160];
        while self.ended.is_none() && sys.platform.audio_space() >= pcm.len() {
            let n = if !self.midi {
                self.fill(&mut pcm)
            } else {
                match sys.tone_render(&mut pcm) {
                    Some(true) if self.again || self.made < ONCE => {
                        self.made = self.made.saturating_add(pcm.len() as u32);
                        if !self.again && self.made + RATE / 10 >= ONCE {
                            sys.tone_fade();
                        }
                        pcm.len()
                    }
                    Some(_) => 0,
                    None => {
                        self.midi = false;
                        continue;
                    }
                }
            };
            sys.sound_write(&pcm[..n]);
            if n < pcm.len() {
                self.ended = Some(now);
            }
        }
    }

    /// Returns how many samples were made: fewer than asked for at the end of the tune.
    fn fill(&mut self, out: &mut [i16]) -> usize {
        let Some(tune) = self.tune else { return 0 };
        for (i, s) in out.iter_mut().enumerate() {
            if self.note == tune.len() {
                if !self.again {
                    return i;
                }
                self.note = 0;
            }
            let (hz, ms) = tune[self.note];
            let len = ms as u32 * RATE / 1000;
            // a parabola is close enough to a sine here
            let x = (self.phase >> 16) as i16 as i32;
            let wave = if hz == 0 { 0 } else { x * (32_768 - x.abs()) >> 13 };
            let edge = self.done.min(len - self.done).min(EDGE) as i32;
            *s = (wave * PEAK / 32_768 * edge / EDGE as i32) as i16;
            self.phase = self.phase.wrapping_add((hz as u32) * (u32::MAX / RATE));
            self.done += 1;
            if self.done == len {
                (self.note, self.done, self.phase) = (self.note + 1, 0, 0);
            }
        }
        out.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tune_has_its_length_is_not_too_loud_and_has_no_clicks() {
        for tune in [MESSAGE, CALL] {
            let mut r = Ringer { tune: Some(tune), ..Default::default() };
            let (mut all, mut b) = (0, [0; 160]);
            let (mut last, mut peak, mut jump) = (0i32, 0, 0);
            loop {
                let n = r.fill(&mut b);
                for &s in &b[..n] {
                    let s = s as i32;
                    (peak, jump) = (peak.max(s.abs()), jump.max((s - last).abs()));
                    last = s;
                }
                all += n as u32;
                if n < b.len() {
                    break;
                }
            }
            assert_eq!(all, tune.iter().map(|n| n.1 as u32).sum::<u32>() * RATE / 1000);
            assert!((PEAK * 9 / 10..=PEAK).contains(&peak), "{peak}");
            // the steepest slope of the highest note: 2 pi f / rate, a little more for a parabola
            assert!(jump < PEAK * 3 / 4, "{jump}");
            assert!(last.abs() < 200);
        }
    }

    #[test]
    fn a_ringing_phone_starts_over() {
        let mut r = Ringer { tune: Some(MESSAGE), again: true, ..Default::default() };
        let mut b = [0; 160];
        for _ in 0..200 {
            assert_eq!(r.fill(&mut b), b.len());
        }
    }
}
