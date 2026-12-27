//! Real-time clock and battery measurement. Both live on the analog die, behind ADI.
use crate::hw::{adi_read, adi_write, adi_write_clr, adi_write_or, clr, delay_ms, millis, rd, set, wr};
use sc_hal::Battery;

// The registers and bits of the vendor firmware's "ADC" device: enable at 0x2f306, reset at 0x2f35a.
const MODULE_EN: u32 = 0x8200_1408; // bit 5: AUXADC
const CLOCK_EN: u32 = 0x8200_140c; // bits 5, 6: AUXADC clocks
const RESET: u32 = 0x8200_1414; // bit 5: AUXADC
/// Bit 8 has to be set or conversions never finish. Found on the E281 by taking over from the vendor firmware and
/// putting registers back to their power-on values one at a time (`vendor/ergo/e281-hook`, feature `adcfind`).
const ADC_POWER: u32 = 0x8200_1534;

const RTC: u32 = 0x8200_1180;

/// The counters as seconds. They are only read, never set: the OS stores the offset to wall-clock time instead.
pub fn rtc_seconds() -> Option<u32> {
    let read = || [adi_read(RTC), adi_read(RTC + 4), adi_read(RTC + 8), adi_read(RTC + 12)];
    let mut prev = read();
    for _ in 0..4 {
        let now = read();
        if now == prev {
            let [s, m, h, d] = now;
            let (s, m, h) = (s & 0x3f, m & 0x3f, h & 0x1f);
            return (s < 60 && m < 60 && h < 24).then_some(((d * 24 + h) * 60 + m) * 60 + s);
        }
        prev = now; // caught the counters ticking
    }
    None
}

// RTC alarm (datasheet 5.12), driven like the stock firmware (set 0xe0c4, disable 0xe1e2, clear 0xe2a0).
const ALM_UPD: u32 = RTC + 0x20; // seconds, minutes, hours, days
const RTC_INT_EN: u32 = RTC + 0x30;
const RTC_INT_RAW: u32 = RTC + 0x34;
const RTC_INT_CLR: u32 = RTC + 0x38;
const ALM: u32 = 1 << 4;
/// Spare battery-backed register. Low byte 0xa5: the alarm may power the phone on, 0xa4: it may not. High byte 0xbb: clean power-off.
const RTC_SPARE: u32 = RTC + 0x50;
const RTC_SPARE_UPD: u32 = RTC + 0x54;
/// An update takes about 125 ms to reach the RTC domain; a second one before that would be lost.
const RTC_UPDATE_MS: u32 = 200;

/// The alarm last programmed (`None` inside: no alarm), and when.
static mut ALARM: Option<Option<u32>> = None;
static mut RTC_WRITTEN_MS: u32 = 0;

fn rtc_settle() {
    while millis().wrapping_sub(unsafe { RTC_WRITTEN_MS }) < RTC_UPDATE_MS {}
}

/// Power the phone on when [`rtc_seconds`] reaches `at`, or never. Does nothing if that is already set.
pub fn rtc_alarm(at: Option<u32>) {
    if unsafe { ALARM } == Some(at) {
        return;
    }
    rtc_settle();
    adi_write_clr(RTC_INT_EN, ALM);
    let (fields, spare) = match at {
        Some(t) => ([t % 60, t / 60 % 60, t / 3600 % 24, t / 86400], 0xa5),
        None => ([1, 1, 1, 31], 0xa4),
    };
    for (i, v) in fields.into_iter().enumerate() {
        adi_write(ALM_UPD + 4 * i as u32, v);
    }
    // until the new time arrives the old one still matches, and a status set by it would hide the next alarm
    delay_ms(RTC_UPDATE_MS);
    adi_write(RTC_INT_CLR, ALM);
    if at.is_some() {
        adi_write_or(RTC_INT_EN, ALM);
    }
    adi_write(RTC_SPARE_UPD, adi_read(RTC_SPARE) & 0xff00 | spare);
    unsafe {
        ALARM = Some(at);
        RTC_WRITTEN_MS = millis();
    }
}

/// Set the alarm three seconds ahead and wait for its raw status. Milliseconds it took, 0 = it never came. The alarm that was set is put back.
pub fn alarm_test() -> u32 {
    let before = unsafe { ALARM }.flatten();
    let Some(now) = rtc_seconds() else { return 0 };
    rtc_alarm(Some(now + 3));
    let t0 = millis();
    let mut took = 0;
    while took == 0 && millis().wrapping_sub(t0) < 5000 {
        // not before the new time has arrived: the old one may match meanwhile
        if millis().wrapping_sub(t0) > RTC_UPDATE_MS && adi_read(RTC_INT_RAW) & ALM != 0 {
            took = millis().wrapping_sub(t0);
        }
    }
    rtc_alarm(before);
    took
}

