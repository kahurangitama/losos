//! The sound of a phone call: the DSP works the voice codec itself, this only sets the analog side up for it and hands the VBC over:
//! `AUDIO_CTL` bit 8 stays set and bit 2 goes off (stock `ps.bin` 0x897cc, 0x89ae4; order: `user.bin` 0x081d56c4, `ps.bin` 0x4938c).
//! Loudness is the DSP's (`dsp::voice`).
//!
//! The main program works the codec, which has long waits, and the background job the DSP; two flags go between them.
use super::*;
use core::ptr::{read_volatile, write_volatile};

/// Codes of 8000 Hz: the DAC's (stock 0x46d58), the ADC's in units of 4000 Hz.
const DAC_8K: u32 = 10;
const ADC_8K: u32 = 2;
/// The DAC's own switch in `B+0x20` (stock 0x48876).
const DAC: u32 = 1 << 12;
/// The earpiece's mixer there: stock's mode "Handset" is output 2, mask 0x40 of the table at 0xa4c20, 0x78b3c, 0x488f0. Its drivers in
/// `B+0x1c` (bits 1, 2, 5) are on since `codec_on`. No amplifier of its own; `B+0x24` 11:8 only mutes it (15), its gain is [`EAR_GAIN`].
pub(super) const EAR: u32 = 1 << 2 | 1 << 7 | DAC;
/// The headphones' mixer, left and right: "Headset", output 4, mask 0x10, 0x7829c, 0x48bd0. Calls used it for the earpiece until 0.9.2.
pub(super) const HEADSET: u32 = 1 << 8 | 1 << 9 | DAC;
// three outputs, nothing in common but the DAC's switch
const _: () = assert!(EAR & HEADSET == DAC && EAR & SPEAKER_MIX == DAC && HEADSET & SPEAKER_MIX == DAC);
/// How often a call looks whether a headset is plugged in.
const JACK_MS: u32 = 500;
/// `B+0x24` bits 7:4 and 3:0, the gain of what goes to the earpiece: 0 is 19 dB louder than the 4 that everything else plays with
/// (measured from outside with a tone, docs/refs/GSM.all.md, E-154).
const EAR_GAIN: u32 = 0;
/// How much louder the earpiece gets the voice on top, in quarters (`sc_gsm::loud`): not at all.
const EAR_BOOST: u8 = sc_gsm::loud::PLAIN;
static mut BOOST: u8 = sc_gsm::loud::PLAIN;

/// For the job.
pub fn boost() -> u8 {
    // SAFETY: a byte, written by the main program only.
    unsafe { read_volatile(&raw const BOOST) }
}
/// The VBC's channels DA0, DA1, AD0, AD1 in `AUDIO_CTL`.
const CHANNELS: u32 = 0x78;
const ACCESS: u32 = 1 << 8;
/// On while the ARM works the VBC, off while the DSP does.
const ARM_WORKS: u32 = 1 << 2;
/// Of the microphone, 0-7: a recording may have left another one.
const GAIN: u32 = 5;
const SWITCHES: usize = (VBC + 0x18) as usize;
const VBC_RESET: (usize, u32) = (0x8b00_1068, 1 << 18);

static mut OPEN: bool = false;
/// Since when.
static mut SINCE: u32 = 0;
/// From the open codec to handing the VBC over, to tell which of them the reception suffers from (docs/GSM.md, E-096).
const PACE_MS: u32 = 1500;
/// It is set up: the DSP may begin.
static mut READY: bool = false;
/// The DSP plays the call.
static mut SPEAKS: bool = false;
static mut LOUD: bool = false;
/// What it is heard from.
static mut OUT: Out = Out::Off;
/// A headset is plugged in, and when that was looked at.
static mut PLUGGED: (bool, u32) = (false, 0);
/// The user wants the loudspeaker, and since when that is so.
static mut WANTED: (bool, u32) = (false, 0);
/// For the DSP to take the loudness of the loudspeaker before that is switched on.
const QUIET_MS: u32 = 300;

#[derive(Clone, Copy, PartialEq)]
enum Out {
    Off,
    Ear,
    Headset,
    Speaker,
}

/// The analog die's input 21 is the headset detector, in either of the two readings.
pub(super) fn plugged(jack: [u8; 4]) -> bool {
    (jack[1] | jack[3]) & 1 << 5 != 0
}

