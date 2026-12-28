//! Where the power comes from, and the limit of 80 % that spares the battery. Runs in the event loop like the rules of the power
//! bank, so that charging also goes on again while an app runs; an app that never asks for events is not covered.
use crate::System;
use sc_hal::{Battery, Display, Keypad, Platform, Storage};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power {
    /// The battery alone.
    Battery,
    /// The cable, and the battery is being charged.
    Charging,
    /// The cable, and the battery has all the charger gives it.
    Charged,
    /// The cable is in, but the battery has reached the limit: the phone runs from it.
    Held,
    /// The cable alone: the battery was taken out.
    Cable,
}

/// CHGR_STATUS: the charger holds its final voltage and only a small current flows. So it does without a battery.
const FULL_VOLTAGE: u16 = 1 << 4;
/// A battery takes a current for at least this long before that.
const TAKES_MS: u32 = 30_000;
/// A step to the final voltage as high as this between two readings close together: the battery was taken out.
const JUMP_MV: u16 = 150;
const CLOSE_MS: u32 = 10_000;

/// The voltages a resting cell has at 80 % and at 75 %, and one so low that nobody waits. While the cell is charged its voltage is raised by
/// an unknown amount, so near the limit charging and rests take turns: only a rested cell tells how full it is.
const STOP_MV: u16 = 3979;
const RESUME_MV: u16 = 3940;
const FLOOR_MV: u16 = 3750;
const REST_MS: u32 = 5 * 60_000;
const TURN_MS: u32 = 10 * 60_000;
/// Readings in a row that have to agree.
const AGREE: u8 = 3;
/// Between two looks while nobody else asks.
const CHECK_MS: u32 = 5000;

pub(crate) struct Charger {
    limit: bool,
    state: Power,
    /// Whether there is a battery, once something has shown it: without one the charger must not be stopped.
    battery: Option<bool>,
    /// Since when a current is taken.
    takes: Option<u32>,
    /// When it was read last, and the voltage then.
    last: Option<(u32, u16)>,
    held: bool,
    /// When it was stopped, or started again.
    turned: Option<u32>,
    /// The charge a rest has shown: while it is charged again less is no news.
    rested: Option<u8>,
    agree: u8,
}

impl Charger {
    pub const fn new() -> Self {
        Charger { limit: false, state: Power::Battery, battery: None, takes: None, last: None, held: false, turned: None, rested: None, agree: 0 }
    }

    /// Take in a reading. Returns whether charging is to be stopped.
    fn update(&mut self, now: u32, b: &Battery) -> bool {
        let last = self.last.replace((now, b.millivolts));
        if !b.charging {
            // it runs, so there is a battery
            *self = Charger { limit: self.limit, last: self.last, battery: Some(true), ..Self::new() };
            return false;
        }
        if self.held {
            // until it has rested this is only a turn in charging
            let rested = self.turned.is_none_or(|t| now.wrapping_sub(t) >= REST_MS);
            if rested {
                self.rested = Some(b.percent);
            }
            self.state = if rested && b.millivolts > RESUME_MV { Power::Held } else { Power::Charging };
        } else if b.charger & FULL_VOLTAGE == 0 {
            self.state = Power::Charging;
            if now.wrapping_sub(*self.takes.get_or_insert(now)) >= TAKES_MS {
                self.battery = Some(true);
            }
        } else {
            let near = |(at, mv): (u32, u16)| now.wrapping_sub(at) < CLOSE_MS && b.millivolts >= mv + JUMP_MV;
            if self.takes.take().is_some() && last.is_some_and(near) {
                self.battery = Some(false);
            }
            self.state = if self.battery == Some(false) { Power::Cable } else { Power::Charged };
        }
        self.held = self.holds(now, b.millivolts);
        if self.held {
            self.takes = None;
        }
        self.held
    }

