//! Sound for the paired headset: applications write mono PCM here instead of to the DAC, the pairing session takes
//! it out as SBC packets. Single-threaded, like the rest of the Bluetooth code.
use crate::hw::millis;
use sc_bluetooth::sbc::{Encoder, SAMPLES};

/// Loudest sample that ever leaves, whatever the volume. Raised only in agreed steps (1036 = -30 dB).
const PEAK: i32 = 1036;
/// No frame leaves with a scale factor above this.
const SCALE_MAX: u8 = (32 - PEAK.leading_zeros()) as u8;
/// Sound kept ahead of the clock in the controller and the headset.
const LEAD_MS: u32 = 150;
/// At most 200 ms: the player closes the output that long after the last sample.
const RING: usize = 8192;

struct Sound {
    /// Input rate, 0 = closed.
    rate: u32,
    /// Rate of the headset, 0 = no stream.
    hz: u32,
    at: usize,
    len: usize,
    phase: u32,
    prev: i32,
    volume: u8,
    /// Current gain times 256; follows the volume slowly, from 0 after `open`.
    gain: i32,
    /// The clock the packets follow, and samples sent since.
    start: Option<u32>,
    done: u32,
    dry: u32,
    /// The loudness check failed: silent until the next start.
    muted: bool,
}

static mut S: Sound = Sound {
    rate: 0, hz: 0, at: 0, len: 0, phase: 0, prev: 0, volume: 255, gain: 0, start: None, done: 0, dry: 0, muted: false,
};

fn sound() -> &'static mut Sound {
    unsafe { &mut *core::ptr::addr_of_mut!(S) }
}

/// The DAC's buffer: `open` closed the DAC.
fn ring() -> &'static mut [i16; RING] {
    crate::audio::spare()
}

/// Take over the output if a headset is paired and Bluetooth is on, connected yet or not: the loudspeaker never
/// steps in for it.
pub fn open(rate: u32) -> bool {
    close();
    if !super::pairing::headset() {
        return false;
    }
    crate::audio::close();
    let s = sound();
    (s.rate, s.phase, s.prev, s.gain, s.dry) = (rate, 0, 0, 0, 0);
    true
}

pub fn close() {
    let s = sound();
    (s.rate, s.at, s.len, s.start, s.done) = (0, 0, 0, None, 0);
}

pub fn active() -> bool {
    sound().rate != 0
}

pub fn set_volume(volume: u8) {
    sound().volume = volume;
}

/// For the console: times it ran dry, samples in the queue, samples that found no room.
#[cfg(feature = "ram-trial")]
pub fn seen() -> [u32; 3] {
    let s = sound();
    [s.dry, s.len as u32, unsafe { REFUSED }]
}
#[cfg(feature = "ram-trial")]
static mut REFUSED: u32 = 0;

pub fn dry() -> u32 {
    sound().dry
}

/// The stream to the headset started at this rate, or ended (0).
pub(super) fn stream(hz: u32) {
    let s = sound();
    (s.hz, s.at, s.len, s.start, s.done) = (hz, 0, 0, None, 0);
}

pub fn space() -> usize {
    let s = sound();
    if s.rate == 0 || s.hz == 0 {
        return 0;
    }
    ((RING - s.len) as u32 * s.rate / s.hz).saturating_sub(2) as usize
}

pub fn write(pcm: &[i16]) -> usize {
    let n = pcm.len().min(space());
    #[cfg(feature = "ram-trial")]
    unsafe {
        REFUSED = REFUSED.wrapping_add((pcm.len() - n) as u32);
    }
    let (s, ring) = (sound(), ring());
    if n == 0 {
        return 0;
    }
    let step = (s.rate << 15) / s.hz * 2;
    let mut end = s.at + s.len;
    for &x in &pcm[..n] {
        let x = x as i32;
        while s.phase < 1 << 16 {
            if s.len < RING {
                ring[end % RING] = (s.prev + ((x - s.prev) * (s.phase >> 2) as i32 >> 14)) as i16;
                end += 1;
                s.len += 1;
            }
            s.phase += step;
        }
        s.phase -= 1 << 16;
        s.prev = x;
    }
    n
}

/// Encode the next `count` frames into `out` if they are due.
pub(super) fn packet(encoder: &mut Encoder, count: usize, out: &mut [u8]) -> Option<usize> {
    let s = sound();
    if s.rate == 0 || s.hz == 0 || s.muted || count == 0 || s.len < count * SAMPLES {
        return None;
    }
    let now = millis();
    let sent = s.done as u64 * 1000 / s.hz as u64;
    if let Some(start) = s.start {
        let clock = now.wrapping_sub(start) as u64;
        if sent >= clock + LEAD_MS as u64 {
            return None;
        }
        if sent < clock {
            // Ran dry or was paused.
            s.dry += 1;
            s.start = None;
        }
    }
    if s.start.is_none() {
        // Start with a reserve, or the first slow read is heard as a gap.
        if s.len < RING * 3 / 4 {
            return None;
        }
        (s.start, s.done) = (Some(now), 0);
    }
    let ring = ring();
    let target = (s.volume as i32 * PEAK / 255) << 8;
    // From silence to the full level in about a second.
    let step = (PEAK << 8) / (s.hz as i32 / SAMPLES as i32) + 1;
    let mut len = 0;
    for _ in 0..count {
        s.gain += (target - s.gain).clamp(-step, step);
        let gain = s.gain >> 8;
        let mut pcm = [0i16; 2 * SAMPLES];
        for (i, p) in pcm.chunks_exact_mut(2).enumerate() {
            let v = ring[(s.at + i) % RING] as i32 * gain >> 15;
            p.fill(v.clamp(-PEAK, PEAK) as i16);
        }
        s.at = (s.at + SAMPLES) % RING;
        s.len -= SAMPLES;
        s.done += SAMPLES as u32;
        let n = encoder.frame(&pcm, &mut out[len..]);
        if out[len + 4..len + 12].iter().any(|b| b >> 4 > SCALE_MAX || b & 15 > SCALE_MAX) {
            s.muted = true;
            return None;
        }
        len += n;
    }
    Some(len)
}