fn output(to: Out) {
    // SAFETY: only the main program is here.
    let out = unsafe { &mut *(&raw mut OUT) };
    if *out == to {
        return;
    }
    // SAFETY: as above; the job only reads it.
    unsafe { write_volatile(&raw mut BOOST, if to == Out::Ear { EAR_BOOST } else { sc_gsm::loud::PLAIN }) }
    if to == Out::Ear {
        // before the output is on
        rmw(B + 0x24, !0xff, EAR_GAIN * 0x11);
    }
    match core::mem::replace(out, to) {
        Out::Off => {}
        Out::Ear => {
            fld(false, B + 0x20, EAR);
            apply_tune_analog();
            mic::amplify(GAIN);
        }
        Out::Headset => fld(false, B + 0x20, HEADSET),
        Out::Speaker => {
            speaker(false);
            speaker_cut();
        }
    }
    match to {
        Out::Off => {}
        Out::Ear => fld(true, B + 0x20, EAR),
        Out::Headset => fld(true, B + 0x20, HEADSET),
        Out::Speaker => {
            fld(true, B + 0x20, SPEAKER_MIX);
            speaker(true);
        }
    }
}
/// Since when the call is heard, until it was looked at.
static mut LOOK: Option<u32> = None;
const LOOK_MS: u32 = 5000;
static mut SEEN: ([u16; 4], [[i16; 20]; 8]) = ([0; 4], [[0; 20]; 8]);

/// See `Net::sound` and `Net::heard`.
pub fn seen() -> ([u16; 4], [[i16; 20]; 8]) {
    // SAFETY: only the main program is here.
    unsafe { SEEN }
}

/// Look at the sound of a call once; the other side misses a quarter of a second.
fn look() {
    // SAFETY: only the main program is here.
    let seen = unsafe { &mut *(&raw mut SEEN) };
    seen.0 = crate::dsp::shared_sound();
    let (mic, ear) = seen.1.split_at_mut(4);
    played(mic);
    loop_back(true);
    hw::delay_ms(10);
    played(ear);
    loop_back(false);
}

/// The sound of the call that goes on, for the console: what it is heard from, its loudness 1-9, the largest swing from the microphone and
/// from the far side since the last look, the largest sample that lies ready for the DSP to play, `B+0x18`, `+0x1c`, `+0x20`, `+0x24`,
/// VBC `+0x40`, `+0x44`, `+0x48`. `ask`: 0x100 | gain sets the earpiece's analog gain first, only one step at a time and never the mute;
/// 0x400 | quarters sets the boost of the voice, 1 to 8 times;
/// 0x200 takes the largest samples that really go to the DAC as the last value, the other side misses a quarter of a second.
#[cfg(feature = "usb-debug")]
pub fn measure(ask: u32) -> Option<[u32; 13]> {
    // SAFETY: only the main program is here.
    if !ready() || unsafe { OUT == Out::Off } {
        return None;
    }
    if ask & 0x100 != 0 {
        let (want, is) = (ask & 0xf, hw::adi_read(B + 0x24) & 0xf);
        if want == 15 || want.abs_diff(is) > 1 {
            return None;
        }
        rmw(B + 0x24, !0xff, want * 0x11);
    }
    if ask & 0x400 != 0 {
        // SAFETY: as in `output`.
        unsafe { write_volatile(&raw mut BOOST, (ask as u8).clamp(4, 32)) }
    }
    let mut dac = 0;
    if ask & 0x200 != 0 {
        look();
        dac = seen().1[4..].iter().flatten().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    }
    let vbc = crate::irq::masked(|| {
        hw::set(AUDIO_CTL, ARM_WORKS);
        let v = [0x40, 0x44, 0x48].map(|r| hw::rd((VBC + r) as usize));
        hw::clr(AUDIO_CTL, ARM_WORKS);
        v
    });
    let [mic, far] = crate::dsp::service::swings();
    let a = [0x18, 0x1c, 0x20, 0x24].map(|r| hw::adi_read(B + r));
    // SAFETY: as above
    let out = unsafe { OUT as u32 };
    let ready = crate::dsp::shared_sound()[0] as u32;
    Some([out, crate::dsp::service::net().call.volume as u32, mic as u32, far as u32, ready, a[0], a[1], a[2], a[3], vbc[0], vbc[1], vbc[2], dac as u32])
}