    fn holds(&mut self, now: u32, mv: u16) -> bool {
        if !self.limit || self.battery != Some(true) {
            (self.turned, self.rested, self.agree) = (None, None, 0);
            return false;
        }
        let waited = |ms: u32| self.turned.is_none_or(|t| now.wrapping_sub(t) >= ms);
        let turn = match self.held {
            true => mv <= FLOOR_MV || waited(REST_MS) && mv <= RESUME_MV,
            false => waited(TURN_MS) && mv >= STOP_MV,
        };
        self.agree = if turn { self.agree + 1 } else { 0 };
        if self.agree < AGREE {
            return self.held;
        }
        (self.agree, self.turned) = (0, Some(now));
        !self.held
    }
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// Measure the battery, and stop or start charging as the limit wants it.
    pub fn battery(&mut self) -> Option<Battery> {
        let now = self.platform.millis();
        let b = self.platform.battery();
        self.charger_at = now;
        let was = self.charger.held;
        let stop = match &b {
            Some(b) => self.charger.update(now, b),
            None => false,
        };
        if stop != was && !self.platform.charger_stop(stop) {
            // it cannot be stopped here
            (self.charger.held, self.charger.limit) = (false, false);
        }
        if b.is_none() {
            self.charger.held = false;
        }
        let rested = self.charger.rested.filter(|_| !self.charger.held).unwrap_or(0);
        b.map(|b| Battery { present: self.charger.state != Power::Cable, percent: b.percent.max(rested), ..b })
    }

    /// As the last reading had it.
    pub fn power(&self) -> Power {
        self.charger.state
    }

    /// Charge to about 80 % only.
    pub fn set_charge_limit(&mut self, on: bool) {
        self.charger.limit = on;
    }

    /// Let the charger work, whatever was asked of it: at the start, since it may have been left stopped, and before the phone goes off.
    pub fn release_charger(&mut self) {
        self.platform.charger_stop(false);
        self.charger = Charger { limit: self.charger.limit, ..Charger::new() };
    }

