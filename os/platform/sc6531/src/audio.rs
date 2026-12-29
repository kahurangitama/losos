//! Speaker output: 16-bit PCM -> DMA -> VBC FIFOs -> AUD -> analog-die DAC -> internal power amplifier. No DSP involved.
//!
//! The bring-up is the sequence proven on the E281 (see docs/_reference/AUDIO.md). The DAC consumes 96000
//! samples/s (measured), so app audio is resampled to that.
//!
//! The DMA channels only do linear blocks and no interrupt is wired, so the queue is two buffers: every write builds
//! the other buffer from the unplayed rest plus the new samples and moves both channels over to it. A silent tail
//! follows the data, so running dry plays silence.
#![allow(static_mut_refs)]
use crate::hw;

pub mod fm;
pub mod mic;
pub mod voice;
#[cfg(any(feature = "usb-debug", feature = "start-check"))]
pub mod bench;

const VBC: u32 = 0x8200_3000;
const AUD: u32 = 0x8a00_2000;
const MODULE_EN0: u32 = 0x8200_1408;
const ARM_CLK_EN0: u32 = 0x8200_140c;
const APB_EN_SET: usize = 0x8b00_10a8;
const AHB_EN_SET: usize = 0x2050_1080;
/// VBC/AUD ownership and enables.
const AUDIO_CTL: usize = 0x8b00_01c4;

/// vendor 0x33cf2: pulse the AUD soft reset together with the audio-interface soft reset on the analog die.
fn stock_aud_reset() {
    const SOFT_RST0: u32 = 0x8200_1414;
    hw::wr(0x8b00_1068, 1 << 21);
    hw::adi_write_or(SOFT_RST0, 1 << 6);
    hw::delay_ms(2);
    hw::wr(0x8b00_2068, 1 << 21);
    hw::adi_write_clr(SOFT_RST0, 1 << 6);
    hw::delay_ms(5);
}

/// vendor 0x8cfc2: VBC clock source, clock enable, VBC on.
fn stock_vbc_on() {
    let (src, div) = (0x8d20_00b8, 0x8d20_00bc);
    hw::wr(src, (hw::rd(src) & !3) | 2);
    hw::wr(div, (hw::rd(div) & !7) | 2);
    hw::set(0x8b00_02d8, 1 << 18);
    hw::set(AUDIO_CTL, 4);
    hw::delay_ms(2);
}

/// Which speaker amplifier the board has, chosen like stock does at boot (vendor 0x486f6): an ADC reading above
/// `PA_THRESHOLD` means B ("state 4", vendor 0x48f2e), otherwise A ("state 3", vendor 0x4845c). Until this was added
/// B was hard-coded (the only one that clicked in the first tests). Read once; B if the converter does not answer.
fn pa_is_b() -> bool {
    static mut CHOICE: Option<bool> = None;
    // SAFETY: single-threaded.
    unsafe {
        match T_PA {
            1 => return false,
            2 => return !crate::phone().is_some_and(|p| p.has(sc_hal::phone::Part::AmplifierA)),
            _ => {}
        }
        if let Some(c) = core::ptr::addr_of!(CHOICE).read() {
            return c;
        }
        let b = crate::power::speaker_select_reading().map_or(true, |v| v > crate::power::PA_THRESHOLD);
        core::ptr::addr_of_mut!(CHOICE).write(Some(b));
        b
    }
}

/// The loudspeaker amplifier may be switched on (a setting; off = headset only, for a broken speaker).
static mut SPEAKER_OK: bool = true;

pub fn set_speaker_allowed(on: bool) {
    // SAFETY: single-threaded.
    unsafe {
        if SPEAKER_OK == on {
            return;
        }
        SPEAKER_OK = on;
        if WAY != Way::Off {
            set_way(best_way());
        }
    }
}

pub fn speaker_allowed() -> bool {
    // SAFETY: single-threaded.
    unsafe { SPEAKER_OK }
}

/// Loudspeaker mixer bits of `B+0x20` (stock's full speaker state `0x1ba4` minus the headphone and third mixers).
const SPEAKER_MIX: u32 = 1 << 5 | 1 << 11 | 1 << 12;

/// Everything that lets the DAC reach the loudspeaker, for both amplifier variants: their enables and the speaker mixer.
/// The headphone mixer stays, so a headset still plays. Also needed when something else (stock's boot code) left the
/// amplifier on.
fn speaker_cut() {
    fld(false, B + 0x20, 1 | 2 | SPEAKER_MIX);
    fld(false, B, 0x580);
}

/// What the phone's own sound comes out of, whoever makes it: programs, the radio, the ringer. Calls have theirs (`voice`).
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Off,
    /// Only while the loudspeaker is switched off in the settings.
    Ear,
    /// Plugged in; the loudspeaker is silent then.
    Headset,
    Speaker,
}
static mut WAY: Way = Way::Off;
/// When was looked for a headset.
static mut WAY_AT: u32 = 0;
const WAY_MS: u32 = 500;