/// Switch the phone off, in the order of the stock firmware (0xa14, 0x99e). The power key, a charger or the RTC alarm start it again.
/// Returns only if the power stays on.
pub fn power_off() {
    const LDO: u32 = 0x8200_1404;
    const WR_PROT: u32 = 0x8200_1588;
    const POWER_PD_SW: u32 = 0x8200_1418;
    rtc_settle();
    adi_write(RTC_SPARE_UPD, adi_read(RTC_SPARE) & 0xff | 0xbb00);
    delay_ms(RTC_UPDATE_MS);
    crate::irq::masked(|| {
        // power-down bits of CAMD, RF, USB, SIM1, SIM0, SD, CAMA, BTPA
        let ldo = [0x80, 0x98, 0x78, 0x50, 0x44, 0x5c, 0x34, 0x68].map(|reg| (LDO + reg, adi_read(LDO + reg)));
        for (reg, _) in ldo {
            adi_write_or(reg, 1);
        }
        adi_write(WR_PROT, 0x6e7f);
        let t0 = millis();
        while adi_read(WR_PROT) != 0x8000 {
            if millis().wrapping_sub(t0) > 100 {
                for (reg, was) in ldo {
                    adi_write(reg, was);
                }
                return;
            }
        }
        // band gap, VDD28, VDD18, flash, core
        adi_write_or(POWER_PD_SW, 0x1f);
        delay_ms(1000);
    });
}

/// Keypad light: current sink with 16 steps in bits 15:12 and power-down in bit 11 (datasheet 13.1.1, stock 0x117c8).
const KPLED_CTRL: u32 = 0x8200_1540;
const KPLED_PD: u32 = 1 << 11;
const KPLED_STEP: u32 = 2;

pub fn keypad_light(on: bool) {
    let rest = adi_read(KPLED_CTRL) & !(0xf << 12 | KPLED_PD);
    adi_write(KPLED_CTRL, rest | if on { KPLED_STEP << 12 } else { KPLED_PD });
}

pub fn keypad_light_on() -> bool {
    adi_read(KPLED_CTRL) & KPLED_PD == 0
}

const ADC: u32 = 0x8200_1300;
const ADC_CHANNEL: u32 = ADC + 0x04;
const ADC_DATA: u32 = ADC + 0x4c;
const ADC_INT_CLEAR: u32 = ADC + 0x54;
const ADC_INT_RAW: u32 = ADC + 0x5c;
const VBAT_CHANNEL: u32 = 2;

const CHARGER_STATUS: u32 = 0x8200_155c;
/// CHGR_STATUS (datasheet 13.1.1.88): bit 4 = constant-voltage phase, 3 = charger voltage ready (> 4.3 V), 2 = charger present
/// (> 3.3 V), 1 and 0 = battery / charger over-voltage. Any of the first three means power is connected. (Before 2026-12-19 only bit 2
/// counted, and a phone on a charger showed nothing.) Measured on an E281: 0x00 with no cable, 0x08 when a cable is plugged in, 0x0c a while
/// later, so bit 3 (not bit 2) comes first and the two descriptions in the datasheet are probably the other way round.
const CHARGER_PRESENT: u32 = 0b1_1100;

/// CHGR_STATUS bit 4: the charger has reached its constant output voltage, 4.06 V as we leave it set. It says that a battery is nearly full,
/// or that there is none, and nothing we can read tells which: both gave status 0x1c, 4062 mV and 167 on the detection pin, which only
/// follows the voltage (148 at 3.80 V). The chip's own flag (MIXED_CTRL1 0x82001564 bit 9, BATDET_OK) is 1 in both cases too. `present`
/// is therefore always true here; `os/kernel/src/charger.rs` tells the cases apart by what happens over time.
const CHARGER_CV: u32 = 1 << 4;
/// CHGR_CTRL0 (datasheet 13.1.1.85) bit 0, CHGR_PD: the charger is powered down. The vendor firmware stops charging with it (0x454ee) and
/// starts it again (0x45506). The phone then runs from the battery, with the cable in.
const CHARGER_CTRL: u32 = 0x8200_1550;
const CHARGER_DOWN: u32 = 1;