/// The codec belongs to a call.
pub fn active() -> bool {
    unsafe { read_volatile(&raw const OPEN) }
}

pub fn ready() -> bool {
    unsafe { read_volatile(&raw const READY) }
}

/// From the job.
pub fn speaks(on: bool) {
    unsafe { write_volatile(&raw mut SPEAKS, on) }
}

/// Before the radio starts: the first power-up also moves the supply of the crystal.
pub fn prepare() {
    // SAFETY: single-threaded.
    unsafe {
        if !S.powered {
            power_on(true);
            S.powered = true;
            speaker_cut();
        }
    }
}

/// Called often by the main program while there is a network: open the codec for a call and close it after.
pub fn follow(call: bool, aloud: bool) {
    // SAFETY: only the main program is here.
    let (open, loud) = unsafe { (OPEN, &mut *(&raw mut LOUD)) };
    let speaks = call && unsafe { read_volatile(&raw const SPEAKS) };
    if call && !open {
        begin();
    } else if call && !ready() && hw::millis().wrapping_sub(unsafe { SINCE }) >= PACE_MS {
        hand_over();
    }
    if *loud != speaks {
        *loud = speaks;
        unsafe { LOOK = speaks.then(hw::millis) }
    }
    // SAFETY: as above
    let wanted = unsafe { &mut *(&raw mut WANTED) };
    if wanted.0 != aloud {
        *wanted = (aloud, hw::millis());
    }
    // SAFETY: as above
    let headset = unsafe { &mut *(&raw mut PLUGGED) };
    if speaks && (unsafe { OUT == Out::Off } || hw::millis().wrapping_sub(headset.1) >= JACK_MS) {
        *headset = (plugged(crate::power::jack_raw()), hw::millis());
    }
    output(match speaks {
        false => Out::Off,
        true if !aloud && headset.0 => Out::Headset,
        true if !aloud => Out::Ear,
        true if hw::millis().wrapping_sub(wanted.1) < QUIET_MS => Out::Off,
        true => Out::Speaker,
    });
    if unsafe { LOOK }.is_some_and(|t| hw::millis().wrapping_sub(t) >= LOOK_MS) {
        unsafe { LOOK = None }
        look();
    }
    if !call && open {
        end();
    }
}

/// For a try without a call: the earpiece stays off.
pub fn open() {
    if !active() {
        begin();
        hand_over();
    }
}

fn begin() {
    unsafe { write_volatile(&raw mut OPEN, true) }
    fm::record::stop();
    fm::close();
    close();
    prepare();
    codec_on(true);
    speaker_cut();
    aud_wr(0x0c, hw::rd((AUD + 0x0c) as usize) & !0xf | DAC_8K);
    mic::adc(true, ADC_8K);
    // only the second channel carries it: into both, whichever the DSP reads
    mic::path(true);
    mic::amplify(GAIN);
    unsafe { SINCE = hw::millis() }
}

/// The VBC becomes the DSP's.
fn hand_over() {
    hw::set(AUDIO_CTL, CHANNELS | ACCESS);
    silence();
    hw::wr((VBC + 0x10) as usize, 0x9f9f);
    hw::clr(SWITCHES, 0xf800);
    hw::clr(AUDIO_CTL, ARM_WORKS);
    unsafe { write_volatile(&raw mut READY, true) }
}

/// Zeros into both halves of the play buffers (stock 0x8cf5c).
fn silence() {
    const CPU: u32 = 1 << 10;
    const HALF: u32 = 1 << 9;
    hw::set(SWITCHES, CPU);
    for half in [HALF, 0] {
        hw::clr(SWITCHES, HALF);
        hw::set(SWITCHES, half);
        for _ in 0..160 {
            hw::wr(VBC as usize + 4, 0);
            hw::wr(VBC as usize, 0);
        }
    }
    hw::clr(SWITCHES, CPU);
}