fn best_way() -> Way {
    if crate::allowed(sc_hal::phone::Part::Jack) && voice::plugged(crate::power::jack_raw()) {
        Way::Headset
    } else if speaker_allowed() {
        Way::Speaker
    } else {
        Way::Ear
    }
}

fn set_way(to: Way) {
    // SAFETY: single-threaded.
    let way = unsafe { &mut *(&raw mut WAY) };
    if *way == to {
        return;
    }
    match core::mem::replace(way, to) {
        Way::Off => {}
        Way::Ear => fld(false, B + 0x20, voice::EAR),
        Way::Headset => fld(false, B + 0x20, voice::HEADSET),
        Way::Speaker => {
            speaker(false);
            speaker_cut();
        }
    }
    match to {
        Way::Off => {}
        Way::Ear => fld(true, B + 0x20, voice::EAR),
        Way::Headset => fld(true, B + 0x20, voice::HEADSET),
        Way::Speaker => {
            fld(true, B + 0x20, SPEAKER_MIX);
            speaker(true);
        }
    }
    // SAFETY: as above
    unsafe { WAY_AT = hw::millis() }
}

/// The outputs were all taken away by somebody who set the codec up anew.
fn no_way() {
    // SAFETY: as above
    unsafe { WAY = Way::Off }
}

/// While something is heard: a headset may have come or gone. Often called.
fn follow_way() {
    // SAFETY: as above
    if unsafe { WAY != Way::Off && hw::millis().wrapping_sub(WAY_AT) >= WAY_MS } {
        // SAFETY: as above
        unsafe { WAY_AT = hw::millis() }
        set_way(best_way());
    }
}

fn speaker(on: bool) {
    // SAFETY: single-threaded.
    if on && unsafe { !SPEAKER_OK } {
        speaker_cut();
        return;
    }
    let b_mode = pa_is_b();
    if on {
        fld(b_mode, B + 0x28, 1 << 11);
        fld(false, B + 0x28, 1 << 10);
        fld(!b_mode, B + 0x28, 1 << 6);
        fld(true, B + 0x14, 1 << 10); // vendor 0x48e96
        fld(false, B + 0x14, 1 << 10);
    }
    if b_mode {
        fld(on, B + 0x20, 1);
    } else {
        fld(on, B, 0x580);
        fld(on, B + 0x20, 2);
    }
}

// ---- Replica of the stock analog-codec bring-up (vendor ps.bin 0x4852c init, 0x485ee power-up) ----
// B = Aud_ana base. fld(set, reg, mask) is the vendor helper at 0x48288 (read-modify-write over ADI).
const B: u32 = 0x8200_1380;
/// Vendor default table for B+0x00..B+0x44 (ps.bin 0x9aff4).
const ANA_DEFAULT: [u16; 18] = [
    0xbb80, 0x840c, 0x1200, 0xe060, 0x3d8d, 0x2400, 0x0012, 0x0000, 0x0000, 0x1444, 0x0040, 0x0023, 0x0000,
    0xffff, 0x0000, 0x2cd8, 0x7e6c, 0x3820,
];

fn fld(set: bool, reg: u32, mask: u32) {
    let v = hw::adi_read(reg);
    hw::adi_write(reg, if set { v | mask } else { v & !mask });
}

/// Poll `reg & mask == mask` for up to `ms` milliseconds.
fn wait_bits(reg: u32, mask: u32, ms: u32) -> bool {
    let t = hw::millis();
    while hw::millis().wrapping_sub(t) < ms {
        if hw::adi_read(reg) & mask == mask {
            return true;
        }
        hw::delay_ms(5);
    }
    false
}

/// The amplifier enables of `B` ("state 3").
const AMP_A: u32 = 0x580;

/// vendor 0x4852c. Returns true if the clock-ready bits (B+0x54 bits 12 and 10) came up.
/// The vendor's defaults switch the loudspeaker amplifier on during the calibration (it crackles); not if `quiet`.
fn stock_init(quiet: bool) -> bool {
    if hw::adi_read(B + 0x54) & 0x1400 == 0x1400 {
        return true; // already up (the vendor routine returns early)
    }
    fld(false, B + 0x2c, 0x10);
    fld(true, B + 0x2c, 0x01);
    fld(false, B + 0x3c, 0x01);
    let mut saved = [0u16; 18];
    for (i, s) in saved.iter_mut().enumerate() {
        *s = hw::adi_read(B + 4 * i as u32) as u16;
    }
    for (i, v) in ANA_DEFAULT.iter().enumerate() {
        let off = if quiet && i == 0 { AMP_A } else { 0 };
        hw::adi_write(B + 4 * i as u32, *v as u32 & !off);
    }
    hw::adi_write(B + 0x50, 0);
    fld(true, B + 0x1c, 0x04);
    hw::delay_ms(10);
    hw::adi_write(B + 0x54, 0x6006);
    hw::adi_write(B + 0x54, 0xe006);
    hw::delay_ms(10);
    let ok = wait_bits(B + 0x54, 0x1400, 1000);
    for (i, v) in saved.iter().enumerate() {
        hw::adi_write(B + 4 * i as u32, *v as u32);
    }
    ok
}

