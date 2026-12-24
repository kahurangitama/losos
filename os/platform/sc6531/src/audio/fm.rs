//! Sound of the FM receiver. The receiver feeds the VBC's ADC input, and the VBC adds that to its (silent) DAC data: no DMA and no
//! CPU work. The path is stock's (`ps.bin` 0x895dc, 0x8d090, 0x8ce42, 0x8cf5c).
//!
//! The loudspeaker hears it too on this phone, even with its amplifier and mixer bits off ([`HEADPHONES`]).
//!
//! The volume is the side tone gain: the receiver's signal joins behind the DAC gain, which does not touch it. The datasheet
//! contradicts itself about which way these gains turn, so [`check`] measures that, and then the receiver's own signal at the
//! quietest level, with the analog outputs off, before anything can be heard. If the result is unclear there is no sound. The
//! output limiter ([`LIMIT`]) sits behind the measuring point: it is set, but not proven.
use super::*;

const SWITCHES: usize = (VBC + 0x18) as usize;
const INPUT: usize = (VBC + 0x3c) as usize;
const DAC_PATH: usize = (VBC + 0x40) as usize;
const DAC_GAIN: usize = (VBC + 0x44) as usize;
const DAC_LIMIT: usize = (VBC + 0x48) as usize;
const SIDE_GAIN: [usize; 2] = [(VBC + 0x78) as usize, (VBC + 0x7c) as usize];
const ADC_PATH: usize = (VBC + 0x80) as usize;
const ADC_GAIN: usize = (VBC + 0x84) as usize;

const RUN: u32 = 1 << 15;
const CPU_ACCESS: u32 = 1 << 10;
const SECOND_BUFFER: u32 = 1 << 9;
/// Both ADC channels, in `AUDIO_CTL`.
const ADC_ON: u32 = 1 << 4 | 1 << 3;
/// Both DAC channels add the ADC data.
const ADD_FM: u32 = 0b0101;
/// Both ADC gain stages take the DAC output instead of the input.
const LOOP_BACK: u32 = 0b11 << 4;
const WIDE: u32 = 1 << 8;
const FRAME: usize = 160;

const ANALOG_OUT: u32 = 0x1ba7;
const HEADPHONES: u32 = 1 << 7 | 1 << 2;
/// DAC enables and output drivers of `B+0x1c`; DAC power of `B+0x10`.
const DRIVERS: u32 = 0x3823;
const DAC_POWER: u32 = 0x0180;

/// Output limit in units of 1/128 of full scale, less one: 1/16 of full scale (-24 dB). Raise only after a listening test.
const LIMIT: u32 = 0x07;
/// Gain code for 0 dB; a step is 0.75 dB.
const UNITY: i32 = 0x18;
/// Steps below unity where every fade starts, and which the self-test proves: 36 dB.
const QUIETEST: i32 = 48;
/// Steps below unity at volume 1: 15.75 dB, chosen by ear on the phone. The loudest volume is unity, also heard there.
const FIRST: i32 = 21;

struct Sound {
    open: bool,
    /// The self-test failed: stay silent until the receiver is opened again.
    refused: bool,
    audible: bool,
    /// The direction in which the gain code makes it quieter: 1 or -1; 0 until it is measured, once after a restart.
    quieter: i32,
    /// Steps below unity now.
    cut: i32,
    /// Peaks the self-test saw. DAC data: silence, unity, code +8, code -8. The receiver: unity, the quietest volume, its input.
    seen: [i32; 7],
}
static mut SOUND: Sound = Sound { open: false, refused: false, audible: false, quieter: 0, cut: QUIETEST, seen: [0; 7] };

fn sound() -> &'static mut Sound {
    // SAFETY: single-threaded; never held across a call that takes it again.
    unsafe { &mut *core::ptr::addr_of_mut!(SOUND) }
}

