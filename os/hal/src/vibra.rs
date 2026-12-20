//! Vibration motor register logic (pure, so it can be tested on the host). The driver is `soc-sc6531e`'s `vibra`.
const SLP_PD_EN: u32 = 1 << 9;
const PD: u32 = 1 << 8;

pub const DEFAULT_MV: u32 = 3000;
pub const MIN_MV: u32 = 1800;
pub const MAX_MV: u32 = 3300;
/// No single pulse is longer than this: a stuck motor drains the battery and heats the coil.
pub const MAX_PULSE_MS: u32 = 2000;

/// Value for `VIBR_CTRL` (analog die 0x8200_1544): bit 9 sleep power-down enable (kept on, so light sleep never leaves the motor
/// running), bit 8 LDO power-down (1 = off), bits 7:0 voltage = (mV - 1200) / 10.
pub fn ctrl_value(on: bool, mv: u32) -> u32 {
    let step = (mv.clamp(MIN_MV, MAX_MV) - 1200) / 10;
    SLP_PD_EN | if on { 0 } else { PD } | step
}

/// Has the wrapping millisecond counter `now` reached `deadline`?
pub fn expired(now: u32, deadline: u32) -> bool {
    now.wrapping_sub(deadline) < 0x8000_0000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_value_matches_the_datasheet() {
        // reset value 0x3b4: sleep power-down on, LDO powered down, 3.0 V
        assert_eq!(ctrl_value(false, DEFAULT_MV), 0x3b4);
        assert_eq!(ctrl_value(true, DEFAULT_MV), 0x2b4);
        // 1.8 V = step 60, 3.3 V = step 210; out-of-range requests are clamped
        assert_eq!(ctrl_value(true, 1800) & 0xff, 60);
        assert_eq!(ctrl_value(true, 3300) & 0xff, 210);
        assert_eq!(ctrl_value(true, 100) & 0xff, 60);
        assert_eq!(ctrl_value(true, 9000) & 0xff, 210);
    }

    #[test]
    fn deadline_survives_counter_wrap() {
        assert!(expired(10, 5));
        assert!(!expired(5, 10));
        assert!(expired(3, u32::MAX - 2)); // deadline just before the wrap, now just after
        assert!(!expired(u32::MAX - 5, 4)); // deadline just after the wrap, now just before
    }
}
