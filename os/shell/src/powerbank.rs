//! Power bank (USB type A output) rules. The converter is switched by the platform; these rules decide when it may be
//! on. A boost converter pulling a deep-discharged cell, or feeding back into a charger, is a battery safety matter,
//! so the checks live here, away from the pin, and are tested.
use sc_hal::Battery;

/// Lowest resting reading that allows switching it on.
const START_MV: u16 = 3700;
const START_PERCENT: u8 = 25;
/// The reading under load at which it is switched off again (the cell sags while it supplies).
const STOP_MV: u16 = 3300;
const STOP_PERCENT: u8 = 8;

/// Why it may not be switched on, if it may not.
pub fn may_start(b: Option<Battery>) -> Result<(), &'static str> {
    let Some(b) = b else { return Err("Battery unknown") };
    if b.charging {
        return Err("Unplug the charger first");
    }
    if b.millivolts < START_MV || b.percent < START_PERCENT {
        return Err("Battery too low");
    }
    Ok(())
}

/// Called while it is on. `Some(reason)` = switch it off now.
pub fn must_stop(b: Option<Battery>) -> Option<&'static str> {
    let Some(b) = b else { return Some("Battery unknown") };
    if b.charging {
        return Some("Charger connected");
    }
    if b.millivolts <= STOP_MV || b.percent <= STOP_PERCENT {
        return Some("Battery low");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bat(mv: u16, percent: u8, charging: bool) -> Option<Battery> {
        Some(Battery { percent, millivolts: mv, raw: 0, calibration: (0, 0), charging, charger: 0, detect: 0, present: true })
    }

    #[test]
    fn start_needs_a_healthy_unplugged_battery() {
        assert!(may_start(bat(3900, 60, false)).is_ok());
        assert!(may_start(None).is_err());
        assert!(may_start(bat(3900, 60, true)).is_err());
        assert!(may_start(bat(3600, 60, false)).is_err());
        assert!(may_start(bat(3900, 10, false)).is_err());
    }

    #[test]
    fn stops_on_low_battery_charger_or_no_reading() {
        assert_eq!(must_stop(bat(3600, 40, false)), None);
        assert!(must_stop(bat(3300, 40, false)).is_some());
        assert!(must_stop(bat(3600, 8, false)).is_some());
        assert!(must_stop(bat(3600, 40, true)).is_some());
        assert!(must_stop(None).is_some());
    }

    #[test]
    fn there_is_hysteresis_between_start_and_stop() {
        assert!(START_MV > STOP_MV && START_PERCENT > STOP_PERCENT);
    }
}