/// vendor 0x485ee (only when the clocks are ready). Returns true if bits 4 and 3 of B+0x54 came up.
fn stock_power_up() -> bool {
    if hw::adi_read(B + 0x54) & 0x1400 != 0x1400 {
        return false;
    }
    if hw::adi_read(B + 0x54) >> 3 & 3 == 3 {
        return true;
    }
    let was_on = hw::adi_read(B + 0x14) & 0x800 != 0;
    if !was_on {
        fld(false, B, 0x2000);
        fld(false, B, 0x1000);
        fld(false, B, 0x0800);
    }
    fld(false, B + 0x54, 0x200);
    fld(true, B + 0x54, 0x100);
    fld(true, B + 0x54, 0x20);
    hw::delay_ms(10);
    fld(true, B + 0x54, 0x80);
    hw::delay_ms(100);
    fld(true, B + 0x54, 0x200);
    let ok = wait_bits(B + 0x54, 0x18, 1000);
    if !was_on {
        fld(true, B, 0x2000);
        fld(true, B, 0x1000);
        fld(true, B, 0x0800);
    }
    ok
}

fn rmw(reg: u32, keep: u32, or: u32) {
    let v = hw::adi_read(reg);
    hw::adi_write(reg, (v & keep) | or);
}

/// vendor 0x487d0 (open, "on" path): AUD_EN, power/clock bits, 0x48360, init, then the last enables.
/// (The vendor also calls 0x484fe, which writes a register in another block; not replicated.)
fn stock_open(quiet: bool) -> bool {
    fld(true, MODULE_EN0, 0x10);
    fld(true, B, 0x8000); // 0x4832e
    fld(true, B, 0x2000); // 0x48e5a(0)
    fld(true, B, 0x0200);
    fld(true, B + 0x10, 0x2000 | 0x1000 | 0x0800); // 0x48360(1)
    rmw(B + 0x10, !0xf, 0xd);
    let ok = stock_init(quiet);
    fld(true, B + 0x2c, 0x20); // 0x487be(1)
    fld(true, B, 0x1000); // 0x485e4(1)
    fld(true, B, 0x0800); // 0x48e74(1)
    ok
}

/// vendor 0x48962: analog output routing in B+0x3c / B+0x40 / B+0x44.
fn route_config() {
    rmw(B + 0x40, 0x9fff, 0x6000);
    rmw(B + 0x40, 0xe7ff, 0x1800);
    rmw(B + 0x3c, 0x8fff, 0x2000);
    rmw(B + 0x3c, 0xf3ff, 0x0c00);
    rmw(B + 0x40, 0xf9ff, 0x0600);
    rmw(B + 0x3c, 0xfcff, 0);
    rmw(B + 0x40, 0xfe7f, 0);
    rmw(B + 0x3c, !0xe0, 0xc0);
    rmw(B + 0x40, !0x70, 0x60);
    rmw(B + 0x3c, !0x18, 0x18);
    rmw(B + 0x40, !0x0c, 0x0c);
    rmw(B + 0x3c, !0x06, 0);
    rmw(B + 0x40, !0x03, 0);
    rmw(B + 0x44, 0x1fff, 0x2000);
    rmw(B + 0x44, 0xe3ff, 0x1800);
    rmw(B + 0x44, 0xfcff, 0);
    rmw(B + 0x44, !0xc0, 0);
}

/// vendor 0x48af4 ("on" path): route, power-up, then the B+0x1c enable dance. Returns the power-up result.
fn stock_play() -> bool {
    route_config();
    let ok = stock_power_up();
    fld(true, B + 0x1c, 0x04); // 0x48eda(1)
    fld(false, B + 0x1c, 0x10);
    fld(false, B + 0x1c, 0x08);
    rmw(B + 0x1c, !0x200, 0x400); // 0x483fa(1)
    rmw(B + 0x1c, !0x80, 0x100); // 0x4842c(1)
    fld(true, B + 0x1c, 0x10);
    fld(true, B + 0x1c, 0x08);
    hw::delay_ms(10);
    rmw(B + 0x1c, !0x400, 0x200); // 0x483fa(0)
    rmw(B + 0x1c, !0x100, 0x80); // 0x4842c(0)
    ok
}

