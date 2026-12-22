//! Recording: microphone -> encoder -> file.
use crate::codec::Encoder;
use crate::file::*;
use crate::sound::{height, peak, Auto, Gate};
use crate::txt;
use sc_sdk::Sys;

/// The waveform on the screen has one bar for this long.
pub const BAR_MS: u32 = 110;
pub const BARS: usize = 64;
/// Samples handled at once: what the encoder takes, or less.
const PASS: usize = 1152;
/// Written to the card in one go. Smaller pieces cost more time in all, bigger ones a longer wait.
const PIECE: usize = 8 * 1024;
const OUT: usize = 48 * 1024;
/// "Pause in silence" stops the recording after this long without a voice.
const SILENCE_MS: u32 = 2000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fault {
    Mic,
    Card,
    Full,
}

pub struct Rec {
    pub info: Info,
    pub name: Txt,
    path: Txt,
    pub on: bool,
    pub paused: bool,
    /// Silence: nothing is kept until the next voice.
    pub idle: bool,
    /// Size of the file, with what is not written yet.
    pub size: u32,
    /// Peak since the screen last asked.
    level: i32,
    /// Heights of the last bars; bar `b` is at `b % BARS`.
    recent: [u8; BARS],
    bar: (u32, i32),
    samples: u64,
    /// Manual step 1..=8, or 0: automatic.
    gain: u8,
    cut: bool,
    skip: bool,
    auto: Auto,
    gate: Gate,
    enc: Option<Encoder>,
    pcm: [i16; PASS],
    pcm_n: usize,
    raw: [i16; PASS],
    out: [u8; OUT],
    out_n: usize,
}

impl Rec {
    pub const fn new() -> Self {
        Rec {
            info: Info::new(Quality::High, -1),
            name: Txt::EMPTY,
            path: Txt::EMPTY,
            on: false,
            paused: false,
            idle: false,
            size: 0,
            level: 0,
            recent: [0; BARS],
            bar: (0, 0),
            samples: 0,
            gain: 0,
            cut: false,
            skip: false,
            auto: Auto::new(),
            gate: Gate::new(),
            enc: None,
            pcm: [0; PASS],
            pcm_n: 0,
            raw: [0; PASS],
            out: [0; OUT],
            out_n: 0,
        }
    }

    pub fn ms(&self) -> u32 {
        (self.samples * 1000 / self.info.quality.rate() as u64) as u32
    }
    /// Height of the bar `back` bars before the newest.
    pub fn bar(&self, back: u32) -> i32 {
        match self.bar.0.checked_sub(back + 1) {
            Some(b) if (back as usize) < BARS => self.recent[b as usize % BARS] as i32,
            _ => 0,
        }
    }
    pub fn take_level(&mut self) -> i32 {
        core::mem::take(&mut self.level)
    }
    pub fn step(&self) -> u8 {
        if self.gain == 0 { self.auto.step } else { self.gain - 1 }
    }
    pub fn set(&mut self, sys: &Sys, gain: u8, cut: bool, skip: bool) {
        (self.gain, self.cut, self.skip) = (gain, cut, skip);
        sys.mic_gain(self.amp());
    }
    /// The middle of the amplifier's step.
    fn amp(&self) -> u8 {
        self.step().min(7) * 32 + 16
    }

    /// Listen for the level only.
    pub fn listen(&mut self, sys: &Sys, rate: u32) -> bool {
        self.pcm_n = 0;
        sys.mic_open(rate, self.amp())
    }

    /// `file` was just created in `dir` with room for the head.
    pub fn start(&mut self, sys: &Sys, dir: &str, file: &str, info: Info) -> Result<(), Fault> {
        self.info = info;
        self.name = txt!("{file}");
        self.path = txt!("{dir}/{file}");
        (self.paused, self.idle, self.size) = (false, false, HEAD as u32);
        (self.level, self.bar, self.samples) = (0, (0, 0), 0);
        (self.pcm_n, self.out_n) = (0, 0);
        self.recent = [0; BARS];
        self.enc = None;
        let q = info.quality;
        if !q.wav() {
            self.enc = Some(Encoder::open(q.rate(), q.kbps()).ok_or(Fault::Mic)?);
        }
        self.on = self.listen(sys, q.rate());
        if self.on { Ok(()) } else { Err(Fault::Mic) }
    }

    pub fn pause(&mut self, sys: &Sys, paused: bool) -> Result<(), Fault> {
        if paused {
            sys.mic_close();
        } else if !sys.mic_open(self.info.quality.rate(), self.amp()) {
            return Err(Fault::Mic);
        }
        self.paused = paused;
        Ok(())
    }

