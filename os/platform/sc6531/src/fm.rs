//! FM receiver (76..108 MHz, works without a headset): power, calibration, tuning and seeking. The sound path is in `audio::fm`.
//!
//! Every sequence and value was read from the stock firmware's driver (`ps.bin` 0x20bbc..0x22a10, static analysis); the comments
//! give the stock address. Tuning and seeking run in the receiver's own state machine: start one, then ask `status`.
use crate::hw::{clr, delay_ms, millis, rd, set, wr};
use sc_abi::RadioStatus;
#[cfg(feature = "bt-trial")]
use crate::audio::fm::record;

const FM: usize = 0x8800_2000;
const FM_CTRL: usize = FM;
const FM_EN: usize = FM + 0x04;
const CHAN: usize = FM + 0x0c;
/// What the state machine does next: 1 = seek, 2 = tune.
const STATE: usize = FM + 0x18;
const RFCTRL: usize = FM + 0x20;
const INT_EN: usize = FM + 0x30;
const INT_CLR: usize = FM + 0x34;
const INT_STS: usize = FM + 0x38;
const AGC_TBL_CLK: usize = FM + 0x10;
const AGC_TBL: usize = FM + 0x400;
const RSSI_STS: usize = FM + 0xb0;
const CHAN_FREQ: usize = FM + 0xb8;
const FREQ_OFFSET: usize = FM + 0xbc;
const INPWR_STS: usize = FM + 0xc0;
const CIC16: usize = FM + 0x120;
const IQ: usize = FM + 0x12c;
const CALI_CFG: usize = FM + 0x130;
const CALI_CTRL: usize = FM + 0x134;

const RUN: u32 = 1 << 31;
const CTRL_UP: u32 = 1 << 19;
const CTRL_FREEZE: u32 = 1 << 22;

const APB_EB0: usize = 0x8b00_00a8;
const APB_EB1: usize = 0x8b00_00ac;
const APB_RST: usize = 0x8b00_0068;
const APB_FM_CLK: u32 = 1 << 29;
/// Serial port of the radio front end.
const RF: usize = 0x8d00_0000;

const MIN_KHZ: u32 = 87_500;
const MAX_KHZ: u32 = 108_000;
const TUNE_MS: u32 = 1_000;
const SEEK_MS: u32 = 20_000;

/// Register table (stock 0x229cc), offset and value, in write order.
const TABLE: [(u16, u32); 47] = [
    (0x00, 0x2001011), (0x04, 0x112ee), (0x0c, 0x8017ed0), (0x10, 0), (0x14, 0x14), (0x18, 0), (0x1c, 0x155cc), (0x20, 0x6401a5e0),
    (0x24, 0x1f0023), (0x28, 0xdc7fff), (0x3c, 0x7fff), (0x40, 0xbb8), (0x44, 0x6f0800), (0x48, 0x1f050bb8), (0x4c, 0xf60c12),
    (0x50, 0x20607), (0x54, 0xf600d8), (0x58, 0xcd80000), (0x5c, 0x1a6), (0x9c, 0x19c0197), (0x60, 0xd040120), (0x64, 0xfe00ee),
    (0x68, 0xfdf70009), (0x6c, 0xfef80003), (0x70, 0x190), (0x74, 0x640064), (0x78, 0x200501ba), (0x7c, 2), (0x80, 5), (0x84, 0x70100),
    (0x88, 0x1a601a1), (0x8c, 0xb0a3356), (0x90, 0x1ad01a1), (0x94, 0x1a901a5), (0x98, 0x202), (0xa0, 0x11f400), (0x100, 0x84ecb20),
    (0x104, 0x6dc063c), (0x114, 0x100190), (0x120, 0x7be76c), (0x124, 0x2e35a0), (0x128, 0x3000540), (0x13c, 0x220020),
    (0x140, 0x290021), (0x144, 0xd000_002c), (0x160, 0x18), (0x08, 0x28),
];
const AGC_A: [u32; 13] = [1, 7, 13, 19, 25, 31, 37, 43, 49, 55, 61, 67, 73];
const AGC_B: [u32; 13] = [122, 120, 118, 102, 86, 70, 54, 38, 36, 20, 4, 2, 0];
const AGC_C: [u32; 14] = [136, 170, 176, 182, 188, 194, 200, 206, 212, 218, 224, 230, 236, 16];

