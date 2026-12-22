//! What happens to the samples between the microphone and the encoder, and between the decoder and the loudspeaker.

pub fn peak(pcm: &[i16]) -> i32 {
    pcm.iter().map(|x| (*x as i32).abs()).max().unwrap_or(0)
}
fn rms(pcm: &[i16]) -> i32 {
    let sum: u64 = pcm.iter().map(|x| (*x as i32 * *x as i32) as u64).sum();
    (sum / pcm.len().max(1) as u64).isqrt() as i32
}
/// Decibels below full scale, -60..=0.
pub fn db(peak: i32) -> i32 {
    let (mut v, mut d) = (peak, 0);
    while v < 30_935 && d > -60 {
        v = v * 1149 / 1024 + 1;
        d -= 1;
    }
    d
}
/// A peak as a height, 0..=255: the square root, so quiet speech is still visible.
pub fn height(peak: i32) -> u8 {
    ((peak as u32 * 2).isqrt()).min(255) as u8
}

/// Quietens what is not much louder than the constant noise of the room.
pub struct Gate {
    /// The noise, in 1/256.
    floor: i32,
    /// The present gain, 0..=4096.
    gain: i32,
    /// Blocks since the last sound.
    pub quiet: u32,
}
const HOLD: u32 = 8;
impl Gate {
    pub const fn new() -> Self {
        Gate { floor: 40 << 8, gain: 4096, quiet: 0 }
    }
    /// Listen to a block; `cut`: also quieten it.
    pub fn run(&mut self, pcm: &mut [i16], cut: bool) {
        let r = rms(pcm) << 8;
        // down to a quieter room at once, up slowly: speech has gaps
        self.floor = if r < self.floor { r.max(1 << 8) } else { (self.floor + (self.floor >> 9) + 1).min(400 << 8) };
        self.quiet = if r > self.floor * 3 { 0 } else { self.quiet.saturating_add(1) };
        if !cut {
            return;
        }
        let want = if self.quiet < HOLD { 4096 } else { 600 };
        let (from, n) = (self.gain, pcm.len() as i32);
        for (i, x) in pcm.iter_mut().enumerate() {
            *x = (*x as i32 * (from + (want - from) * i as i32 / n) >> 12) as i16;
        }
        self.gain = want;
    }
}

/// Automatic microphone gain, in the amplifier's 8 steps.
pub struct Auto {
    pub step: u8,
    top: i32,
    ms: u32,
}
/// Above this step there is more noise but no more voice.
const STEP_MAX: u8 = 6;
impl Auto {
    pub const fn new() -> Self {
        Auto { step: 5, top: 0, ms: 0 }
    }
    /// A block with this peak and length went by. True: `step` changed.
    pub fn heard(&mut self, peak: i32, ms: u32) -> bool {
        self.top = self.top.max(peak);
        self.ms += ms;
        let new = match self.top {
            27_000.. if self.ms >= 200 => self.step.saturating_sub(1),
            0..=2_500 if self.ms >= 4_000 => (self.step + 1).min(STEP_MAX),
            _ if self.ms >= 4_000 => self.step,
            _ => return false,
        };
        (self.top, self.ms) = (0, 0);
        core::mem::replace(&mut self.step, new) != new
    }
}