/// Returns whether the charger does as it was told.
pub fn charger_stop(stop: bool) -> bool {
    match stop {
        true => adi_write_or(CHARGER_CTRL, CHARGER_DOWN),
        false => adi_write_clr(CHARGER_CTRL, CHARGER_DOWN),
    }
    (adi_read(CHARGER_CTRL) & CHARGER_DOWN != 0) == stop
}

/// Converter channel of the battery detection pin, for the Hardware page.
const BATDET_CHANNEL: u32 = 0;
/// One conversion: the register sequence of the vendor firmware's routine at 0x1139c, called with (2, 0).
fn convert() -> Option<u16> {
    convert_channel(VBAT_CHANNEL, false)
}

/// The same routine with the vendor's two arguments (channel, second argument): a second argument of 1 clears the
/// channel-control bit 5 that 0 sets.
fn convert_channel(channel: u32, flag: bool) -> Option<u16> {
    adi_write_or(ADC_INT_CLEAR, 1);
    adi_write(ADC_CHANNEL, adi_read(ADC_CHANNEL) & !0x1f);
    adi_write_or(ADC_CHANNEL, channel);
    if flag {
        adi_write(ADC_CHANNEL, adi_read(ADC_CHANNEL) & !(1 << 5));
    } else {
        adi_write_or(ADC_CHANNEL, 1 << 5);
    }
    adi_write_or(ADC_CHANNEL, 1 << 6);
    adi_write_or(ADC, 2); // start
    let t = millis();
    while adi_read(ADC_INT_RAW) & 1 == 0 {
        if millis().wrapping_sub(t) > 20 {
            return None;
        }
    }
    let v = adi_read(ADC_DATA) & 0xfff;
    adi_write_or(ADC_INT_CLEAR, 0xfff);
    Some(v as u16)
}

/// What the converter reads at 4200 mV and at 3600 mV. It differs from chip to chip, so each one is measured at the
/// factory and the result burned into efuse block 5; the vendor firmware converts with it unless its NV says the
/// phone was calibrated again later (on the E281 it says it was not, and holds a placeholder that reads ~300 mV low).
#[derive(Clone, Copy)]
struct Calibration {
    at_4200: u16,
    at_3600: u16,
}

impl Calibration {
    /// For a chip with a blank efuse, or one that could not be read.
    const DEFAULT: Self = Self { at_4200: 3504, at_3600: 3008 };

    fn from_efuse(word: u32) -> Option<Self> {
        let at_4200 = ((word >> 21 & 0xff) as u16 + 702) * 4;
        let at_3600 = ((word >> 13 & 0xff) as u16 + 582) * 4;
        (word != 0 && at_4200 > at_3600).then_some(Self { at_4200, at_3600 })
    }

    fn millivolts(self, raw: u16) -> u16 {
        let per_1000_steps = 600_000 / (self.at_4200 - self.at_3600) as i32;
        (4200 + (raw as i32 - self.at_4200 as i32) * per_1000_steps / 1000).max(0) as u16
    }
}

/// Stock PS 0xaf6c selects block 3 via selector 14 and takes bits 14..17.
pub(super) fn bt_trim() -> Option<u32> {
    efuse_read(3).map(|v| (v >> 14) & 15)
}

/// Read one efuse block, with the register sequence of the vendor firmware's routine at 0xafb6. The only command
/// ever given to the controller is "read": efuse bits cannot be un-burned.
fn efuse_read(block: u32) -> Option<u32> {
    const LDO_POWER_DOWN: u32 = 0x8200_1438; // bit 0
    const LDO_VOLTAGE: u32 = 0x8200_143c; // low byte, 0x82: 2.5 V
    const EFUSE_ANALOG: u32 = 0x8200_14c4; // bit 14 off while reading
    const APB_ON: usize = 0x8b00_10a8;
    const APB_OFF: usize = 0x8b00_20a8;
    const APB_EFUSE: u32 = 1 << 27;
    const APB_RESET_SET: usize = 0x8b00_1068;
    const APB_RESET_CLEAR: usize = 0x8b00_2068;
    const EFUSE_RESET: u32 = 1 << 22;
    const DATA: usize = 0x8200_2000;
    const BLOCK: usize = 0x8200_2008;
    const COMMAND: usize = 0x8200_200c;
    const READ: u32 = 2;
    const POWER: usize = 0x8200_2010;
    const POWER_BITS: u32 = 0xb000_0000;
    const STATUS: usize = 0x8200_2014;
    const BUSY: u32 = 1 << 1;

    let (power_down, voltage) = (adi_read(LDO_POWER_DOWN), adi_read(LDO_VOLTAGE));
    adi_write_clr(LDO_POWER_DOWN, 1);
    adi_write(LDO_VOLTAGE, voltage & !0xff | 0x82);
    adi_write_clr(EFUSE_ANALOG, 1 << 14);
    wr(APB_ON, APB_EFUSE);
    wr(APB_RESET_SET, EFUSE_RESET);
    delay_ms(1);
    wr(APB_RESET_CLEAR, EFUSE_RESET);
    set(POWER, POWER_BITS);
    delay_ms(2);

    wr(BLOCK, rd(BLOCK) & 0xfff0_fff0 | block << 16 | block);
    wr(COMMAND, READ);
    let t = millis();
    while rd(STATUS) & BUSY != 0 && millis().wrapping_sub(t) <= 5 {}
    let word = (rd(STATUS) & BUSY == 0).then(|| rd(DATA));

    clr(POWER, POWER_BITS);
    wr(APB_OFF, APB_EFUSE);
    adi_write(LDO_VOLTAGE, voltage);
    adi_write(LDO_POWER_DOWN, power_down);
    adi_write_or(EFUSE_ANALOG, 1 << 14);
    word
}