#[derive(Clone, Copy)]
struct Calibration {
    /// DC offset words for the twelve front-end gain steps.
    dc: [u32; 12],
    /// I/Q correction for `IQ`.
    iq: u32,
}

struct State {
    cal: Option<Calibration>,
    open: bool,
    /// When the running tune or seek started, and how long it may take.
    busy: Option<(u32, u32)>,
    /// The last tune or seek ended without the receiver's failure flag.
    ok: bool,
    /// The last one was a seek.
    sought: bool,
    /// 0: silent.
    volume: u8,
}
static mut STATE_: State = State { cal: None, open: false, busy: None, ok: false, sought: false, volume: 0 };

fn state() -> &'static mut State {
    // SAFETY: single-threaded; never held across a call that takes it again.
    unsafe { &mut *core::ptr::addr_of_mut!(STATE_) }
}

/// The pause after each front-end access. Stock loops 1000 times; this is longer, to be safe with faster code.
fn pause() {
    for _ in 0..4000 {
        core::hint::spin_loop();
        // SAFETY: no effect; keeps the loop.
        unsafe { core::arch::asm!("", options(nomem, nostack, preserves_flags)) };
    }
}

fn rf_write(reg: u32, val: u32) {
    wr(RF, (reg & 0x7fff) << 16 | val & 0xffff);
    pause();
}
fn rf_read(reg: u32) -> u32 {
    wr(RF, 1 << 31 | (reg & 0x7fff) << 16);
    pause();
    let v = rd(RF) & 0xffff;
    pause();
    v
}
fn rf_change(reg: u32, off: u32, on: u32) {
    rf_write(reg, rf_read(reg) & !off | on);
}
/// Front-end mode: bits 15:12 of register 68.
fn rf_mode(m: u32) {
    rf_change(68, 0xf000, m << 12);
}

fn wait(addr: usize, bits: u32, ms: u32) -> bool {
    let t = millis();
    while rd(addr) & bits == 0 {
        if millis().wrapping_sub(t) > ms {
            return false;
        }
    }
    true
}

/// Front-end registers saved around a calibration.
struct Saved<const N: usize>([(u32, u32); N]);
impl<const N: usize> Saved<N> {
    fn new(regs: [u32; N]) -> Self {
        Saved(regs.map(|r| (r, rf_read(r))))
    }
    fn restore(self) {
        rf_mode(5);
        for (r, v) in self.0 {
            rf_write(r, v);
        }
    }
}

/// Clocks and the front end's fixed settings (stock 0x21504, 0x20e16, 0x20dc4; the clocks come first, as at stock's
/// boot, 0x2291a). Register 65 is for chip 0x000a0002. False if the front end does not answer.
fn power_on() -> bool {
    clr(0x2050_0040, 1 << 18);
    set(APB_EB0, 0x2000_0c00);
    set(APB_EB1, 0x0020_0200);
    set(0x8b00_02c8, 0x400);
    set(0x8b00_02e4, 0x20_0000);
    set(0x8b00_02c8, 4);
    set(APB_EB0, APB_FM_CLK);
    pause();
    set(APB_RST, 1 << 23);
    pause();
    clr(APB_RST, 1 << 23);
    pause();
    for (r, v) in [(65, 0x8020), (55, 0x5540), (56, 0x5800), (63, 0x7000), (64, 0x8000), (49, 0x1200), (46, 0)] {
        rf_write(r, v);
    }
    let answers = rf_read(55) == 0x5540 && rf_read(56) == 0x5800;
    rf_mode(5);
    answers
}