fn aud_wr(off: u32, v: u32) {
    hw::wr((AUD + off) as usize, v);
}

/// DAC path from reset to "playing whatever the VBC is fed", amplifier still off. If `quiet`, no mixer is connected either.
fn codec_on(quiet: bool) {
    stock_aud_reset();
    stock_vbc_on();
    stock_open(quiet);
    stock_play();
    fld(true, B + 0x10, 0x0180);
    fld(true, B + 0x1c, 0x3823);
    if !quiet {
        fld(true, B + 0x20, 0x1ba4);
    }
    fld(true, 0x8200_12b8, 0x1f);
    fld(true, 0x8200_12b0, 0x14);
    apply_tune_analog();
    aud_wr(0x10, 0x100);
    aud_wr(0x14, 8);
    aud_wr(0x38, 0x9999);
    aud_wr(0x3c, 1);
    aud_wr(0x00, 5);
    aud_wr(0x0c, (hw::rd((AUD + 0x0c) as usize) & !0xf) | 3);
    hw::set(AUDIO_CTL, 0x160);
    apply_tune_dac();
}

/// Which of the 32 DMA channels are "full" channels (datasheet 5.7: only those have wrap mode and link lists, which a gapless
/// ring buffer needs). A full channel keeps the link-list enable bit (CFG bit 4); on a standard channel it reads 0. Only idle
/// channels are touched, and the bit is put back, so nothing is started. Bit `n - 1` = channel `n`.
pub fn probe_dma_full() -> u32 {
    const LLIST_EN: u32 = 1 << 4;
    let mut found = 0;
    for n in 1..=32usize {
        let cfg = 0x2010_1000 + (n - 1) * 0x40 + CFG;
        let before = hw::rd(cfg);
        if before & 1 != 0 {
            continue; // enabled: somebody is using it
        }
        hw::wr(cfg, before | LLIST_EN);
        if hw::rd(cfg) & LLIST_EN != 0 {
            found |= 1 << (n - 1);
        }
        hw::wr(cfg, before);
    }
    found
}

// ---- Live tuning of the output chain (Settings > Audio test). The defaults are what the driver always used. ----

/// Amplifier choice: 0 = like stock (ADC), 1 = A, 2 = B. B by default: the ADC reading was 2650 on one boot and 4095 on another, so the stock rule flipped the amplifier between boots.
static mut T_PA: u8 = 2;
/// Analog gain fields (see docs/_reference/AUDIO.md): left/right nibbles, the muted-with-15 nibble, 2-bit, 3-bit.
/// The first is the earpiece's and the headphones', the third the loudspeaker's: 0, +2.7, +4.2, +7 dB (measured from outside). All of it, the
/// user's decision of 2026-12-27: the level of the mixer holds it down.
static mut T_GAIN: [u8; 4] = [4, 4, 3, 4];
/// `DAHPCTL` choice: 0 = 24-bit, filter bypassed (driver default), 1 = stock's 0xd7f (6-band IIR and ALC on), 2 = 16-bit.
static mut T_OUT: u8 = 0;
/// 0..=2 = software shift 10, 9, 8; 3 = shift 8 and +6 dB in the VBC.
static mut T_DIGITAL: u8 = 0;
/// How much the driver collects before it restarts the DMA: 0 = every write (what it did at first), 1..=3 = 32, 64, 100 ms.
static mut T_COAL: u8 = 2;
/// DMA channel priority of the two audio channels, 0 (lowest, the old value) to 3 (highest).
static mut T_PRIO: u8 = 0;

const COAL_MS: [u32; 4] = [0, 32, 64, 100];
const COAL_NAMES: [&str; 4] = ["Collect off", "Collect 32 ms", "Collect 64 ms", "Collect 100 ms"];

/// Keypad scan clock divider for the four values of the "Keypad scan" knob (the driver uses 1). The scanner runs all the time
/// (sleep is off) and the buzz in the video has a 54.8 Hz comb; if that is the scan, the comb moves with this divider.
const KPD_CLKDIV: usize = 0x8700_0028;
const KPD_DIV: [u32; 4] = [1, 0, 7, 31];
static mut T_KPD: u8 = 0;

const T_COUNT: usize = 8;
const T_INFO: [(&str, u8); T_COUNT] = [
    ("PA amp", 2),
    ("Gain L/R", 15),
    ("Gain H", 15),
    ("DAC mode", 2),
    ("Digital", 3),
    ("Collect", 3),
    ("DMA prio", 3),
    ("Keypad scan", 3),
];

pub fn tune_count() -> usize {
    T_COUNT
}

