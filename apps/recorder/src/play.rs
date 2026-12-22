//! Playback of our own recordings: constant bit rate, so any time is found by counting.
use crate::codec::Decoder;
use crate::file::*;
use crate::sound::Stretch;
use sc_sdk::Sys;

/// The loudspeaker steps of the music player. Always starts at the first: the speaker is loud and easily damaged.
pub const GAINS: [u8; 17] = [0, 4, 6, 9, 13, 18, 25, 34, 46, 62, 82, 106, 134, 166, 200, 228, 255];
pub const FIRST_VOLUME: usize = 0;
/// In 1/256.
pub const SPEEDS: [(u32, &str); 5] = [(256, "1,0×"), (320, "1,25×"), (384, "1,5×"), (512, "2,0×"), (192, "0,75×")];
const FADE_MS: u32 = 120;
const FRAME: usize = 1152;
/// Smaller pieces of sound are not worth a call.
const WRITE_MIN: usize = 512;

pub struct Player {
    pub info: Info,
    pub path: Txt,
    size: u32,
    pub playing: bool,
    pub volume: usize,
    pub speed: usize,
    /// Where to go on, while stopped.
    at: u32,
    dec: Option<Decoder>,
    /// Bytes of the file: next to read, and read already.
    next: u32,
    buf: [u8; 8192],
    from: usize,
    to: usize,
    /// Samples of the recording handed to `stretch`, counted from its beginning.
    fed: u64,
    stretch: Stretch,
    out: [i16; WRITE_MIN + 960],
    out_n: usize,
    out_at: usize,
    /// Samples played since the start, for the fade.
    faded: u32,
    queue: usize,
    ended: bool,
}

impl Player {
    pub const fn new() -> Self {
        Player {
            info: Info::new(Quality::High, -1),
            path: Txt::EMPTY,
            size: 0,
            playing: false,
            volume: FIRST_VOLUME,
            speed: 0,
            at: 0,
            dec: None,
            next: 0,
            buf: [0; 8192],
            from: 0,
            to: 0,
            fed: 0,
            stretch: Stretch::new(),
            out: [0; WRITE_MIN + 960],
            out_n: 0,
            out_at: 0,
            faded: 0,
            queue: 0,
            ended: false,
        }
    }
    fn rate(&self) -> u32 {
        self.info.quality.rate()
    }
    pub fn load(&mut self, sys: &Sys, path: Txt, size: u32) -> bool {
        self.stop(sys);
        let mut h = [0; HEAD];
        let info = sys.read_file(path.s(), 0, &mut h).filter(|n| *n == HEAD).and_then(|_| Info::decode(&h, size));
        let Some(info) = info else { return false };
        (self.info, self.path, self.size, self.at, self.speed) = (info, path, size, 0, 0);
        true
    }
    /// Write the marks back.
    pub fn save_marks(&self, sys: &Sys) -> bool {
        sys.patch_file(self.path.s(), 0, &self.info.head(self.size - HEAD as u32))
    }

    pub fn position(&self, sys: &Sys) -> u32 {
        if !self.playing {
            return self.at;
        }
        let speed = SPEEDS[self.speed].0 as u64;
        let queued = (self.queue.saturating_sub(sys.audio_space()) + self.out_n - self.out_at) as u64;
        let heard = self.fed.saturating_sub(self.stretch.waiting() as u64 + queued * speed / 256);
        ((heard * 1000 / self.rate() as u64) as u32).min(self.info.ms)
    }

    pub fn start(&mut self, sys: &Sys) -> bool {
        if self.at + 200 >= self.info.ms {
            self.at = 0;
        }
        // before the output opens: whatever was set earlier may be louder
        sys.audio_volume(GAINS[self.volume]);
        if !sys.audio_open(self.rate()) {
            return false;
        }
        sys.audio_volume(GAINS[self.volume]);
        self.queue = sys.audio_space();
        let q = self.info.quality;
        self.dec = if q.wav() { None } else { Decoder::open() };
        if q.wav() {
            self.fed = self.at as u64 * self.rate() as u64 / 1000;
            self.next = HEAD as u32 + self.fed as u32 * 2;
        } else {
            let (samples, bytes) = frame(q);
            // the frames before are needed to decode this one
            let n = (self.at as u64 * self.rate() as u64 / 1000 / samples as u64).saturating_sub(2);
            self.fed = n * samples as u64;
            self.next = HEAD as u32 + n as u32 * bytes;
        }
        (self.from, self.to, self.out_n, self.out_at, self.faded, self.ended) = (0, 0, 0, 0, 0, false);
        self.stretch.reset(self.rate());
        self.stretch.speed = SPEEDS[self.speed].0;
        self.playing = true;
        true
    }
    pub fn stop(&mut self, sys: &Sys) {
        if self.playing {
            self.at = self.position(sys);
            self.playing = false;
            sys.audio_close();
        }
    }
    pub fn seek(&mut self, sys: &Sys, ms: u32) {
        let on = self.playing;
        self.stop(sys);
        self.at = ms.min(self.info.ms);
        if on {
            self.start(sys);
        }
    }
    pub fn next_speed(&mut self) {
        self.speed = (self.speed + 1) % SPEEDS.len();
        self.stretch.speed = SPEEDS[self.speed].0;
    }
    pub fn set_volume(&mut self, sys: &Sys, up: bool) {
        self.volume = if up { (self.volume + 1).min(GAINS.len() - 1) } else { self.volume.saturating_sub(1) };
        sys.audio_volume(GAINS[self.volume]);
    }