/// One measurement of the filter's time constant (stock 0x21aca).
fn rc_measure(reference: bool, code: u32) -> Option<i32> {
    wr(CALI_CFG, rd(CALI_CFG) & !0xff00 | if reference { 0x6400 } else { 0 });
    rf_change(30, 0xfc, (code & 0x3f) << 2);
    set(CALI_CFG, 0x11);
    rf_change(108, 0, 0x8000);
    set(CALI_CTRL, 1);
    pause();
    set(CALI_CTRL, 0x30);
    let done = wait(FM + 0xe0, 1 << 28, 50);
    let v = rd(FM + 0xd0) & 0xff;
    clr(CALI_CFG, 1);
    clr(CALI_CTRL, 0x10);
    clr(CALI_CTRL, 0x20);
    clr(CALI_CTRL, 1);
    rf_change(108, 0x8000, 0);
    done.then_some(v as i32)
}

/// Filter calibration (stock 0x21c84): leaves the code in front-end register 30.
fn rc_calibrate() -> bool {
    let saved = Saved::new([9, 108, 51, 50]);
    rf_change(9, 0, 0xe000);
    rf_change(108, 0, 0xa000);
    rf_change(50, 0, 0xc000);
    rf_change(51, 0, 0xc000);
    rf_mode(6);
    let search = || -> Option<()> {
        let mut code = 32u32;
        let target = rc_measure(true, code)? - 8;
        for i in 0..5 {
            match (rc_measure(false, code)? - target).signum() {
                1 => code += 1 << (4 - i),
                -1 => code -= 1 << (4 - i),
                _ => {}
            }
        }
        match (rc_measure(false, code)? - target).signum() {
            1 => code |= 1,
            -1 => code &= !1,
            _ => {}
        }
        rc_measure(false, code).map(|_| ())
    };
    let ok = search().is_some();
    saved.restore();
    ok
}

/// DC offset of one branch with `code` in register 16; 0 and 0xfff are the best values (12 bits, two's complement).
fn dc_measure(shift: u32, code: u32) -> Option<u32> {
    rf_change(16, 0x7f << shift, code << shift);
    set(CALI_CTRL, 1);
    set(CALI_CTRL, 1 << 8);
    let done = wait(FM + 0xe0, 1 << 24, 50);
    let v = rd(FM + 0xe0) >> if shift == 9 { 0 } else { 12 } & 0xfff;
    clr(CALI_CTRL, 1 << 8);
    clr(CALI_CTRL, 1);
    done.then_some(v)
}

/// Codes (bit 6 = sign) that cancel the DC offset of one branch at five gains (stock 0x21ef4 and 0x22182).
fn dc_search(shift: u32) -> Option<[u32; 5]> {
    let mut best = [0; 5];
    for (slot, gain) in best.iter_mut().zip([0, 4, 6, 8, 10]) {
        rf_change(16, 0x7f << shift, 0);
        rf_change(31, 0xf << 9, gain << 9);
        let start = dc_measure(shift, 0)?;
        let quality = |v: u32| v.abs_diff(0x800);
        let sign = if start > 0x800 { 64 } else { 0 };
        let (mut magnitude, mut kept) = (0u32, start);
        // the correction grows until the offset changes sign: binary search over six bits
        for bit in (0..6).rev() {
            let code = sign | magnitude | 1 << bit;
            let v = dc_measure(shift, code)?;
            if quality(v) >= quality(kept) {
                (*slot, kept) = (code, v);
            }
            if (v >= 0x800) == (start >= 0x800) {
                magnitude |= 1 << bit;
            }
        }
    }
    rf_change(16, 0x7f << 9, 0);
    Some(best)
}

/// DC offset calibration (stock 0x22490).
fn dc_calibrate() -> Option<[u32; 12]> {
    let saved = Saved::new([10, 9, 108, 51, 50, 32, 33, 34, 35, 41]);
    rf_change(9, 0, 0xe000);
    rf_change(10, 0, 0x6000);
    rf_change(108, 0, 0x6000);
    rf_change(50, 0, 0xc000);
    for (r, v) in [(32, 0x6e00), (33, 0xf000), (34, 0x24b5), (35, 0x9000)] {
        rf_write(r, v);
    }
    rf_change(41, 0, 0x8000);
    rf_change(51, 0x2000, 0xc000);
    rf_mode(7);
    let codes = dc_search(9).and_then(|i| Some((i, dc_search(2)?)));
    saved.restore();
    let (i, q) = codes?;
    Some([0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 4].map(|g: usize| i[g] << 7 | q[g]))
}