/// The volume (1 is the quietest) as steps below unity.
fn cut_for(level: u8) -> i32 {
    let max = sc_abi::RADIO_VOLUME_MAX;
    FIRST * (max - level.clamp(1, max)) as i32 / (max as i32 - 1)
}

/// The self-test's verdict on the peaks it saw. A step of 8 is 6 dB, up or down.
fn direction([silence, unity, up, down]: [i32; 4]) -> Option<i32> {
    if silence > 16 || unity < 64 {
        return None;
    }
    let half = |x: i32| (unity * 2 / 5..=unity * 3 / 5).contains(&x);
    let twice = |x: i32| (unity * 8 / 5..=unity * 12 / 5).contains(&x);
    match (half(up) && twice(down), half(down) && twice(up)) {
        (true, false) => Some(1),
        (false, true) => Some(-1),
        _ => None,
    }
}

/// Fill both DAC buffers with a square wave; the VBC repeats them for ever. It must be stopped.
pub(super) fn fill(level: i16) {
    for half in [0, SECOND_BUFFER] {
        hw::wr(SWITCHES, CPU_ACCESS | half);
        for i in 0..FRAME {
            let x = if i / 20 % 2 == 0 { level } else { -level };
            hw::wr(VBC as usize, x as u16 as u32);
            hw::wr(VBC as usize + 4, x as u16 as u32);
        }
    }
    hw::wr(SWITCHES, 0);
}

/// The peak the ADC side records.
fn capture() -> i32 {
    hw::wr(SWITCHES, RUN);
    hw::delay_ms(40);
    hw::wr(SWITCHES, 0);
    let mut peak = 0;
    for half in [0, SECOND_BUFFER] {
        hw::wr(SWITCHES, CPU_ACCESS | half);
        for _ in 0..FRAME {
            for ch in [8, 12] {
                peak = peak.max((hw::rd(VBC as usize + ch) as u16 as i16 as i32).abs());
            }
        }
    }
    hw::wr(SWITCHES, 0);
    peak
}

/// What comes out of the DAC gain for a square wave of this level. Nothing may be connected to the analog outputs.
fn measure(level: i16, code: i32) -> i32 {
    fill(level);
    hw::wr(DAC_GAIN, dac_code(code));
    capture()
}

fn check() -> Option<i32> {
    let seen = &mut sound().seen;
    *seen = [0; 7];
    hw::set(ADC_PATH, LOOP_BACK);
    hw::wr(ADC_GAIN, 0x1818);
    let four = [(0, 0), (1024, 0), (1024, 8), (1024, -8)].map(|(x, by)| measure(x, UNITY + by));
    seen[..4].copy_from_slice(&four);
    // The side tone takes the receiver's signal before the loop-back switch, so the loop shows what the outputs would get.
    let quieter = direction(four).filter(|q| {
        fill(0);
        hw::wr(DAC_GAIN, dac_code(UNITY));
        hw::set(DAC_PATH, ADD_FM);
        side_gain(UNITY);
        seen[4] = loudest();
        side_gain(UNITY + q * QUIETEST);
        seen[5] = loudest();
        hw::clr(DAC_PATH, 0xff);
        quiet_enough(seen[4], seen[5])
    });
    hw::clr(ADC_PATH, LOOP_BACK);
    seen[6] = capture();
    quieter
}

/// Long enough to bridge a short pause in the programme.
fn loudest() -> i32 {
    (0..6).map(|_| capture()).max().unwrap_or(0)
}

/// Full scale 36 dB down is 520. The signal must be there at unity, or this proves nothing.
fn quiet_enough(unity: i32, quietest: i32) -> bool {
    unity >= 1024 && quietest <= 600 && quietest * 8 <= unity
}

fn side_gain(code: i32) {
    for reg in SIDE_GAIN {
        hw::wr(reg, 1 << 12 | (code.clamp(0, 0x7f) as u32) << 4 | 3);
    }
}