    pub(crate) fn guard_charger(&mut self) {
        if self.charger.limit && self.platform.millis().wrapping_sub(self.charger_at) >= CHECK_MS {
            self.battery();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MIN: u32 = 60_000;

    fn b(cable: bool, holds: bool, millivolts: u16) -> Battery {
        Battery { percent: 0, millivolts, raw: 0, calibration: (0, 0), charging: cable, charger: if holds { 0x1c } else { 0x0c }, detect: 0, present: true }
    }
    fn see(c: &mut Charger, now: u32, b: Battery) -> Power {
        c.update(now, &b);
        c.state
    }

    #[test]
    fn sources_of_power_are_told_apart() {
        let mut c = Charger::new();
        assert_eq!(see(&mut c, 0, b(true, true, 4063)), Power::Charged);
        assert_eq!(c.battery, None, "it may also be missing");
        assert_eq!(see(&mut c, 2000, b(false, false, 4030)), Power::Battery);
        assert_eq!(c.battery, Some(true));
        assert_eq!(see(&mut c, 4000, b(true, false, 4050)), Power::Charging);
        assert_eq!(see(&mut c, 6000, b(true, true, 4063)), Power::Charged);
        // taken out while it was charged, and put back
        let mut c = Charger::new();
        see(&mut c, 0, b(true, false, 3800));
        assert_eq!(see(&mut c, 2000, b(true, true, 4062)), Power::Cable);
        assert_eq!(see(&mut c, 4000, b(true, true, 4062)), Power::Cable);
        see(&mut c, 6000, b(true, false, 3800));
        assert_eq!(see(&mut c, 6000 + TAKES_MS, b(true, false, 3801)), Power::Charging);
        assert_eq!(c.battery, Some(true));
        // nobody looked for hours: a high step is only the time that passed
        assert_eq!(see(&mut c, 300 * MIN, b(true, true, 4062)), Power::Charged);
    }

    /// A cell of 1000 mAh: millivolts at rest for a charge in percent (the stock table for discharging).
    fn rest_mv(percent: f64) -> f64 {
        const T: [(f64, f64); 9] = [(0.0, 3501.0), (15.0, 3650.0), (30.0, 3730.0), (50.0, 3800.0), (60.0, 3840.0), (70.0, 3900.0), (80.0, 3979.0), (90.0, 4060.0), (100.0, 4120.0)];
        let i = T.iter().position(|p| p.0 >= percent).unwrap_or(8).max(1);
        let (a, b) = (T[i - 1], T[i]);
        a.1 + (percent - a.0) * (b.1 - a.1) / (b.0 - a.0)
    }

    /// Eight hours on the cable. Returns the lowest and highest charge of the last two, and the highest of all.
    fn night(from: f64, raised_mv: f64) -> (f64, f64, f64) {
        let mut c = Charger { limit: true, ..Charger::new() };
        c.update(0, &b(false, false, rest_mv(from) as u16));
        let (mut percent, mut extra) = (from, 0.0);
        let (mut low, mut high, mut top) = (100.0f64, 0.0f64, 0.0f64);
        for i in 1..8 * 720 {
            // 5 s: 400 mA in, or 30 mA out; the raised voltage comes and goes within a minute or two
            percent += if c.held { -30.0 } else { 400.0 } * 5.0 / 3600.0 / 10.0;
            extra += (if c.held { 0.0 } else { raised_mv } - extra) * 0.08;
            let mv = (rest_mv(percent) + extra).min(4063.0);
            c.update(i * 5000, &b(true, mv >= 4063.0, mv as u16));
            top = top.max(percent);
            if i > 6 * 720 {
                (low, high) = (low.min(percent), high.max(percent));
            }
        }
        (low, high, top)
    }

    #[test]
    fn a_night_on_the_cable_ends_near_the_limit() {
        for raised in [20.0, 60.0, 100.0, 160.0] {
            for from in [5.0, 50.0, 77.0] {
                let (low, high, top) = night(from, raised);
                assert!(low > 73.0 && high < 83.0 && top < 83.0, "from {from} raised {raised}: {low:.1} to {high:.1}, top {top:.1}");
            }
            // one that is fuller is not charged, it sinks to the limit
            assert!(night(95.0, raised).2 < 95.5);
        }
    }

    #[test]
    fn the_limit_is_told_from_a_rest_and_ends_with_the_cable() {
        let mut c = Charger { limit: true, ..Charger::new() };
        see(&mut c, 0, b(false, false, 4000));
        // one high reading is noise
        see(&mut c, 2000, b(true, false, 3985));
        see(&mut c, 4000, b(true, false, 3970));
        assert!(!c.held);
        for i in 3..=5 {
            see(&mut c, i * 2000, b(true, false, 3985));
        }
        assert!(c.held);
        assert_eq!(see(&mut c, MIN, b(true, false, 3960)), Power::Charging, "not rested");
        assert_eq!(see(&mut c, 6 * MIN, b(true, false, 3960)), Power::Held);
        assert_eq!(see(&mut c, 7 * MIN, b(false, false, 3960)), Power::Battery);
        assert!(!c.held);
        // switched off in the settings while it holds
        for i in 0..3 {
            see(&mut c, 8 * MIN + i * 2000, b(true, false, 3985));
        }
        assert!(c.held);
        c.limit = false;
        assert!(!c.update(9 * MIN, &b(true, false, 3985)));
    }

    #[test]
    fn without_a_battery_that_is_known_the_charger_is_never_stopped() {
        // stopping it would switch the phone off
        let mut c = Charger { limit: true, ..Charger::new() };
        for i in 0..5000 {
            assert!(!c.update(i * 2000, &b(true, true, 4063)));
        }
        see(&mut c, 20_000_000, b(true, false, 3800));
        assert_eq!(see(&mut c, 20_002_000, b(true, true, 4063)), Power::Cable);
        for i in 0..50 {
            assert!(!c.update(20_004_000 + i * 2000, &b(true, true, 4063)));
        }
    }
}
