use super::sample_bank::{region_for, Bank, Sample};
use super::{gm::DRUMS, Message, MidiError};
use crate::tables::SINE;
pub const MAX_GM_VOICES: usize = 64;
const Q: i32 = 32767;
/// Vibrato of each program.
#[rustfmt::skip]
const SAMPLE_VIB: [u8; 128] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 4, 2, 0, 0, 0, 0, 0, 1, 2, 0,
    0, 0, 0, 2, 0, 0, 0, 0, 4, 3, 3, 2, 4, 0, 0, 0, 3, 4, 2, 2, 3, 2, 3, 0, 3, 2, 1, 3, 2, 3, 1, 1,
    4, 3, 3, 2, 1, 2, 1, 1, 2, 2, 1, 2, 1, 6, 4, 1, 0, 0, 4, 0, 2, 3, 0, 0, 2, 2, 1, 3, 4, 2, 4, 3,
    0, 4, 0, 3, 2, 7, 4, 6, 0, 0, 0, 0, 0, 2, 4, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 31, 0, 3, 0, 0,
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub program: u8,
    pub volume: u8,
    pub expression: u8,
    pub pan: u8,
    pub modulation: u8,
    pub pressure: u8,
    pub sustain: bool,
    pub sostenuto: bool,
    pub soft: bool,
    pub bend: u16,
    pub bank_msb: u8,
    pub bank_lsb: u8,
    pub bend_semitones: u8,
    pub bend_cents: u8,
    pub fine_tuning: u16,
    pub coarse_tuning: u8,
    pub reverb: u8,
    pub chorus: u8,
    rpn_msb: u8,
    rpn_lsb: u8,
    nrpn: bool,
    gain: i16,
}
const CHANNEL: Channel = Channel {
    program: 0,
    volume: 100,
    expression: 127,
    pan: 64,
    modulation: 0,
    pressure: 0,
    sustain: false,
    sostenuto: false,
    soft: false,
    bend: 8192,
    bank_msb: 0,
    bank_lsb: 0,
    bend_semitones: 2,
    bend_cents: 0,
    fine_tuning: 8192,
    coarse_tuning: 64,
    reverb: 0,
    chorus: 0,
    rpn_msb: 127,
    rpn_lsb: 127,
    nrpn: false,
    gain: 25801,
};
impl Channel {
    fn refresh(&mut self) {
        self.gain = (self.volume as i32 * self.expression as i32 * 2).min(Q) as i16;
        if self.soft {
            self.gain = (i32::from(self.gain) * 3 / 4) as i16;
        }
    }
    fn cents(&self) -> i32 {
        let range = self.bend_semitones as i32 * 100 + self.bend_cents as i32;
        (self.bend as i32 - 8192) * range / 8192
            + (self.fine_tuning as i32 - 8192) * 100 / 8192
            + (self.coarse_tuning as i32 - 64) * 100
    }
}
#[derive(Clone, Copy)]
struct Voice {
    sample: Sample,
    age: u32,
    level: i32,
    attack: i32,
    decay: i32,
    sustain: i32,
    release: i32,
    release_samples: u32,
    deadline: u32,
    velocity: i32,
    vib: u8,
    choke: u8,
    channel: u8,
    key: u8,
    stage: u8,
    held: bool,
    latch: bool,
    drum: bool,
}
const EMPTY: Voice = Voice {
    sample: Sample::EMPTY,
    age: 0,
    level: 0,
    attack: 0,
    decay: 0,
    sustain: 0,
    release: 0,
    release_samples: 1,
    deadline: u32::MAX,
    velocity: 0,
    vib: 0,
    choke: 0,
    channel: 0,
    key: 0,
    stage: 0,
    held: false,
    latch: false,
    drum: false,
};
#[inline]
fn sine(p: u32) -> i32 {
    let i = (p >> 24) as usize;
    let a = SINE[i] as i32;
    let b = SINE[(i + 1) & 255] as i32;
    a + (((b - a) * ((p >> 16) & 255) as i32) >> 8)
}
fn ms(rate: u32, value: u16) -> u32 {
    (rate * value as u32 / 1000).max(1)
}
fn step(level: i32, n: u32) -> i32 {
    (level + n as i32 - 1) / n as i32
}
impl Voice {
    fn release(&mut self) {
        if self.stage != 0 && self.stage != 4 {
            self.stage = 4;
            self.release = step(self.level, self.release_samples).max(1);
        }
    }
    fn cut(&mut self) {
        self.stage = 0;
        self.held = false;
        self.latch = false;
    }
    fn retune(&mut self, rate: u32, ch: &Channel) {
        self.sample
            .retune(self.key, rate, if self.drum { 0 } else { ch.cents() });
    }
    #[inline]
    fn sample(&mut self, ch: &Channel, lfo: i32, pcm: &[u8]) -> i32 {
        if self.stage == 0 {
            return 0;
        }
        if self.age >= self.deadline {
            self.held = false;
            self.release();
        }
        match self.stage {
            1 => {
                self.level += self.attack;
                if self.level >= Q {
                    self.level = Q;
                    self.stage = 2;
                }
            }
            2 => {
                self.level -= self.decay;
                if self.level <= self.sustain {
                    self.level = self.sustain;
                    self.stage = 3;
                    if self.level == 0 {
                        self.cut();
                        return 0;
                    }
                }
            }
            4 => {
                self.level -= self.release;
                if self.level <= 0 {
                    self.cut();
                    return 0;
                }
            }
            _ => {}
        }
        let depth = if self.drum {
            0
        } else {
            ch.modulation as i32 / 2 + self.vib as i32
        };
        let m = (lfo * depth) >> 10;
        let Some(wave) = self.sample.next(m, pcm) else {
            self.cut();
            return 0;
        };
        self.age = self.age.saturating_add(1);
        let v = ((wave * self.level) >> 15) * self.velocity >> 15;
        (v * i32::from(ch.gain)) >> 15
    }
}
/// Independent fixed-capacity GM synth. V=24 is the GM1 polyphony target;
/// V=8/16 are resource-saving profiles with intentional note stealing.
pub struct GmSynth<const V: usize = 24> {
    voices: [Voice; V],
    channels: [Channel; 16],
    rate: u32,
    master: i16,
    lfo: u32,
    lfo_inc: u32,
    steals: u32,
    active_end: u8,
}
impl<const V: usize> GmSynth<V> {
    pub fn new(rate: u32) -> Result<Self, MidiError> {
        if !(8000..=48000).contains(&rate) {
            return Err(MidiError::Rate);
        }
        if V == 0 || V > MAX_GM_VOICES {
            return Err(MidiError::Voices);
        }
        let mut channels = [CHANNEL; 16];
        for c in &mut channels {
            c.refresh();
        }
        Ok(Self {
            voices: [EMPTY; V],
            channels,
            rate,
            master: Q as i16,
            lfo: 0,
            lfo_inc: ((5u64 << 32) / rate as u64) as u32,
            steals: 0,
            active_end: 0,
        })
    }
    pub fn rate(&self) -> u32 {
        self.rate
    }
    pub fn channel(&self, ch: u8) -> Option<&Channel> {
        self.channels.get(ch as usize)
    }
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.stage != 0).count()
    }
    pub fn stolen_voices(&self) -> u32 {
        self.steals
    }
    pub fn reset(&mut self) {
        self.voices = [EMPTY; V];
        self.channels = [CHANNEL; 16];
        for c in &mut self.channels {
            c.refresh();
        }
        self.master = Q as i16;
        self.lfo = 0;
        self.steals = 0;
        self.active_end = 0;
    }
    pub fn set_volume(&mut self, percent: u8) {
        self.master = ((percent.min(100) as i32 * Q) / 100) as i16;
    }
    pub fn all_notes_off(&mut self) {
        for v in &mut self.voices {
            v.held = false;
            v.latch = false;
            v.release();
        }
    }
    fn retune(&mut self, ch: u8) {
        for v in &mut self.voices {
            if v.stage != 0 && v.channel == ch {
                v.retune(self.rate, &self.channels[ch as usize]);
            }
        }
    }
    fn note_on(&mut self, ch: u8, key: u8, velocity: u8, bank: &mut impl Bank) {
        if velocity == 0 {
            self.note_off(ch, key);
            return;
        }
        let c = self.channels[ch as usize];
        let drum = ch == 9;
        let (choke, deadline) = if drum {
            let Some(d) = key.checked_sub(35).and_then(|k| DRUMS.get(k as usize)) else {
                return;
            };
            (d.choke, ms(self.rate, d.decay.saturating_add(20)))
        } else {
            (0, u32::MAX)
        };
        let Some(region) = region_for(c.program, key, drum) else {
            return;
        };
        // Without its samples the note is left out; nothing else changes.
        let Some(at) = bank.find(region) else {
            return;
        };
        if choke != 0 {
            for v in &mut self.voices {
                if v.drum && v.choke == choke {
                    v.cut();
                }
            }
        }
        let idx = match self.voices.iter().position(|v| v.stage == 0) {
            Some(i) => i,
            None => {
                self.steals = self.steals.saturating_add(1);
                // Released / quiet voices first, with oldest as deterministic tie break.
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| {
                        (
                            v.stage != 4,
                            v.level * v.velocity,
                            core::cmp::Reverse(v.age),
                        )
                    })
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            }
        };
        let sample = Sample::new(
            region,
            at,
            key,
            self.rate,
            if drum { 0 } else { c.cents() },
        );
        let (attack, decay, sustain, release, deadline, vib) = {
            let r = sample.region();
            // The sampled percussion owns its decay; end of sample terminates voice.
            (
                r.attack,
                r.decay,
                r.sustain,
                r.release,
                if drum && r.loop_end == 0 {
                    u32::MAX
                } else {
                    deadline
                },
                if drum { 0 } else { SAMPLE_VIB[c.program as usize] },
            )
        };
        let sustain = sustain as i32 * 258;

        self.active_end = self.active_end.max((idx + 1) as u8);
        self.voices[idx] = Voice {
            sample,
            age: 0,
            level: 0,
            attack: step(Q, ms(self.rate, attack)),
            decay: step(Q - sustain, ms(self.rate, decay)),
            sustain,
            release: 0,
            release_samples: ms(self.rate, release),
            deadline,
            velocity: velocity as i32 * 258,
            vib,
            choke,
            channel: ch,
            key,
            stage: 1,
            held: true,
            latch: false,
            drum,
        };
    }
    fn note_off(&mut self, ch: u8, key: u8) {
        if ch == 9 {
            return;
        }
        let c = self.channels[ch as usize];
        if let Some(v) = self
            .voices
            .iter_mut()
            .filter(|v| v.stage != 0 && v.held && v.channel == ch && v.key == key)
            .max_by_key(|v| v.age)
        {
            v.held = false;
            if !c.sustain && !v.latch {
                v.release();
            }
        }
    }
    fn pedal_release(&mut self, ch: u8) {
        let c = self.channels[ch as usize];
        for v in &mut self.voices {
            if v.channel == ch && v.stage != 0 && !v.held && !c.sustain && !v.latch {
                v.release();
            }
        }
    }
    fn control(&mut self, ch: u8, cc: u8, val: u8) {
        let i = ch as usize;
        let c = &mut self.channels[i];
        match cc {
            0 => c.bank_msb = val,
            32 => c.bank_lsb = val,
            1 => c.modulation = val,
            7 => {
                c.volume = val;
                c.refresh();
            }
            10 => c.pan = val,
            11 => {
                c.expression = val;
                c.refresh();
            }
            64 => {
                c.sustain = val >= 64;
                self.pedal_release(ch);
            }
            66 => {
                let on = val >= 64;
                if on != c.sostenuto {
                    c.sostenuto = on;
                    for v in &mut self.voices {
                        if v.channel == ch {
                            v.latch = on && v.held;
                        }
                    }
                    self.pedal_release(ch);
                }
            }
            67 => {
                c.soft = val >= 64;
                c.refresh();
            }
            91 => c.reverb = val,
            93 => c.chorus = val,
            98 | 99 => {
                c.nrpn = true;
            }
            100 => {
                c.rpn_lsb = val;
                c.nrpn = false;
            }
            101 => {
                c.rpn_msb = val;
                c.nrpn = false;
            }
            6 | 38 | 96 | 97 if !c.nrpn => {
                let parameter = (c.rpn_msb, c.rpn_lsb);
                match parameter {
                    (0, 0) => match cc {
                        6 => c.bend_semitones = val.min(24),
                        38 => c.bend_cents = val.min(99),
                        96 => c.bend_semitones = c.bend_semitones.saturating_add(1).min(24),
                        _ => c.bend_semitones = c.bend_semitones.saturating_sub(1),
                    },
                    (0, 1) => {
                        c.fine_tuning = match cc {
                            6 => (val as u16) << 7 | (c.fine_tuning & 127),
                            38 => (c.fine_tuning & 0x3f80) | val as u16,
                            96 => c.fine_tuning.saturating_add(1).min(16383),
                            _ => c.fine_tuning.saturating_sub(1),
                        };
                    }
                    (0, 2) => {
                        if cc == 6 {
                            c.coarse_tuning = val;
                        } else if cc == 96 {
                            c.coarse_tuning = c.coarse_tuning.saturating_add(1).min(127);
                        } else if cc == 97 {
                            c.coarse_tuning = c.coarse_tuning.saturating_sub(1);
                        }
                    }
                    _ => {}
                }
                self.retune(ch);
            }
            120 => {
                for v in &mut self.voices {
                    if v.channel == ch {
                        v.cut();
                    }
                }
            }
            121 => {
                let program = c.program;
                let volume = c.volume;
                let pan = c.pan;
                let bank_msb = c.bank_msb;
                let bank_lsb = c.bank_lsb;
                *c = CHANNEL;
                c.program = program;
                c.volume = volume;
                c.pan = pan;
                c.bank_msb = bank_msb;
                c.bank_lsb = bank_lsb;
                c.refresh();
                for v in &mut self.voices {
                    if v.channel == ch {
                        v.latch = false;
                    }
                }
                self.pedal_release(ch);
                self.retune(ch);
            }
            123..=127 => {
                let sustain = c.sustain;
                for v in &mut self.voices {
                    if v.channel == ch && !v.drum {
                        v.held = false;
                        if !sustain && !v.latch {
                            v.release();
                        }
                    }
                }
            }
            _ => {}
        }
    }
    pub fn message(&mut self, m: Message, bank: &mut impl Bank) {
        match m {
            Message::NoteOn {
                channel,
                key,
                velocity,
            } if channel < 16 && key < 128 && velocity < 128 => {
                self.note_on(channel, key, velocity, bank)
            }
            Message::NoteOff { channel, key, .. } if channel < 16 && key < 128 => {
                self.note_off(channel, key)
            }
            Message::Program { channel, program } if channel < 16 && program < 128 => {
                self.channels[channel as usize].program = program
            }
            Message::Control {
                channel,
                controller,
                value,
            } if channel < 16 && controller < 128 && value < 128 => {
                self.control(channel, controller, value)
            }
            Message::Bend { channel, value } if channel < 16 && value < 16384 => {
                self.channels[channel as usize].bend = value;
                self.retune(channel);
            }
            Message::Pressure { channel, pressure } if channel < 16 && pressure < 128 => {
                self.channels[channel as usize].pressure = pressure
            }
            Message::PolyPressure {
                channel,
                key,
                pressure,
            } if channel < 16 && pressure < 128 => {
let _ = key;
            }
            Message::GmReset => self.reset(),
            Message::MasterVolume(n) => self.master = ((n.min(16383) as i32 * Q) / 16383) as i16,
            _ => {}
        }
    }
    #[inline]
    fn mix<const STEREO: bool>(&mut self, pcm: &[u8]) -> (i16, i16) {
        self.lfo = self.lfo.wrapping_add(self.lfo_inc);
        if self.active_end == 0 {
            return (0, 0);
        }
        let lfo = sine(self.lfo) >> 4;
        let (mut l, mut r) = (0i32, 0i32);
        for v in &mut self.voices[..self.active_end as usize] {
            if v.stage != 0 {
                let ch = &self.channels[v.channel as usize];
                let s = v.sample(ch, lfo, pcm);
                if STEREO {
                    let pan = ch.pan as i32;
                    l += s * (127 - pan) >> 7;
                    r += s * pan >> 7;
                } else {
                    l += s;
                }
            }
        }
        // Fixed headroom preserves a single voice better than dividing by capacity.
        // Saturate at the output; stereo panning is linear and mono ignores pan.
        let limit = |v: i32| (((v / 3).clamp(-Q, Q) * i32::from(self.master)) >> 15) as i16;
        (limit(l), if STEREO { limit(r) } else { 0 })
    }
    #[inline]
    fn trim(&mut self) {
        while self.active_end != 0 && self.voices[self.active_end as usize - 1].stage == 0 {
            self.active_end -= 1;
        }
    }
    #[inline]
    pub fn sample(&mut self, pcm: &[u8]) -> i16 {
        let x = self.mix::<false>(pcm).0;
        self.trim();
        x
    }
    #[inline]
    pub fn stereo_sample(&mut self, pcm: &[u8]) -> (i16, i16) {
        let x = self.mix::<true>(pcm);
        self.trim();
        x
    }
    pub fn render(&mut self, out: &mut [i16], pcm: &[u8]) {
        for block in out.chunks_mut(64) {
            self.trim();
            for x in block {
                *x = self.mix::<false>(pcm).0;
            }
        }
        self.trim();
    }
    pub fn render_stereo(&mut self, out: &mut [[i16; 2]], pcm: &[u8]) {
        for block in out.chunks_mut(64) {
            self.trim();
            for x in block {
                let (l, r) = self.mix::<true>(pcm);
                *x = [l, r];
            }
        }
        self.trim();
    }
}