/// The gain code for both channels, switched on.
fn dac_code(code: i32) -> u32 {
    let one = 0x80 | code.clamp(0, 0x7f) as u32;
    one << 8 | one
}

fn set_cut(s: &mut Sound, cut: i32) {
    s.cut = cut;
    side_gain(UNITY + s.quieter * cut);
}

fn speaker_is_cut() -> bool {
    hw::adi_read(B) & AMP_A == 0 && hw::adi_read(B + 0x20) & (3 | SPEAKER_MIX) == 0
}

/// The codec running with the receiver as its ADC input, nothing connected to the outputs.
fn connect() {
    hw::wr(SWITCHES, 0);
    fld(false, B + 0x20, ANALOG_OUT);
    hw::clr(AUDIO_CTL, ADC_ON);
    codec_on(true);
    speaker_cut();
    hw::wr((VBC + 0x10) as usize, 0x9f9f);
    hw::wr(INPUT, hw::rd(INPUT) & !3 | 1);
    hw::clr(DAC_PATH, 0xff);
    hw::set(AUDIO_CTL, ADC_ON);
}

/// Set the path up, silent. The receiver must be running: it clocks the ADC side. False if the self-test failed.
pub fn open() -> bool {
    let s = sound();
    if s.open || s.refused || super::voice::active() {
        return s.open;
    }
    record::stop();
    super::close();
    // SAFETY: single-threaded.
    let powered = unsafe { &mut S.powered };
    speaker_cut();
    if !*powered {
        power_on(true);
        *powered = true;
    }
    s.open = true;
    connect();
    // Right after power-up the ADC side may not record yet: start over.
    for _ in 0..3 {
        if s.quieter != 0 {
            break;
        }
        fld(false, B + 0x1c, DRIVERS);
        fld(false, B + 0x10, DAC_POWER);
        s.quieter = check().unwrap_or(0);
        connect();
    }
    fill(0);
    if s.quieter == 0 || !speaker_is_cut() {
        close();
        s.refused = true;
        return false;
    }
    set_cut(s, QUIETEST);
    hw::wr(DAC_LIMIT, WIDE | LIMIT);
    hw::wr(DAC_GAIN, dac_code(UNITY));
    hw::wr(SWITCHES, RUN);
    true
}

/// The receiver's sound recorded into memory, for the Bluetooth headset, or the microphone's. The analog outputs stay off.
pub mod record {
    use super::*;

    const RECORD_DMA: u32 = 1 << 11;
    /// A free standard DMA channel; the ADC's request is number 9, two before the DAC's.
    const CHANNEL: u32 = 5;
    const CH: usize = 0x2010_1000 + (CHANNEL as usize - 1) * 0x40;
    const REQUEST: usize = 0x2010_2020;
    /// The rate is measured over this time.
    const PROBE_MS: u32 = 150;

    struct Record {
        on: bool,
        /// The microphone, not the receiver.
        mic: bool,
        half: usize,
        /// Samples in a half.
        size: usize,
        /// Times a half was full before it was taken: sound is missing there.
        lost: u32,
        /// Samples of this half already taken.
        taken: usize,
        total: u32,
        since: u32,
        rate: u32,
    }
    static mut REC: Record = Record { on: false, mic: false, half: 0, size: 0, lost: 0, taken: 0, total: 0, since: 0, rate: 0 };