fn isqrt(v: i64) -> i64 {
    let (mut root, mut bit) = (0i64, 1i64 << 20);
    while bit != 0 {
        if (root | bit) * (root | bit) <= v {
            root |= bit;
        }
        bit >>= 1;
    }
    root
}

/// `IQ` value from the four correlations of the test signal and its image (stock 0x226b4; 13 fraction bits).
fn iq_correction(a: i64, b: i64, c: i64, d: i64) -> Option<u32> {
    const ONE: i64 = 1 << 13;
    let round = |v: i64| ((v + ONE / 2) >> 13).clamp(-0x8000, 0x7fff);
    let div = |n: i64, d: i64| (d != 0).then(|| n * ONE / d);
    let power = round((a + c) * (a + c) + (b - d) * (b - d));
    let gain = isqrt((ONE - div(4 * round(a * c - b * d), power)?).max(0) * ONE);
    let sine = div(2 * round(a * d + c * b), round(power * gain))?;
    let cosine = isqrt((ONE * ONE - sine * sine).max(0));
    let k1 = div(sine, cosine)?;
    let k2 = div(ONE, round(gain * cosine))?;
    // a real front end is off by a few percent; anything else is a failed measurement
    if k1.abs() > ONE / 4 || !(ONE * 3 / 4..=ONE * 5 / 4).contains(&k2) {
        return None;
    }
    Some((-k1 & 0x7fff) as u32 | ((k2 & 0x7fff) as u32) << 15)
}

/// No correction: gain one, no cross term.
const IQ_NEUTRAL: u32 = 0x2000 << 15;

/// Image rejection calibration (stock 0x2283e).
fn iq_calibrate() -> Option<u32> {
    load_table();
    let rfctrl = rd(RFCTRL);
    wr(RFCTRL, rfctrl & 0xff_ffff | 0x6400_0000);
    let (r41, r68, r31) = (rf_read(41), rf_read(68), rf_read(31));
    rf_write(41, r41 | 0x8000);
    rf_mode(8);
    clr(FM_EN, RUN);
    wr(CHAN, 0x641_4500);
    wr(CIC16, 0x7c_cccc);
    wr(STATE, 2);
    wr(INT_EN, 1);
    set(FM_EN, RUN);
    let mut ok = wait(INT_STS, 1, TUNE_MS);
    clr(FM_EN, 8);
    rf_write(31, 0xf000);
    pause();
    clr(IQ, 0xc000_0000);
    pause();
    set(IQ, RUN);
    ok &= wait(FM + 0xcc, 1 << 16, 200);
    let (x, y) = (rd(FM + 0xd8), rd(FM + 0xdc));
    clr(IQ, RUN);
    clr(FM_EN, RUN);
    wr(INT_CLR, 1);
    wr(RFCTRL, rfctrl);
    set(FM_EN, 8);
    wr(STATE, 0);
    wr(CHAN, 0x801_7ed0);
    rf_write(31, r31);
    rf_write(41, r41);
    rf_write(68, r68);
    let half = |v: u32| v as u16 as i16 as i64;
    ok.then(|| iq_correction(half(x), half(x >> 16), half(y), half(y >> 16)))?
}

fn load_table() {
    for (r, v) in TABLE {
        wr(FM + r as usize, v);
    }
}

