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

/// CHGR_STATUS bit 4: the charger has reached its constant output voltage.
const CHARGER_CV: u32 = 1 << 4;
/// Converter channel of the battery detection pin.
const BATDET_CHANNEL: u32 = 0;
/// The pin reads above this without a battery. Measured on USB power: 166-167 without, 148 with one at 3.8 V. The chip's own flag
/// (MIXED_CTRL1 0x82001564 bit 9, BATDET_OK) is 1 in both cases on this board.
const BATDET_ABSENT: u16 = 157;

/// Whether a battery is in. Without one the charger holds its output voltage, which reads like a charge of 67 %; a nearly full
/// battery brings the charger to the same state, so the pin has to agree.
fn battery_present(status: u32, pin: u16) -> bool {
    status & CHARGER_CV == 0 || pin <= BATDET_ABSENT
}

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
#[cfg(feature = "bt-trial")]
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
    let present = battery_present(status, detect);
    let percent = percent(millivolts, if charging { &CHARGING } else { &DISCHARGING });
    Some(Battery { percent, millivolts, raw, calibration: (calibration.at_4200, calibration.at_3600), charging, charger: status as u16, detect, present })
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
