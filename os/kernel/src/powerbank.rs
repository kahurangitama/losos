//! Power bank (USB type A output) rules. The converter is switched by the platform; these rules decide when it may be
//! on. A boost converter pulling a deep-discharged cell, or feeding back into a charger, is a battery safety matter,
//! so the checks live here, away from the pin, and are tested. They run in the event loop, so they also hold while an app
//! runs; an app that never asks for events is not covered.
use crate::System;
use sc_hal::{Battery, Display, Keypad, Platform, Storage};

/// Lowest resting reading that allows switching it on.
const START_MV: u16 = 3700;
const START_PERCENT: u8 = 25;
/// The reading under load at which it is switched off again (the cell sags while it supplies).
const STOP_MV: u16 = 3300;
const STOP_PERCENT: u8 = 8;

/// Between two looks at the battery while it is on.
const CHECK_MS: u32 = 2000;

/// Why it may not be switched on, if it may not.
fn may_start(b: Option<Battery>) -> Result<(), &'static str> {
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
fn must_stop(b: Option<Battery>) -> Option<&'static str> {
    let Some(b) = b else { return Some("Battery unknown") };
    if b.charging {
        return Some("Charger connected");
    }
    if b.millivolts <= STOP_MV || b.percent <= STOP_PERCENT {
        return Some("Battery low");
    }
    None
}

#[derive(Default)]
pub(crate) struct PowerBank {
    on: bool,
    checked_at: u32,
    /// Why the rules switched it off, until the shell has said so.
    stopped: Option<&'static str>,
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    pub fn power_bank_on(&self) -> bool {
        self.power_bank.on
    }

    /// Switch the USB type A output. Switching on measures the battery first; `Err` says why it stays off.
    pub fn set_power_bank(&mut self, on: bool) -> Result<(), &'static str> {
        if on {
            may_start(self.platform.battery())?;
        }
        if !self.platform.power_bank_set(on) {
            return Err("Power bank failed");
        }
        self.power_bank = PowerBank { on, checked_at: self.platform.millis(), stopped: None };
        Ok(())
    }

    /// Why it was switched off without being asked to, once.
    pub fn take_power_bank_stop(&mut self) -> Option<&'static str> {
        self.power_bank.stopped.take()
    }

    pub(crate) fn guard_power_bank(&mut self) {
        let now = self.platform.millis();
        if !self.power_bank.on || now.wrapping_sub(self.power_bank.checked_at) < CHECK_MS {
            return;
        }
        self.power_bank.checked_at = now;
        if let Some(why) = must_stop(self.platform.battery()) {
            self.platform.power_bank_set(false);
            self.power_bank = PowerBank { on: false, checked_at: now, stopped: Some(why) };
        }
    }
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