    fn rec() -> &'static mut Record {
        // SAFETY: single-threaded.
        unsafe { &mut *core::ptr::addr_of_mut!(REC) }
    }

    /// The microphone gets both DMA buffers. The receiver gets the second one; the first is the Bluetooth queue.
    fn at(half: usize) -> usize {
        if rec().mic { base(half) } else { base(1) + half * rec().size * 2 }
    }

    fn aim(half: usize) {
        hw::wr(CH + CFG, 0x0003_0000);
        hw::wr(CH + SRC, VBC + 8);
        hw::wr(CH + DST, at(half) as u32);
        hw::wr(CH + FRAG, 0x5010_0000 | FRAME as u32 * 2);
        hw::wr(CH + BLK, rec().size as u32 * 2);
        hw::wr(CH + INT, 0x1f00_0002);
        hw::wr(CH + CFG, 0x0002_0001);
    }

    fn filled(half: usize) -> usize {
        ((hw::rd(CH + DST) as usize).saturating_sub(at(half)) / 2).min(rec().size) / FRAME * FRAME
    }

    pub fn on() -> bool {
        rec().on
    }

    /// Measured, 0 at first.
    pub fn rate() -> u32 {
        rec().rate
    }

    pub fn mic() -> bool {
        rec().on && rec().mic
    }

    pub fn start() {
        begin(None);
    }

    /// Record the microphone instead, at `code` * 4000 Hz.
    pub fn start_mic(code: u32) {
        begin(Some(code));
    }

    fn begin(mic: Option<u32>) {
        if on() || super::super::voice::active() {
            return;
        }
        super::close();
        super::super::close();
        speaker_cut();
        // SAFETY: single-threaded.
        let powered = unsafe { &mut S.powered };
        if !*powered {
            power_on(true);
            *powered = true;
        }
        connect();
        fld(false, B + 0x1c, DRIVERS);
        fld(false, B + 0x10, DAC_POWER);
        if let Some(code) = mic {
            hw::clr(INPUT, 3);
            super::super::mic::adc(true, code);
            super::super::mic::path(true);
        }
        fill(0);
        hw::wr(ADC_GAIN, 0x1818);
        // Nothing writes to the buffer after this, so no cache line can go over what the DMA stores.
        for half in if mic.is_some() { 0..2 } else { 1..2 } {
            crate::cpu::flush_inval_dcache(base(half) as *const u8, BUF * 2);
        }
        let size = if mic.is_some() { BUF } else { BUF / 2 } / FRAME * FRAME;
        let rate = mic.map_or(0, |code| code * 4000);
        *rec() = Record { on: true, mic: mic.is_some(), half: 0, size, lost: 0, taken: 0, total: 0, since: hw::millis(), rate };
        hw::wr(REQUEST, CHANNEL);
        aim(0);
        hw::wr(SWITCHES, RECORD_DMA);
        hw::wr(SWITCHES, RUN | RECORD_DMA);
    }

    pub fn stop() {
        let r = rec();
        if !r.on {
            return;
        }
        r.on = false;
        hw::wr(SWITCHES, 0);
        hw::wr(CH + CFG, 0);
        hw::wr(CH + INT, 0x1f00_0000);
        if r.mic {
            super::super::mic::path(false);
            super::super::mic::adc(false, 0);
        }
        hw::clr(AUDIO_CTL, ADC_ON);
        hw::clr(INPUT, 3);
        apply_tune_dac();
    }

    /// Hand over what was recorded since the last call, at most `max` samples (more than two DMA fragments).
    pub fn take(max: usize, mut sink: impl FnMut(&[i16])) {
        let r = rec();
        if !r.on {
            return;
        }
        let mut n = filled(r.half);
        let half = r.half;
        if n >= r.size / 4 && n.saturating_sub(r.taken) + FRAME <= max {
            // Not in the middle of a fragment; the next one is about 3 ms away.
            hw::wr(CH + CFG, 0);
            n = filled(half);
            r.lost += (n == r.size) as u32;
            r.half ^= 1;
            aim(r.half);
        }
        let new = n.saturating_sub(r.taken).min(max);
        let from = at(half) + r.taken * 2;
        crate::cpu::flush_inval_dcache(from as *const u8, new * 2);
        r.total = r.total.wrapping_add(new as u32);
        if r.rate != 0 && new > 0 {
            // SAFETY: inside the buffer, and the DMA is past it.
            sink(unsafe { core::slice::from_raw_parts(from as *const i16, new) });
        }
        r.taken = if r.half == half { r.taken + new } else { 0 };
        let ms = hw::millis().wrapping_sub(r.since);
        if r.rate == 0 && ms >= PROBE_MS {
            r.rate = nearest_rate(r.total * 1000 / ms);
        }
    }

    /// For the console: halves that ran full.
    #[cfg(feature = "ram-trial")]
    pub fn lost() -> u32 {
        rec().lost
    }

    /// For the console: the DMA's position (microphone: halves that ran full), samples so far, the rate.
    #[cfg(feature = "ram-trial")]
    pub fn seen() -> [u32; 3] {
        let r = rec();
        [if r.mic { r.lost } else { hw::rd(CH + DST) }, r.total, r.rate]
    }
}