/// Changes the speed but not the pitch: short pieces are joined where they fit best.
pub struct Stretch {
    b: [i16; 8192],
    n: usize,
    tail: [i16; OVERLAP_MAX],
    started: bool,
    rate: usize,
    /// 256: normal.
    pub speed: u32,
}
const OVERLAP_MAX: usize = 384;
impl Stretch {
    pub const fn new() -> Self {
        Stretch { b: [0; 8192], n: 0, tail: [0; OVERLAP_MAX], started: false, rate: 48_000, speed: 256 }
    }
    pub fn reset(&mut self, rate: u32) {
        (self.n, self.started, self.rate) = (0, false, rate as usize);
    }
    /// Samples waiting inside.
    pub fn waiting(&self) -> usize {
        self.n
    }
    /// False: no room, `pull` first.
    pub fn feed(&mut self, pcm: &[i16]) -> bool {
        let Some(d) = self.b.get_mut(self.n..self.n + pcm.len()) else { return false };
        d.copy_from_slice(pcm);
        self.n += pcm.len();
        true
    }
    /// Samples written to `out` (at least 960 long); 0: feed more.
    pub fn pull(&mut self, out: &mut [i16]) -> usize {
        if self.speed == 256 {
            let n = self.n.min(out.len());
            out[..n].copy_from_slice(&self.b[..n]);
            self.started = false;
            self.drop(n);
            return n;
        }
        let (hop, over, search) = (self.rate / 50, self.rate / 125, self.rate / 100);
        let used = hop * self.speed as usize / 256;
        if self.n < (search + hop + over).max(used) {
            return 0;
        }
        let mut at = 0;
        if self.started {
            let miss = |k: usize| -> i32 { (0..over).step_by(4).map(|i| (self.tail[i] as i32 - self.b[k + i] as i32).abs()).sum() };
            at = (0..search).step_by(3).min_by_key(|k| miss(*k)).unwrap_or(0);
        }
        out[..hop].copy_from_slice(&self.b[at..at + hop]);
        if self.started {
            for i in 0..over {
                let t = i as i32 * 256 / over as i32;
                out[i] = ((self.tail[i] as i32 * (256 - t) + out[i] as i32 * t) >> 8) as i16;
            }
        }
        self.tail[..over].copy_from_slice(&self.b[at + hop..at + hop + over]);
        self.started = true;
        self.drop(used);
        hop
    }
    fn drop(&mut self, n: usize) {
        self.b.copy_within(n..self.n, 0);
        self.n -= n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, amp: f32, rate: f32, n: usize) -> Vec<i16> {
        (0..n).map(|i| ((i as f32 * hz * core::f32::consts::TAU / rate).sin() * amp) as i16).collect()
    }

    #[test]
    fn decibels() {
        for p in [40, 300, 1000, 4000, 16_384, 32_767] {
            let want = 20.0 * (p as f32 / 32_768.0).log10();
            assert!((db(p) as f32 - want).abs() < 1.6, "{p}: {} {want}", db(p));
        }
        assert_eq!((db(0), db(32_768), height(0), height(32_768)), (-60, 0, 0, 255));
    }

    #[test]
    fn the_gate_lets_speech_through() {
        let mut g = Gate::new();
        let noise = sine(130.0, 30.0, 16_000.0, 576);
        for _ in 0..60 {
            let mut b = noise.clone();
            g.run(&mut b, true);
        }
        let mut b = noise.clone();
        g.run(&mut b, true);
        assert!(peak(&b) < 8 && g.quiet > 40);
        let voice = sine(200.0, 3000.0, 16_000.0, 576);
        for _ in 0..200 {
            b = voice.clone();
            g.run(&mut b, true);
        }
        assert!(b == voice && g.quiet == 0);
    }

    #[test]
    fn automatic_gain() {
        let mut a = Auto::new();
        assert!((0..3).any(|_| a.heard(32_000, 100)) && a.step == 4);
        assert!(!(0..100).any(|_| a.heard(9_000, 100)));
        assert!((0..100).any(|_| a.heard(500, 100)));
        (0..900).for_each(|_| { a.heard(100, 100); });
        assert_eq!(a.step, STEP_MAX);
    }

    #[test]
    fn speed_keeps_the_pitch() {
        let pcm = sine(300.0, 8000.0, 16_000.0, 32_000);
        for speed in [192u32, 256, 384, 512] {
            let mut s = Stretch::new();
            s.reset(16_000);
            s.speed = speed;
            let (mut out, mut b) = (vec![], [0i16; 960]);
            for f in pcm.chunks(576) {
                assert!(s.feed(f));
                loop {
                    match s.pull(&mut b) {
                        0 => break,
                        n => out.extend_from_slice(&b[..n]),
                    }
                }
            }
            let want = 32_000 * 256 / speed as i32;
            assert!((out.len() as i32 - want).abs() < 1600, "{speed}: {}", out.len());
            let ups = out.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f32;
            let hz = ups * 16_000.0 / out.len() as f32;
            assert!((hz - 300.0).abs() < 8.0, "{speed}: {hz} Hz");
            // no clicks at the joints
            assert!(out.windows(2).all(|w| (w[0] as i32 - w[1] as i32).abs() < 1600), "{speed}");
        }
    }
}