/// Automatic gain table (stock 0x20eba).
fn load_agc(dc: &[u32; 12]) {
    wr(FM + 0x60, rd(FM + 0x60) & !0x0f00_0000 | 0x0d00_0000);
    set(AGC_TBL_CLK, 1);
    for i in 0..13 {
        wr(AGC_TBL + i * 8, AGC_A[i] | AGC_B[i] << 8);
        wr(AGC_TBL + i * 8 + 4, (AGC_C[i + 1] << 8 | AGC_C[i]) << 14 | dc[(AGC_B[i] & 0xf) as usize] & 0x3fff);
    }
    clr(AGC_TBL_CLK, 1);
}

/// Mute the audio output, or let it out (stock 0x2115e with 1,1,1,1,1 and 1,1,1,0,1).
fn soft_mute(on: bool) {
    clr(FM_EN, 1 << 11);
    clr(FM + 0x8c, 0xf0);
    wr(FM + 0x88, 0x19c_0197);
    wr(FM + 0x164, 1 << 28 | 1 << 24 | 5 << 17 | 0x800);
    wr(FM + 0x168, 0x2018_100c);
    wr(FM + 0x16c, 0x7060_4030);
    wr(FM + 0x170, (on as u32) << 21 | 1 << 20 | 1 << 8 | 0x80);
}

/// Power the receiver up, muted. False if the radio front end does not answer. The first call calibrates it.
pub fn open() -> bool {
    let s = state();
    if s.open {
        return true;
    }
    if !power_on() {
        clr(APB_EB0, APB_FM_CLK);
        return false;
    }
    let cal = *s.cal.get_or_insert_with(|| {
        rc_calibrate();
        let dc = dc_calibrate().unwrap_or([0; 12]);
        for (k, v) in dc.iter().enumerate() {
            rf_write(17 + k as u32, v << 2);
        }
        Calibration { dc, iq: iq_calibrate().unwrap_or(IQ_NEUTRAL) }
    });
    // stock 0x21014
    set(FM_CTRL, 1 << 13);
    for _ in 0..5 {
        pause();
    }
    clr(FM_CTRL, 1 << 13);
    load_table();
    load_agc(&cal.dc);
    wr(IQ, cal.iq | 0xc000_0000);
    rf_mode(5);
    rf_change(41, 0, 0x8000);
    soft_mute(true);
    (s.open, s.busy, s.ok, s.sought, s.volume) = (true, None, false, true, 0);
    true
}

/// Tune to `khz` (`seek` = 0), or look for the next station above (`seek` > 0) or below it. Poll [`status`] for the end.
pub fn start(khz: u32, seek: i32) -> bool {
    let s = state();
    if !s.open || !(MIN_KHZ..=MAX_KHZ).contains(&khz) {
        return false;
    }
    crate::audio::fm::play(0);
    #[cfg(feature = "bt-trial")]
    if record::on() {
        crate::bt::sound::set_volume(0);
    }
    clr(FM_EN, RUN);
    wr(INT_EN, 0);
    wr(INT_CLR, 1);
    // Channel filter and intermediate frequency: stock uses another pair where the usual one meets the phone's own clocks.
    let (cic, inter) = if seek == 0 && matches!(khz, 89_700 | 93_000 | 102_500) { (0x4_1893, 384) } else { (0x7b_e76c, 128) };
    wr(CIC16, cic);
    let from = match seek.signum() {
        0 => {
            set(FM_CTRL, CTRL_FREEZE);
            khz
        }
        1 => {
            set(FM_CTRL, CTRL_UP);
            khz + 100
        }
        _ => {
            clr(FM_CTRL, CTRL_UP);
            khz - 100
        }
    };
    wr(CHAN, inter << 20 | from);
    wr(STATE, if seek == 0 { 2 } else { 1 });
    wr(INT_EN, 1);
    set(FM_EN, RUN);
    s.busy = Some((millis(), if seek == 0 { TUNE_MS } else { SEEK_MS }));
    s.sought = seek != 0;
    true
}

/// Set the volume, 0 (silent) to `RADIO_VOLUME_MAX`. It is silent anyway while the receiver tunes or seeks.
pub fn volume(level: u8) -> bool {
    let s = state();
    s.volume = level.min(sc_abi::RADIO_VOLUME_MAX);
    if s.open && s.busy.is_none() {
        sound(s);
    }
    s.open
}