pub fn tune_info(i: usize) -> Option<(&'static str, u8, u8)> {
    let (mut name, max) = *T_INFO.get(i)?;
    // SAFETY: single-threaded.
    let v = unsafe {
        match i {
            0 => T_PA,
            1 | 2 => T_GAIN[i - 1],
            3 => T_OUT,
            4 => T_DIGITAL,
            5 => T_COAL,
            6 => T_PRIO,
            _ => T_KPD,
        }
    };
    if i == 5 {
        name = COAL_NAMES[v as usize & 3];
    }
    Some((name, max, v))
}

fn apply_tune_dac() {
    // SAFETY: single-threaded.
    let (out, digital) = unsafe { (T_OUT, T_DIGITAL) };
    hw::wr((VBC + 0x44) as usize, if digital == 3 { 0xa0a0 } else { 0x1818 }); // 0xa0a0 = both channels +6 dB
    hw::wr((VBC + 0x48) as usize, [0x017f, 0x0d7f, 0x007f][out.min(2) as usize]);
}

fn apply_tune_analog() {
    // SAFETY: single-threaded.
    let g = unsafe { T_GAIN };
    let (lr, h, two, three) = (g[0] as u32, g[1] as u32, g[2] as u32, g[3] as u32);
    rmw(B + 0x24, 0xc000, two << 12 | h << 8 | lr << 4 | lr);
    rmw(B + 0x18, !0x1ff, three << 6 | 0x12);
}

pub fn tune_set(i: usize, v: u8) {
    let Some((_, max, _)) = tune_info(i) else { return };
    let v = v.min(max);
    // SAFETY: single-threaded.
    unsafe {
        match i {
            0 => {
                let was_on = S.rate != 0;
                if was_on {
                    speaker(false);
                }
                T_PA = v;
                if was_on {
                    speaker(true);
                }
            }
            1 | 2 => {
                T_GAIN[i - 1] = v;
                apply_tune_analog();
            }
            3 => {
                T_OUT = v;
                apply_tune_dac();
            }
            4 => {
                T_DIGITAL = v;
                apply_tune_dac();
            }
            5 => {
                T_COAL = v;
                if S.rate != 0 {
                    // what was collected under the old setting is played now
                    flush(&mut S);
                }
            }
            6 => T_PRIO = v,
            _ => {
                T_KPD = v;
                hw::wr(KPD_CLKDIV, KPD_DIV[v as usize & 3]);
            }
        }
    }
}

/// Once per boot: clocks, and the analog-die setup the stock firmware does while booting. Without the latter (most
/// likely the 26 MHz oscillator's supply, 0x3c at reset and 0x4b in stock) the DAC is silent.
fn power_on(quiet: bool) {
    hw::wr(APB_EN_SET, 1 << 28);
    hw::adi_write_or(MODULE_EN0, 1 << 4);
    hw::adi_write_or(ARM_CLK_EN0, 1 << 7 | 1 << 1 | 1);
    hw::set(AUDIO_CTL, 0x600);
    stock_aud_reset();
    hw::wr(APB_EN_SET, 0xd7eb_cfde);
    hw::wr(AHB_EN_SET, 0x0009_d3d7);
    hw::adi_write_or(MODULE_EN0, 0xbf);
    hw::adi_write_or(ARM_CLK_EN0, 0x65);
    stock_vbc_on();
    let probe = || {
        hw::set(AUDIO_CTL, 0x160);
        hw::wr((VBC + 0x10) as usize, 159 << 8);
        hw::rd((VBC + 0x10) as usize) & 0xffff == 0x9f00
    };
    if !probe() {
        // vendor 0x8d004: VBC soft reset
        hw::wr(0x8b00_1068, 1 << 18);
        hw::delay_ms(2);
        hw::wr(0x8b00_2068, 1 << 18);
        hw::delay_ms(5);
    }
    codec_on(quiet);
    hw::adi_write_or(MODULE_EN0, 0xbf);
    hw::adi_write_or(ARM_CLK_EN0, 0xe7);
    hw::adi_write_or(0x8200_1410, 0xe);
    for (reg, v) in [(0x8200_1534, 0x132), (0x8200_151c, 0x20), (0x8200_14c4, 0x4000)] {
        hw::adi_write(reg, v);
    }
    const LDO_DCXO_V: u32 = 0x8200_1478;
    let mut v = hw::adi_read(LDO_DCXO_V) & 0xff;
    while v != 0x4b {
        v = if v < 0x4b { v + 1 } else { v - 1 };
        hw::adi_write(LDO_DCXO_V, v);
        hw::delay_ms(2);
    }
}

// ---------------------------------------------------------------- queue

const DAC_RATE: u32 = 96_000;
/// Most samples (at DAC_RATE) waiting to be played: 150 ms.
const QUEUE: usize = 14_400;
/// Silence put in front of the first samples, and again after running dry, so that uneven frame times don't starve
/// the DAC: 50 ms.
const CUSHION: usize = 4_800;
/// Silence kept after the data.
const TAIL: usize = 320;
/// Samples per DMA fragment; block lengths are kept a multiple of it.
const FRAGMENT: usize = 160;
const BUF: usize = QUEUE + TAIL + 4 * FRAGMENT;

