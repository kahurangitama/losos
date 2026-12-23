//! The microphone: analog die -> AUD -> VBC -> DMA ([`fm::record`](super::fm::record)). The sequence is stock's (`ps.bin` 0x77e08,
//! 0x48ce4, 0x46d00, 0x46d3a). The analog outputs stay off. It is not a 44.1 kHz source: the rate is a multiple of 4000 Hz.
use super::*;

/// Of `0x820012b0`: the codec's digital ADC sides (the DAC has bits 2 and 4).
const DIG_ADC: u32 = 1 << 3 | 1 << 5;
const DIG: u32 = 0x8200_12b0;

/// Switch the ADC on or off. `code`: the rate in units of 4000 Hz. The codec must be running.
pub(super) fn adc(on: bool, code: u32) {
    if on {
        hw::adi_write_or(ARM_CLK_EN0, 1 << 7 | 1 << 1);
        aud_wr(0x18, hw::rd((AUD + 0x18) as usize) & !0xf | code & 0xf);
    }
    fld(on, DIG, DIG_ADC);
    fld(on, B + 0x10, 1 << 10);
    fld(on, B + 0x14, 1 << 15);
    fld(on, B + 0x14, 1 << 14);
    fld(on, B + 0x14, 3 << 6);
    fld(on, B + 0x14, 1 << 11);
    fld(true, B + 0x14, 1 << 10);
    fld(false, B + 0x14, 1 << 10);
    let sides = hw::rd(AUD as usize) & !0xa;
    aud_wr(0, if on { sides | 0xa } else { sides });
}

const PATH: usize = (VBC + 0x80) as usize;
/// The codec's ADC data arrive on the second I2S channel.
const SECOND_CHANNEL: u32 = 1;
const PGA: u32 = B + 0x18;
/// Of `B+0x20`: the microphone's supply. The other bits are amplifier and mixers.
pub(super) const BIAS: u32 = 1 << 1;

struct Mic {
    /// The low-cut filter's shift, and its state in 1/256.
    cut: u32,
    low: i32,
    /// Samples to drop while the supply settles.
    settle: usize,
}
static mut MIC: Mic = Mic { cut: 5, low: 0, settle: 0 };

fn mic() -> &'static mut Mic {
    // SAFETY: single-threaded.
    unsafe { &mut *core::ptr::addr_of_mut!(MIC) }
}

/// The codec's code for a rate it can record at.
fn code(rate: u32) -> Option<u32> {
    matches!(rate, 8_000 | 12_000 | 16_000 | 24_000 | 32_000 | 48_000).then_some(rate / 4000)
}

/// Record at `rate` Hz until [`close`], or until something else uses the audio path. Stops any playback.
pub fn open(rate: u32, gain: u8) -> bool {
    let Some(code) = code(rate) else { return false };
    fm::record::stop();
    fm::record::start_mic(code);
    set_gain(gain);
    // low cut at 50 to 80 Hz: the room is loudest below that, and there is an offset
    *mic() = Mic { cut: if rate > 24_000 { 7 } else if rate > 12_000 { 5 } else { 4 }, low: 0, settle: rate as usize / 8 };
    true
}

/// 0 = quietest ..= 255 = loudest.
pub fn set_gain(gain: u8) {
    if fm::record::mic() {
        amplify(gain as u32 >> 5);
    }
}
/// The amplifier's step, 0..=7.
pub(super) fn amplify(step: u32) {
    let v = hw::adi_read(PGA);
    hw::adi_write(PGA, v & !(7 << 6) | step << 6);
}

/// Take the oldest samples; `None` if the recording is not running (any more). `pcm`: at least 512 samples.
pub fn read(pcm: &mut [i16]) -> Option<usize> {
    if !fm::record::mic() {
        return None;
    }
    let m = mic();
    let (mut n, max) = (0, pcm.len());
    fm::record::take(max, |new| {
        for &x in new {
            m.low += ((x as i32) << 8).wrapping_sub(m.low) >> m.cut;
            if m.settle > 0 {
                m.settle -= 1;
                continue;
            }
            pcm[n] = (x as i32 - (m.low >> 8)).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            n += 1;
        }
    });
    Some(n)
}

pub fn close() {
    if fm::record::mic() {
        fm::record::stop();
    }
}

pub(super) fn path(on: bool) {
    if on { hw::set(PATH, SECOND_CHANNEL) } else { hw::clr(PATH, SECOND_CHANNEL) }
    fld(on, B + 0x20, BIAS);
}