/// Let be heard what there is to hear: not the noise where a search failed.
fn sound(s: &State) {
    #[cfg(feature = "bt-trial")]
    if crate::bt::headset() {
        let silent = s.volume == 0 || s.sought && !s.ok;
        crate::bt::sound::set_volume(if silent { 0 } else { (s.volume as u32 * 255 / sc_abi::RADIO_VOLUME_MAX as u32) as u8 });
        if !silent {
            soft_mute(false);
            record::start();
        }
        return;
    }
    if s.volume == 0 || s.sought && !s.ok {
        crate::audio::fm::play(0);
    } else {
        soft_mute(false);
        if crate::audio::fm::open() {
            crate::audio::fm::play(s.volume);
        }
    }
}

/// How the receiver is doing, or None while it still tunes or seeks (or is closed).
/// Pass the receiver's sound on to the headset, and follow the headset when it comes. If it goes, the radio falls silent until
/// the next key: the loudspeaker does not step in by itself.
#[cfg(feature = "bt-trial")]
pub fn sound_poll() {
    use crate::bt::sound as out;
    let s = state();
    if !s.open {
        return;
    }
    let headset = crate::bt::headset();
    if record::on() && !headset {
        record::stop();
        out::close();
    } else if headset && !record::on() && s.busy.is_none() && s.volume != 0 {
        sound(s);
    }
    record::take(usize::MAX, |pcm| {
        if !out::active() {
            out::open(record::rate());
        }
        out::write(pcm);
    });
}

pub fn status() -> Option<RadioStatus> {
    #[cfg(feature = "bt-trial")]
    sound_poll();
    let s = state();
    if !s.open {
        return None;
    }
    if let Some((at, limit)) = s.busy {
        let done = rd(INT_STS) & 1 != 0;
        if !done && millis().wrapping_sub(at) < limit {
            return None;
        }
        s.ok = done && rd(RSSI_STS) & 1 << 16 == 0;
        s.busy = None;
        clr(INT_EN, 1);
        set(INT_CLR, 1);
        clr(FM_CTRL, CTRL_FREEZE);
        sound(s);
    }
    set(FM_CTRL, CTRL_FREEZE);
    let (khz, rssi, offset, power) = (rd(CHAN_FREQ) & 0x1_ffff, rd(RSSI_STS), rd(FREQ_OFFSET), rd(INPWR_STS) & 0x1ff);
    clr(FM_CTRL, CTRL_FREEZE);
    // the receiver itself decides whether there is a station
    #[cfg(feature = "bt-trial")]
    let bluetooth = record::on() && s.volume != 0;
    #[cfg(not(feature = "bt-trial"))]
    let bluetooth = false;
    let audible = if bluetooth || crate::audio::fm::audible() { RadioStatus::SOUND } else { 0 };
    Some(RadioStatus { khz, level: 512 - power, flags: s.ok as u32 | (s.ok as u32) << 1 | audible, rssi, offset })
}

/// Mute and power down (stock 0x2154e).
pub fn close() {
    let s = state();
    if !s.open {
        return;
    }
    #[cfg(feature = "bt-trial")]
    if record::on() {
        crate::bt::sound::close();
    }
    crate::audio::fm::close();
    soft_mute(true);
    delay_ms(20);
    clr(FM_EN, RUN);
    wr(INT_EN, 0);
    rf_mode(0);
    clr(APB_EB0, APB_FM_CLK);
    (s.open, s.busy) = (false, None);
}

/// Registers this driver uses, for the debug console of trial builds.
#[cfg(feature = "ram-trial")]
pub fn is_register(a: u32) -> bool {
    a & 3 == 0 && matches!(a, 0x8800_2000..=0x8800_2480 | 0x8d00_0000 | 0x2050_0040 | 0x8b00_0068 | 0x8b00_00a8 | 0x8b00_00ac | 0x8b00_02c8 | 0x8b00_02e4)
}