/// (channel registers, FIFO it feeds, request-map register, channel id). Both DAC channels get the same samples.
const DMA: [(usize, u32, usize, u32); 2] = [(0x2010_10c0, VBC, 0x2010_2028, 4), (0x2010_1080, VBC + 4, 0x2010_202c, 3)];
/// Bit 0 asks for a pause, bit 16 says that the fragment is over and the channel stands (datasheet 5.7.4.2.10).
const PAUSE: usize = 0x00;
const CFG: usize = 0x08;
const INT: usize = 0x0c;
const SRC: usize = 0x10;
const DST: usize = 0x14;
const FRAG: usize = 0x18;
const BLK: usize = 0x1c;
const BLOCK_DONE: u32 = 1 << 9;

#[repr(C, align(32))]
struct Buffers([[i16; BUF]; 2]);
static mut BUFS: Buffers = Buffers([[0; BUF]; 2]);

/// Part of a DMA buffer, for Bluetooth sound while the DAC is closed.
pub fn spare<const N: usize>() -> &'static mut [i16; N] {
    const { assert!(N <= BUF) };
    // SAFETY: single-threaded, and the DMA is stopped.
    unsafe { &mut *core::ptr::addr_of_mut!(BUFS.0[0]).cast() }
}

struct State {
    powered: bool,
    /// 0 = closed
    rate: u32,
    volume: u8,
    /// buffer the DMA is reading
    cur: usize,
    /// samples of real data at the start of that buffer (the rest is silence)
    data: usize,
    running: bool,
    /// resampler: position between `prev` and the next input sample, 16.16
    phase: u32,
    prev: i32,
    /// input samples collected in `STAGE_BUF` and not yet given to the DMA, and when the first of them arrived
    staged: usize,
    staged_at: u32,
}

static mut S: State =
    State { powered: false, rate: 0, volume: 255, cur: 0, data: 0, running: false, phase: 0, prev: 0, staged: 0, staged_at: 0 };

/// Input samples collected before a push (the volume is applied when they are pushed).
const STAGE: usize = 2048;
static mut STAGE_BUF: [i16; STAGE] = [0; STAGE];
/// Push whatever is collected when less than this is left to play (at the DAC rate): 60 ms. Samples only move when the app calls, and one
/// that draws calls every 40 ms or so. With 15 ms the queue ran dry between two calls, with sound waiting in the stage.
const LOW: usize = 5_760;
#[cfg(feature = "usb-debug")]
pub mod meter {
    //! How well the queue is kept filled, for the console.
    use super::*;
    pub static mut LOW_NOW: usize = LOW;
    /// The longest time between two calls, the longest write, calls; ms.
    pub static mut SEEN: [u32; 3] = [0; 3];
    static mut LAST: u32 = 0;
    /// When the DMA was last aimed anew, and how much it was given (at the DAC rate).
    pub static mut PUSHED: (u32, usize) = (0, 0);
    /// The last time it ran dry: ms since that, what it was given, the channels' `INT` and `SRC` (from the start of the buffer).
    pub static mut AT_DRY: [u32; 7] = [0; 7];

    static mut STUCK: u32 = 0;
    pub fn stuck() {
        // SAFETY: single-threaded.
        unsafe { STUCK += 1 }
    }

    pub fn dry(s: &State, staged: usize) {
        // SAFETY: single-threaded.
        unsafe {
            let [a, b] = DMA.map(|d| (hw::rd(d.0 + INT), position(d.0, s.cur) as u32));
            AT_DRY = [hw::millis().wrapping_sub(PUSHED.0), PUSHED.1 as u32, a.0, b.0, a.1, b.1, staged as u32];
        }
    }

    pub fn call() {
        // SAFETY: single-threaded.
        unsafe {
            let now = hw::millis();
            if LAST != 0 {
                SEEN[0] = SEEN[0].max(now.wrapping_sub(LAST));
            }
            (LAST, SEEN[2]) = (now, SEEN[2] + 1);
        }
    }
    /// Since the last question: times it ran dry, `SEEN`, the rate. `low`: the new limit in ms, 0 = leave it.
    pub fn ask(low: usize) -> [u32; 12] {
        // SAFETY: single-threaded.
        unsafe {
            if low != 0 {
                LOW_NOW = low * DAC_RATE as usize / 1000;
            }
            LAST = 0;
            let [gap, write, calls] = core::mem::take(&mut *(&raw mut SEEN));
            let d = AT_DRY;
            [core::mem::take(&mut *(&raw mut DRY)), gap, write, calls, S.rate, d[0], d[1], d[2], d[3], d[4], d[5], core::mem::take(&mut *(&raw mut STUCK))]
        }
    }
}
#[cfg(feature = "usb-debug")]
fn low() -> usize {
    // SAFETY: single-threaded.
    unsafe { meter::LOW_NOW }
}
#[cfg(not(feature = "usb-debug"))]
fn low() -> usize {
    LOW
}