fn calibration() -> Calibration {
    static mut CACHED: Option<Calibration> = None;
    // SAFETY: the OS is single-threaded.
    unsafe {
        if let Some(c) = core::ptr::addr_of!(CACHED).read() {
            return c;
        }
        let c = efuse_read(5).and_then(Calibration::from_efuse).unwrap_or(Calibration::DEFAULT);
        core::ptr::addr_of_mut!(CACHED).write(Some(c));
        c
    }
}

/// The vendor firmware's voltage-to-charge tables, while discharging and while charging.
const DISCHARGING: [(u16, u8); 12] =
    [(4120, 100), (4060, 90), (3979, 80), (3900, 70), (3840, 60), (3800, 50), (3760, 40), (3730, 30), (3700, 20), (3650, 15), (3600, 5), (3501, 0)];
const CHARGING: [(u16, u8); 12] =
    [(4200, 100), (4180, 90), (4119, 80), (4080, 70), (4020, 60), (3970, 50), (3920, 40), (3880, 30), (3860, 20), (3830, 15), (3730, 5), (3251, 0)];

fn percent(mv: u16, curve: &[(u16, u8)]) -> u8 {
    let Some(i) = curve.iter().position(|&(v, _)| v <= mv) else { return 0 };
    if i == 0 {
        return 100;
    }
    let ((hi_v, hi_p), (lo_v, lo_p)) = (curve[i - 1], curve[i]);
    lo_p + ((mv - lo_v) as u32 * (hi_p - lo_p) as u32 / (hi_v - lo_v) as u32) as u8
}

/// Like the vendor's read routine when a conversion does not finish: reset the converter and set it up again.
pub fn reset() {
    adi_write_or(RESET, 1 << 5);
    delay_ms(1);
    adi_write_clr(RESET, 1 << 5);
    enable();
}

/// The median of several conversions, `None` if one does not finish.
pub fn raw() -> Option<u16> {
    let mut all = [0u16; 21];
    for chunk in all.chunks_exact_mut(7) {
        chunk.copy_from_slice(&sample()?);
    }
    all.sort_unstable();
    Some(all[10])
}

/// Whether a conversion finishes.
pub fn converts() -> bool {
    convert().is_some()
}

#[cfg(feature = "adc-capture")]
static mut CAPTURED: Option<bool> = None;

/// Save the registers as this firmware has them, for the `adcfind` hook to compare with the vendor firmware's.
#[cfg(feature = "adc-capture")]
fn capture_once() {
    // SAFETY: the OS is single-threaded.
    unsafe {
        if core::ptr::addr_of!(CAPTURED).read().is_none() {
            enable();
            reset();
            let saved = crate::nor::save_capture(&crate::board::Snapshot::read().to_bytes());
            core::ptr::addr_of_mut!(CAPTURED).write(Some(saved));
        }
    }
}

fn enable() {
    adi_write_or(ADC_POWER, 1 << 8);
    adi_write_or(MODULE_EN, 1 << 5);
    adi_write_or(CLOCK_EN, 3 << 5);
    adi_write_or(ADC, 1); // converter enable
    adi_write(ADC + 0x48, 0xe0); // as the vendor's init does
}