    /// Keep the output busy. True: the end was reached.
    pub fn run(&mut self, sys: &Sys) -> bool {
        // a few blocks at a time, to answer the keys
        for _ in 0..12 {
            if !self.playing || sys.audio_space() < self.out.len() {
                return false;
            }
            if self.out_at < self.out_n {
                self.out_at += sys.audio_write(&self.out[self.out_at..self.out_n]);
                continue;
            }
            (self.out_at, self.out_n) = (0, 0);
            while self.out_n < WRITE_MIN {
                let n = self.stretch.pull(&mut self.out[self.out_n..]);
                self.out_n += n;
                if n == 0 && (self.ended || !self.feed(sys)) {
                    self.ended = true;
                    break;
                }
            }
            let whole = self.rate() * FADE_MS / 1000;
            for x in &mut self.out[..self.out_n] {
                if self.faded < whole {
                    *x = (*x as i64 * self.faded as i64 / whole as i64) as i16;
                    self.faded += 1;
                }
            }
            if self.out_n == 0 {
                // let the queue run out
                if sys.audio_space() + 64 >= self.queue {
                    self.stop(sys);
                    self.at = 0;
                    return true;
                }
                return false;
            }
        }
        false
    }

    /// One more block of the recording into `stretch`. False at the end.
    fn feed(&mut self, sys: &Sys) -> bool {
        if self.to - self.from < 2 * FRAME {
            self.buf.copy_within(self.from..self.to, 0);
            (self.to, self.from) = (self.to - self.from, 0);
            let left = self.size.saturating_sub(self.next) as usize;
            let want = left.min(self.buf.len() - self.to) & !1;
            if want > 0 {
                let n = sys.read_file(self.path.s(), self.next, &mut self.buf[self.to..self.to + want]).unwrap_or(0);
                self.next += n as u32;
                self.to += n;
            }
        }
        let b = &self.buf[self.from..self.to];
        let mut pcm = [0i16; FRAME];
        let n = match &mut self.dec {
            None => {
                let n = (b.len() / 2).min(FRAME / 2);
                for (x, d) in pcm.iter_mut().zip(b.chunks_exact(2)).take(n) {
                    *x = i16::from_le_bytes([d[0], d[1]]);
                }
                self.from += n * 2;
                n
            }
            Some(d) => match d.frame(b, &mut pcm) {
                Some((used, n)) => {
                    self.from += used;
                    if n == 0 {
                        self.fed += frame(self.info.quality).0 as u64;
                        return true;
                    }
                    n
                }
                // a damaged frame: go on with the next
                None => {
                    let (samples, bytes) = frame(self.info.quality);
                    if b.len() <= bytes as usize {
                        return false;
                    }
                    self.from += bytes as usize;
                    self.fed += samples as u64;
                    return true;
                }
            },
        };
        self.fed += n as u64;
        self.stretch.feed(&pcm[..n]) && n > 0
    }
}

/// Samples and bytes of an MP3 frame. The rates are chosen so that every frame has the same size.
fn frame(q: Quality) -> (u32, u32) {
    let samples = if q.rate() < 32_000 { 576 } else { 1152 };
    (samples, samples / 8 * q.kbps() * 1000 / q.rate())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::Encoder;

    #[test]
    fn frames_are_where_they_are_expected() {
        let _one = crate::codec::ONE.lock();
        for q in [Quality::Speech, Quality::Standard, Quality::High] {
            let (samples, bytes) = frame(q);
            let mut e = Encoder::open(q.rate(), q.kbps()).unwrap();
            assert_eq!(e.pass, samples as usize);
            let mut mp3 = vec![];
            for i in 0..200usize {
                let pcm: Vec<i16> = (0..e.pass).map(|k| ((i * k * 37) as i16) >> (i % 9)).collect();
                mp3.extend_from_slice(e.frame(&pcm));
            }
            mp3.extend_from_slice(e.finish());
            for f in mp3.chunks_exact(bytes as usize) {
                assert!(f[0] == 0xff && f[1] >> 5 == 7, "{q:?}");
            }
            // starting in the middle works after a few frames
            let (mut d, mut at, mut good, mut out) = (Decoder::open().unwrap(), 100 * bytes as usize, 0, [0; 1152]);
            for _ in 0..50 {
                let (used, n) = d.frame(&mp3[at..], &mut out).unwrap();
                assert!(n == 0 && good == 0 || n == samples as usize, "{q:?}");
                at += used;
                good += (n > 0) as i32;
            }
            assert!(good >= 47, "{q:?}: {good}");
        }
    }
}