/// The standard rate within 10 % of this one, or 0.
fn nearest_rate(hz: u32) -> u32 {
    let r = [8_000, 16_000, 24_000, 32_000, 44_100, 48_000, 96_000].into_iter().min_by_key(|r: &u32| r.abs_diff(hz)).unwrap_or(0);
    if r.abs_diff(hz) <= r / 10 { r } else { 0 }
}

/// Fade to this volume; 0 is silence.
pub fn play(level: u8) {
    let s = sound();
    if !s.open || level == 0 && !s.audible {
        return;
    }
    let to = if level == 0 { QUIETEST } else { cut_for(level) };
    if !s.audible {
        set_cut(s, QUIETEST);
        fld(true, B + 0x20, HEADPHONES);
        hw::set(DAC_PATH, ADD_FM);
        s.audible = true;
    }
    while s.cut != to {
        set_cut(s, s.cut + (to - s.cut).signum());
        hw::delay_ms(4);
    }
    if level == 0 {
        hw::clr(DAC_PATH, 0xff);
        // or the speaker lets the phone's own noise through
        fld(false, B + 0x20, HEADPHONES);
        s.audible = false;
    }
}

pub fn audible() -> bool {
    sound().audible
}

#[cfg(feature = "ram-trial")]
pub fn seen() -> [i32; 8] {
    let [a, b, c, d, e, f, g] = sound().seen;
    [a, b, c, d, e, f, g, (hw::adi_read(B) << 16 | hw::adi_read(B + 0x20) & 0xffff) as i32]
}

pub fn close() {
    record::stop();
    play(0);
    let s = sound();
    s.refused = false;
    if !s.open {
        return;
    }
    fld(false, B + 0x20, ANALOG_OUT);
    hw::wr(SWITCHES, 0);
    hw::clr(AUDIO_CTL, ADC_ON);
    hw::clr(INPUT, 3);
    hw::clr(DAC_PATH, 0xff);
    for reg in SIDE_GAIN {
        hw::wr(reg, 0x183);
    }
    apply_tune_dac();
    s.open = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_self_test_accepts_only_a_clear_result() {
        assert_eq!(direction([0, 1024, 512, 2048]), Some(1));
        assert_eq!(direction([1, 1024, 2047, 513]), Some(-1));
        assert_eq!(direction([32692; 4]), None); // nothing recorded, old data
        assert_eq!(direction([0; 4]), None); // nothing arrives
        assert_eq!(direction([0, 1024, 1024, 1024]), None); // no gain
        assert_eq!((nearest_rate(46_900), nearest_rate(33_000), nearest_rate(0), nearest_rate(70_000)), (48_000, 32_000, 0, 0));
        assert!(quiet_enough(16384, 260) && !quiet_enough(16384, 16384) && !quiet_enough(0, 0) && !quiet_enough(1024, 600));
    }

    #[test]
    fn volume_never_goes_above_unity() {
        assert_eq!((cut_for(0), cut_for(1), cut_for(sc_abi::RADIO_VOLUME_MAX), cut_for(255)), (FIRST, FIRST, 0, 0));
        assert!((1..sc_abi::RADIO_VOLUME_MAX).all(|l| (2..=3).contains(&(cut_for(l) - cut_for(l + 1)))));
    }
}