fn base(i: usize) -> usize {
    unsafe { BUFS.0[i].as_ptr() as usize }
}

/// How far into buffer `buf` a channel has read, in samples.
fn position(ch: usize, buf: usize) -> usize {
    (hw::rd(ch + SRC) as usize).saturating_sub(base(buf)) / 2
}

/// Stop both channels where they are. One that is switched off within a fragment sometimes does not start again: then it stood still, the
/// queue looked full for as long, and there was a gap (seen on the phone, 2026-12-27).
fn halt() {
    for (ch, ..) in DMA {
        hw::wr(ch + PAUSE, 1);
    }
    for (ch, ..) in DMA {
        // a fragment is over in a moment; one that waits for the DAC takes up to 1.7 ms
        let t = hw::millis();
        while hw::rd(ch + CFG) & 1 != 0 && hw::rd(ch + PAUSE) & 1 << 16 == 0 && hw::millis().wrapping_sub(t) < 4 {}
        hw::wr(ch + CFG, 0);
        hw::wr(ch + PAUSE, 0);
    }
}

/// Samples of real data not played yet.
fn unplayed(s: &State) -> usize {
    if !s.running || DMA.iter().all(|d| hw::rd(d.0 + INT) & BLOCK_DONE != 0) {
        return 0;
    }
    let [a, b] = DMA.map(|d| position(d.0, s.cur));
    // they go together; if one stands still all the same, the other tells how far it is
    let p = if a.abs_diff(b) > 4 * FRAGMENT {
        #[cfg(feature = "usb-debug")]
        meter::stuck();
        a.max(b)
    } else {
        a.min(b)
    };
    s.data.saturating_sub(p)
}

pub fn open(rate_hz: u32) -> bool {
    let s = unsafe { &mut S };
    if rate_hz == 0 || rate_hz > DAC_RATE || voice::active() {
        return false;
    }
    fm::close();
    close();
    if !s.powered {
        power_on(true);
        s.powered = true;
    }
    // nothing is connected while the codec starts, or it would be heard
    codec_on(true);
    speaker_cut();
    no_way();
    set_way(best_way());
    (s.rate, s.data, s.running, s.phase, s.prev) = (rate_hz, 0, false, 0, 0);
    (s.staged, s.staged_at) = (0, 0);
    // SAFETY: single-threaded.
    unsafe { DRY = 0 };
    true
}

/// A player has the DAC open, or the microphone is recording.
pub fn active() -> bool {
    unsafe { S.rate != 0 || fm::record::mic() }
}

pub fn close() {
    let s = unsafe { &mut S };
    if s.rate == 0 {
        return;
    }
    set_way(Way::Off);
    hw::wr((VBC + 0x18) as usize, 0);
    halt();
    for (ch, ..) in DMA {
        hw::wr(ch + INT, 0x1f00_0000);
    }
    (s.rate, s.data, s.running) = (0, 0, false);
    (s.staged, s.staged_at) = (0, 0);
}

pub fn set_volume(volume: u8) {
    unsafe { S.volume = volume }
}

/// Input samples that fit, given `left` unplayed output samples.
fn room(s: &State, left: usize) -> usize {
    let used = if left == 0 { CUSHION } else { left };
    // one input sample can produce ceil(DAC_RATE / rate) outputs
    (QUEUE.saturating_sub(used) as u32 * s.rate / DAC_RATE).saturating_sub(1) as usize
}

/// Collected input samples that make a push worth it (0 = push every write).
fn coalesce_min(s: &State) -> usize {
    // SAFETY: single-threaded.
    let ms = COAL_MS[unsafe { T_COAL } as usize & 3];
    ((s.rate * ms / 1000) as usize).min(STAGE)
}

/// Give the collected samples to the DMA if there are enough of them, if they have waited as long as they should, or if the
/// DMA is about to run dry.
fn maybe_push(s: &mut State, left: usize) {
    if s.staged == 0 {
        return;
    }
    let min = coalesce_min(s);
    // SAFETY: single-threaded.
    let waited = hw::millis().wrapping_sub(s.staged_at) >= COAL_MS[unsafe { T_COAL } as usize & 3];
    if min == 0 || s.staged >= min || waited || (s.running && left < low()) {
        flush(s);
    }
}

fn flush(s: &mut State) {
    if s.staged == 0 {
        return;
    }
    let left = unplayed(s);
    let n = s.staged;
    // SAFETY: single-threaded; `push` reads the stage and never touches it.
    let stage = unsafe { &STAGE_BUF[..n] };
    push(s, left, stage);
    s.staged = 0;
}

