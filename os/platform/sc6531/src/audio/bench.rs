//! A steady tone on the earpiece or the loudspeaker without a call, to measure from outside what the analog registers do to its loudness.
//! The codec is set up as for a call (`voice::begin`), but the ARM keeps the VBC, which repeats its two buffers for ever.
use super::*;

const SWITCHES: usize = (VBC + 0x18) as usize;
/// Samples; the tone is 1 kHz at 8000 Hz.
const SINE: [i32; 8] = [0, 724, 1024, 724, 0, -724, -1024, -724];
const LOUDEST: u32 = 12_000;
/// The loudspeaker's amplifiers and mixer in `B+0x20` stay off.
const NOT_OURS: u32 = 1 | SPEAKER_MIX & !(1 << 12);
/// On the loudspeaker: -18 dB of what the DAC can do, so that the most the analog gain adds stays about where music is at full volume.
const LOUDEST_ALOUD: u32 = 1000;
static mut ON: bool = false;
static mut ALOUD: bool = false;

fn fill(level: i32) {
    for half in [0, 1 << 9] {
        hw::wr(SWITCHES, 1 << 10 | half);
        for i in 0..160 {
            let x = SINE[i % 8] * level / 1024;
            hw::wr(VBC as usize + 4, x as u16 as u32);
            hw::wr(VBC as usize, x as u16 as u32);
        }
    }
    hw::wr(SWITCHES, 1 << 15);
}

/// How loud the tone is at the phone's own microphone: 16 looks of 40 ms, each correlated with the tone (its period fits the buffers, so
/// noise and hum fall away). The lengths added up, those of the added vectors, the largest sample.
fn hear() -> [u32; 3] {
    let (mut sum, mut i_all, mut q_all, mut peak) = (0, 0i64, 0i64, 0);
    for _ in 0..16 {
        hw::wr(SWITCHES, 1 << 15);
        hw::delay_ms(70);
        hw::wr(SWITCHES, 0);
        let (mut i, mut q) = (0i64, 0i64);
        for half in [0, 1 << 9] {
            hw::wr(SWITCHES, 1 << 10 | half);
            for n in 0..160 {
                let x = hw::rd(VBC as usize + 8) as u16 as i16 as i32;
                peak = peak.max(x.unsigned_abs());
                i += (x * SINE[n % 8]) as i64;
                q += (x * SINE[(n + 2) % 8]) as i64;
            }
        }
        i_all += i;
        q_all += q;
        sum += length(i, q);
    }
    hw::wr(SWITCHES, 1 << 15);
    [sum, length(i_all, q_all), peak]
}

/// Of a vector, 100 = an amplitude of one at the microphone in every one of its looks.
fn length(i: i64, q: i64) -> u32 {
    let (i, q) = ((i * 100 / (160 * 1024)).unsigned_abs(), (q * 100 / (160 * 1024)).unsigned_abs());
    (i * i + q * q).isqrt() as u32
}

/// `what << 24 | value`: 0 ends, 1 a tone this loud, 2 to 7 write `B+0x24`, `+0x20`, `+0x1c`, `+0x18`, `+0x00`, `+0x10`, 8 VBC `+0x44`,
/// 9 listens ([`hear`]), 10 the loudspeaker (1) or the earpiece (0), silent until the next tone. Returns those registers. None: a call or an app has the codec, or it is not allowed.
pub fn set(ask: u32) -> Option<[u32; 8]> {
    let (what, v) = (ask >> 24, ask & 0xffff);
    // SAFETY: only the main program is here.
    let (on, aloud) = unsafe { (&mut *(&raw mut ON), &mut *(&raw mut ALOUD)) };
    if voice::active() || unsafe { S.rate != 0 } {
        return None;
    }
    match what {
        0 if *on => {
            fill(0);
            if core::mem::take(aloud) {
                speaker(false);
                speaker_cut();
            }
            fld(false, B + 0x20, 1 << 2 | 1 << 7 | 1 << 12);
            hw::wr(SWITCHES, 0);
            *on = false;
            voice::end();
        }
        0 => {}
        1 if v <= if *aloud { LOUDEST_ALOUD } else { LOUDEST } => {
            if !*on {
                fm::record::stop();
                fm::close();
                close();
                voice::prepare();
                codec_on(true);
                speaker_cut();
                aud_wr(0x0c, hw::rd((AUD + 0x0c) as usize) & !0xf | 10);
                hw::wr((VBC + 0x10) as usize, 0x9f9f);
                hw::clr((VBC + 0x40) as usize, 0xff);
                mic::adc(true, 2);
                mic::path(true);
                mic::amplify(6);
                hw::clr((VBC + 0x3c) as usize, 3);
                hw::wr((VBC + 0x84) as usize, 0x1818);
                hw::set(AUDIO_CTL, 0x78);
                fill(0);
                fld(true, B + 0x20, 1 << 2 | 1 << 7 | 1 << 12);
                *on = true;
            }
            fill(v as i32);
        }
        2..=7 if *on => {
            let r = [0x24, 0x20, 0x1c, 0x18, 0x00, 0x10][what as usize - 2];
            if r == 0x20 && v & NOT_OURS != 0 || r == 0 && v & AMP_A != 0 {
                return None;
            }
            hw::adi_write(B + r, v);
        }
        9 if *on => {
            let [sum, all, peak] = hear();
            return Some([1, sum, all, peak, 0, 0, 0, 0]);
        }
        10 if *on => {
            fill(0);
            *aloud = v == 1;
            fld(!*aloud, B + 0x20, 1 << 2 | 1 << 7);
            if *aloud {
                fld(true, B + 0x20, SPEAKER_MIX);
                speaker(true);
            } else {
                speaker(false);
                speaker_cut();
                fld(true, B + 0x20, 1 << 12);
            }
        }
        8 if *on => hw::wr((VBC + 0x44) as usize, v),
        _ => return None,
    }
    let a = [0x24, 0x20, 0x1c, 0x18, 0x00, 0x10].map(|r| hw::adi_read(B + r));
    Some([*on as u32, a[0], a[1], a[2], a[3], a[4], a[5], hw::rd((VBC + 0x44) as usize)])
}