    /// Take what the microphone has. Call at least every quarter of a second.
    pub fn run(&mut self, sys: &Sys) -> Result<(), Fault> {
        let rate = self.info.quality.rate();
        while let Some(n) = sys.mic_read(&mut self.raw).ok_or(Fault::Mic).map(|n| (n > 0).then_some(n))? {
            let (p, ms) = (peak(&self.raw[..n]), n as u32 * 1000 / rate);
            self.level = self.level.max(p);
            if self.gain == 0 && self.auto.heard(p, ms.max(1)) {
                sys.mic_gain(self.amp());
            }
            if self.on {
                self.take(n);
            }
            if self.out_n > OUT - PIECE {
                break;
            }
        }
        if self.out_n >= PIECE { self.save(sys, PIECE) } else { Ok(()) }
    }

    fn take(&mut self, n: usize) {
        let pass = self.enc.as_ref().map_or(PASS / 2, |e| e.pass);
        let mut at = 0;
        while at < n {
            let k = (n - at).min(pass - self.pcm_n);
            self.pcm[self.pcm_n..self.pcm_n + k].copy_from_slice(&self.raw[at..at + k]);
            (self.pcm_n, at) = (self.pcm_n + k, at + k);
            if self.pcm_n == pass {
                self.pcm_n = 0;
                self.block(pass);
            }
        }
    }

    fn block(&mut self, n: usize) {
        let rate = self.info.quality.rate();
        self.gate.run(&mut self.pcm[..n], self.cut);
        self.idle = self.skip && self.gate.quiet as u64 * n as u64 * 1000 / rate as u64 > SILENCE_MS as u64;
        if self.idle {
            return;
        }
        self.encode(n);
        self.samples += n as u64;
        self.bar.1 = self.bar.1.max(peak(&self.pcm[..n]));
        if self.ms() / BAR_MS > self.bar.0 {
            let h = height(self.bar.1);
            self.recent[self.bar.0 as usize % BARS] = h;
            self.info.wave.push(h);
            self.bar = (self.bar.0 + 1, 0);
        }
    }

    fn encode(&mut self, n: usize) {
        match &mut self.enc {
            Some(e) => put(&mut self.out, &mut self.out_n, &mut self.size, e.frame(&self.pcm)),
            None => {
                for x in &self.pcm[..n] {
                    put(&mut self.out, &mut self.out_n, &mut self.size, &x.to_le_bytes());
                }
            }
        }
    }

    /// Write the first `n` waiting bytes.
    fn save(&mut self, sys: &Sys, n: usize) -> Result<(), Fault> {
        if !sys.append_file(self.path.s(), &self.out[..n]) {
            let full = matches!(sys.card_space(), Some((_, Some(free))) if free < 256);
            return Err(if full { Fault::Full } else { Fault::Card });
        }
        self.out.copy_within(n..self.out_n, 0);
        self.out_n -= n;
        Ok(())
    }

    /// End the recording and complete the file, also after a fault.
    pub fn finish(&mut self, sys: &Sys) -> bool {
        sys.mic_close();
        if !self.on {
            return false;
        }
        self.on = false;
        if self.pcm_n > 0 && !self.idle {
            // the encoder takes whole blocks only
            let n = self.enc.as_ref().map_or(self.pcm_n, |e| e.pass);
            self.pcm[self.pcm_n..].fill(0);
            self.encode(n);
            self.samples += self.pcm_n as u64;
        }
        if let Some(e) = self.enc.take() {
            put(&mut self.out, &mut self.out_n, &mut self.size, e.finish());
        }
        let mut ok = true;
        while ok && self.out_n > 0 {
            ok = self.save(sys, self.out_n.min(PIECE)).is_ok();
        }
        self.size -= self.out_n as u32;
        self.info.ms = self.ms();
        if !ok {
            self.info.ms = self.info.ms.min(((self.size - HEAD as u32) as u64 * 1000 / self.info.quality.bytes_per_second() as u64) as u32);
        }
        sys.patch_file(self.path.s(), 0, &self.info.head(self.size - HEAD as u32)) && ok
    }

    /// End the recording and delete it.
    pub fn discard(&mut self, sys: &Sys) {
        sys.mic_close();
        (self.on, self.enc) = (false, None);
        sys.remove_file(self.path.s());
    }
}

fn put(out: &mut [u8], n: &mut usize, size: &mut u32, b: &[u8]) {
    if let Some(d) = out.get_mut(*n..*n + b.len()) {
        d.copy_from_slice(b);
        *n += b.len();
        *size += b.len() as u32;
    }
}