fn sample() -> Option<[u16; 7]> {
    let mut samples = [0u16; 7];
    for s in &mut samples {
        *s = convert()?;
    }
    Some(samples)
}

/// EIC pad inputs (APB `0x8a001000`, EIC0-1 come from pads) and the analog die's EIC inputs 16-23 (ADI `0x82001200`, datasheet
/// 5.18: 17 = power key, 18 = charger interrupt, 19 = power button, 20 = headset button, 21 = headset detect, 22 = charger
/// over-voltage). Read as they are: which level means "plugged" is shown on the Hardware page until it is known.
///
/// The data registers only show inputs whose bit in the mask register (`+4`) is set (datasheet: "input data sample or mask"; which
/// way round is not certain), so both settings are read and the mask is put back as it was.
pub fn jack_raw() -> [u8; 4] {
    const PAD: usize = 0x8a00_1000;
    const ANA: u32 = 0x8200_1200;
    let (pad_mask, ana_mask) = (rd(PAD + 4), adi_read(ANA + 4));
    wr(PAD + 4, 0xf);
    adi_write(ANA + 4, 0xff);
    let on = [rd(PAD) as u8 & 0xf, adi_read(ANA) as u8];
    wr(PAD + 4, 0);
    adi_write(ANA + 4, 0);
    let off = [rd(PAD) as u8 & 0xf, adi_read(ANA) as u8];
    wr(PAD + 4, pad_mask);
    adi_write(ANA + 4, ana_mask);
    [on[0], on[1], off[0], off[1]]
}

/// Registers that tell why there is no reading: module enable, clock enable, converter control, interrupt status.
pub fn battery_registers() -> [u16; 4] {
    #[cfg(feature = "adc-capture")]
    // SAFETY: as above.
    return [0xc0de, unsafe { core::ptr::addr_of!(CAPTURED).read() == Some(true) } as u16, 0, 0];
    #[allow(unreachable_code)]
    [MODULE_EN, CLOCK_EN, ADC, ADC_INT_RAW].map(|r| adi_read(r) as u16)
}

/// Whether power comes in over the USB cable, now or within `ms`: right after a reset the detector may need a moment.
#[cfg(feature = "ram-resident")]
pub fn cable_within(ms: u32) -> bool {
    let t = crate::hw::millis();
    loop {
        if adi_read(CHARGER_STATUS) & CHARGER_PRESENT != 0 {
            return true;
        }
        if crate::hw::millis().wrapping_sub(t) >= ms {
            return false;
        }
    }
}

pub fn battery() -> Option<Battery> {
    #[cfg(feature = "adc-capture")]
    capture_once();
    enable();
    let mut samples = sample().or_else(|| {
        reset();
        sample()
    })?;
    samples.sort_unstable();
    let raw = samples[3];
    let calibration = calibration();
    let millivolts = calibration.millivolts(raw);
    let status = adi_read(CHARGER_STATUS);
    let charging = status & CHARGER_PRESENT != 0;
    let detect = convert_channel(BATDET_CHANNEL, false).unwrap_or(0);
    // Without a current the cell has the voltage that is read, as when discharging. At the constant voltage hardly any flows.
    let raised = charging && status & CHARGER_CV == 0 && adi_read(CHARGER_CTRL) & CHARGER_DOWN == 0;
    let percent = percent(millivolts, if raised { &CHARGING } else { &DISCHARGING });
    Some(Battery { percent, millivolts, raw, calibration: (calibration.at_4200, calibration.at_3600), charging, charger: status as u16, detect, present: true })
}

/// The reading stock uses at boot to decide which speaker amplifier this board has (vendor 0x486f6): channel 6,
/// five conversions averaged, repeated up to five times until they agree (spread under a tenth of the smallest). Above
/// [`PA_THRESHOLD`] the board has amplifier B, otherwise A.
pub fn speaker_select_reading() -> Option<u16> {
    enable();
    let mut sum = 0u32;
    for _ in 0..5 {
        let (mut lo, mut hi) = (u32::MAX, 0u32);
        sum = 0;
        for _ in 0..5 {
            let v = convert_channel(6, true)? as u32;
            sum += v;
            lo = lo.min(v);
            hi = hi.max(v);
        }
        // stock: spread within a tenth of the smallest value
        if hi == lo || lo / (hi - lo) >= 10 {
            break;
        }
    }
    Some((sum / 5) as u16)
}

/// Stock: average above this selects amplifier B (vendor 0x4879a compares with 0xbff).
pub const PA_THRESHOLD: u16 = 0xbff;