pub fn space() -> usize {
    let s = unsafe { &mut S };
    if s.rate == 0 {
        return 0;
    }
    follow_way();
    #[cfg(feature = "usb-debug")]
    meter::call();
    let left = unplayed(s);
    maybe_push(s, left);
    room(s, left).saturating_sub(s.staged).min(STAGE - s.staged)
}

pub fn write(pcm: &[i16]) -> usize {
    let s = unsafe { &mut S };
    if s.rate == 0 || pcm.is_empty() {
        return 0;
    }
    let left = unplayed(s);
    let take = pcm.len().min(room(s, left).saturating_sub(s.staged));
    if take == 0 {
        maybe_push(s, left);
        return 0;
    }
    if coalesce_min(s) == 0 && s.staged == 0 {
        push(s, left, &pcm[..take]);
        return take;
    }
    let take = take.min(STAGE - s.staged);
    if take == 0 {
        maybe_push(s, left);
        return 0;
    }
    if s.staged == 0 {
        s.staged_at = hw::millis();
    }
    // SAFETY: single-threaded.
    unsafe { STAGE_BUF[s.staged..s.staged + take].copy_from_slice(&pcm[..take]) };
    s.staged += take;
    maybe_push(s, left);
    take
}

/// Resample `data` into the other buffer behind the unplayed rest (`left` samples) and move the DMA over to it.
/// Times the DMA had played everything when more arrived (an audible gap), since `open`.
static mut DRY: u32 = 0;

pub fn dry() -> u32 {
    // SAFETY: single-threaded.
    unsafe { DRY }
}

fn push(s: &mut State, left: usize, data: &[i16]) {
    if s.running && left == 0 {
        // SAFETY: single-threaded.
        unsafe { DRY += 1 };
        #[cfg(feature = "usb-debug")]
        meter::dry(s, data.len());
    }
    let (old, new) = (s.cur, s.cur ^ 1);
    // Where the unplayed rest begins in the old buffer; it becomes the start of the new one.
    let from = s.data - left;
    let bufs = unsafe { &mut BUFS.0 };
    let mut n = if left == 0 {
        bufs[new][..CUSHION].fill(0);
        CUSHION
    } else {
        let (a, b) = bufs.split_at_mut(1);
        let (src, dst) = if old == 0 { (&a[0], &mut b[0]) } else { (&b[0], &mut a[0]) };
        dst[..left].copy_from_slice(&src[from..s.data]);
        left
    };
    let out = &mut bufs[new];
    let step = (s.rate << 16) / DAC_RATE;
    // full volume = a quarter of full scale: the VBC's bypassed gain stage multiplies by 4
    let gain = s.volume as i32;
    // SAFETY: single-threaded.
    let shift = 10 - unsafe { T_DIGITAL }.min(2) as i32;
    for &x in data {
        let x = x as i32 * gain >> shift;
        let d = x - s.prev;
        while s.phase < 0x1_0000 && n < QUEUE {
            out[n] = (s.prev + (d * (s.phase >> 2) as i32 >> 14)) as i16;
            n += 1;
            s.phase += step;
        }
        s.phase = s.phase.saturating_sub(0x1_0000);
        s.prev = x;
    }
    out[n..].fill(0);
    crate::cpu::clean_dcache(out.as_ptr() as *const u8, BUF * 2);

    // Move the channels over. They kept playing while we copied, so each continues at its own position.
    halt();
    for (ch, fifo, map, id) in DMA {
        let skip = if left == 0 { 0 } else { position(ch, old).saturating_sub(from).min(n) };
        let len = (n + TAIL - skip).div_ceil(FRAGMENT) * FRAGMENT;
        hw::wr(map, id);
        hw::wr(ch + CFG, 0x0003_0000);
        hw::wr(ch + SRC, (base(new) + skip * 2) as u32);
        hw::wr(ch + DST, fifo);
        hw::wr(ch + FRAG, 0x5030_0140);
        hw::wr(ch + BLK, len as u32 * 2);
        hw::wr(ch + INT, 0x1f00_0002);
        hw::wr(ch + CFG, 0x0002_0001 | (unsafe { T_PRIO } as u32) << 12);
    }
    if !s.running {
        hw::wr((VBC + 0x10) as usize, 0x9f9f);
        hw::wr((VBC + 0x18) as usize, 0x6000);
        hw::wr((VBC + 0x18) as usize, 0xe000);
    }
    (s.cur, s.data, s.running) = (new, n, true);
    #[cfg(feature = "usb-debug")]
    // SAFETY: single-threaded.
    unsafe {
        meter::PUSHED = (hw::millis(), n)
    };
}