/// What the VBC is set to, to see whether the DSP works it: switches, buffer sizes, DAC gain, ADC path. Not in a call: the ARM reads
/// zeros without its bit, so it takes the VBC for that moment.
pub fn vbc() -> [u16; 4] {
    hw::set(AUDIO_CTL, ARM_WORKS);
    let v = [0x18, 0x10, 0x44, 0x80].map(|r| hw::rd((VBC + r) as usize) as u16);
    hw::clr(AUDIO_CTL, ARM_WORKS);
    v
}

/// See `DspProbe::interface`. Disturbs the DSP: only for a try without a call.
pub fn interface() -> ([u16; 32], [u16; 5]) {
    const CPU: u32 = 1 << 10;
    const HALF: u32 = 1 << 9;
    let taken = |f: &mut dyn FnMut()| {
        hw::set(AUDIO_CTL, ARM_WORKS);
        f();
        hw::clr(AUDIO_CTL, ARM_WORKS);
    };
    let (mut regs, mut out) = ([0; 32], [0; 5]);
    // the sample counters of the ADC and the DAC run through a buffer half: how often in 100 ms
    taken(&mut || {
        let size = hw::rd(VBC as usize + 0x10);
        let (from, mut last) = (hw::millis(), [0; 3]);
        while hw::millis().wrapping_sub(from) < 100 {
            let (ad, da) = (hw::rd(VBC as usize + 0x1c) & 0xff, hw::rd(VBC as usize + 0x20) & 0xff);
            let now = [hw::rd(SWITCHES) & HALF, ad, da];
            out[0] += (now[0] != last[0]) as u16;
            out[1] += (now[1] < last[1]) as u16;
            out[2] += (now[2] < last[2]) as u16;
            last = now;
        }
        regs[31] = size as u16;
    });
    taken(&mut || {
        for (i, o) in regs[..31].iter_mut().enumerate() {
            *o = hw::rd(VBC as usize + 0x10 + 4 * i) as u16;
        }
        hw::set(SWITCHES, CPU);
        for side in 0..2 {
            for _ in 0..20 {
                out[3 + side] = out[3 + side].max((hw::rd(VBC as usize + 8 + 4 * side) as i16).unsigned_abs());
            }
        }
        hw::clr(SWITCHES, CPU);
    });
    (regs, out)
}

/// Loop what goes to the DAC back into the first ADC channel, see `DspProbe::played`.
pub fn loop_back(on: bool) {
    crate::irq::masked(|| {
        hw::set(AUDIO_CTL, ARM_WORKS);
        if on { hw::set(VBC as usize + 0x80, 1 << 4) } else { hw::clr(VBC as usize + 0x80, 1 << 4) }
        hw::clr(AUDIO_CTL, ARM_WORKS);
    })
}

/// See `DspProbe::played`: the finished half of the buffer, each time in the middle of the next one, when the DSP has long served it.
/// The VBC is the ARM's only for some microseconds.
pub fn played(out: &mut [[i16; 20]]) {
    for (n, look) in out.iter_mut().enumerate() {
        let from = hw::millis();
        let mut done = false;
        while !done && hw::millis().wrapping_sub(from) < 200 {
            crate::irq::masked(|| {
                hw::set(AUDIO_CTL, ARM_WORKS);
                if (9..14).contains(&(hw::rd(VBC as usize + 0x1c) & 0xff)) {
                    for s in look.iter_mut() {
                        *s = hw::rd(VBC as usize + 8) as i16;
                    }
                    done = true;
                }
                hw::clr(AUDIO_CTL, ARM_WORKS);
            });
            hw::delay_ms(3 + n as u32 % 2);
        }
        hw::delay_ms(20);
    }
}

pub(super) fn end() {
    unsafe { write_volatile(&raw mut READY, false) }
    hw::set(AUDIO_CTL, ACCESS | ARM_WORKS);
    hw::clr(SWITCHES, 0xf800);
    fld(false, B + 0x20, mic::BIAS);
    mic::adc(false, 0);
    hw::clr(AUDIO_CTL, 0x18);
    // nothing of what the DSP set stays
    let (at, bit) = VBC_RESET;
    hw::wr(at, bit);
    hw::delay_ms(2);
    hw::wr(at + 0x1000, bit);
    unsafe {
        S.powered = false;
        write_volatile(&raw mut OPEN, false);
    }
    // now, not in the middle of the next call
    prepare();
}
