//! Settings > Battery: the charge, how it went lately, how long it will last, and the saving mode.
use crate::draw::*;
use crate::{Host, Screen, Shell};
use core::fmt::Write;
use sc_abi::key;
use sc_kernel::Power;
use sc_nui::{icons, Align, Font, Obj, Ui};

/// Bars of the chart, and the time each stands for.
const BARS: usize = 48;
const BAR_MS: u32 = 10 * 60_000;
/// After the cable comes or goes the shown charge walks to where the other scale puts it (`charge.rs`): not a drain.
const SETTLE_MS: u32 = 15 * 60_000;
/// An estimate needs this much time and change.
const LEAST_MS: u32 = 20 * 60_000;
const LEAST_PERCENT: u8 = 2;
/// The saving mode may begin by itself at this charge, and its limits.
const LOW: u8 = 20;
const SAVING_LIGHT: u32 = 6;
const SAVING_SCREEN_MS: u32 = 15_000;

/// What the charge did since the phone was switched on.
pub(crate) struct History {
    /// Charge in percent and whether the cable was in, bit 7; the newest last.
    bars: [u8; BARS],
    len: usize,
    bar_at: u32,
    cable: Option<bool>,
    /// When the cable came or went, and from where the drain or the charging is measured.
    since: u32,
    from: Option<(u32, u8)>,
}

impl History {
    pub const fn new() -> Self {
        History { bars: [0; BARS], len: 0, bar_at: 0, cable: None, since: 0, from: None }
    }

    pub fn update(&mut self, now: u32, percent: Option<u8>, cable: bool) {
        let Some(percent) = percent else {
            (self.cable, self.from) = (None, None);
            return;
        };
        if self.cable != Some(cable) {
            (self.cable, self.since, self.from) = (Some(cable), now, None);
        }
        if self.from.is_none() && now.wrapping_sub(self.since) >= SETTLE_MS {
            self.from = Some((now, percent));
        }
        let bar = percent.min(100) | (cable as u8) << 7;
        if self.len == 0 || now.wrapping_sub(self.bar_at) >= BAR_MS {
            if self.len == BARS {
                self.bars.copy_within(1.., 0);
                self.len -= 1;
            }
            self.len += 1;
            self.bar_at = now;
        }
        self.bars[self.len - 1] = bar;
    }

    /// Minutes until the battery is empty, or full with the cable in, if it goes on as it did.
    pub fn minutes_left(&self, now: u32, percent: u8) -> Option<u32> {
        let (at, from) = self.from?;
        let took = now.wrapping_sub(at);
        let cable = self.cable?;
        let change = if cable { percent.checked_sub(from)? } else { from.checked_sub(percent)? };
        if took < LEAST_MS || change < LEAST_PERCENT {
            return None;
        }
        let to_go = if cable { 100u8.saturating_sub(percent) } else { percent };
        Some((took / 60_000) * to_go as u32 / change as u32)
    }
}

impl Shell {
    fn charge_now(&self) -> Option<(u8, bool)> {
        let b = self.hardware.battery.filter(|b| b.present)?;
        Some((self.hardware.charge.percent().unwrap_or(b.percent), b.charging))
    }

    /// Take in a reading of the battery. Returns whether the power comes from elsewhere than before.
    pub(crate) fn battery_read(&mut self, now: u32, reading: Option<sc_hal::Battery>, power: Power) -> bool {
        let before = core::mem::replace(&mut self.power, power);
        self.hardware.battery = reading;
        self.hardware.charge.update(self.hardware.battery);
        let charge = self.charge_now();
        self.history.update(now, charge.map(|c| c.0), charge.is_some_and(|c| c.1));
        power != before
    }

    /// Whether the phone saves power now, by the user's wish or because the battery is low.
    pub fn saves_power(&self) -> bool {
        self.saving || self.saving_low && self.charge_now().is_some_and(|(percent, cable)| percent <= LOW && !cable)
    }

    /// The light of the screen, 1..=8, and the time until it goes off, 0 = never.
    pub(crate) fn light(&self) -> (u32, u32) {
        let own = crate::BACKLIGHT_TIMES[self.backlight_time].0 * 1000;
        match self.saves_power() {
            true => (self.brightness.min(SAVING_LIGHT), if own == 0 { SAVING_SCREEN_MS } else { own.min(SAVING_SCREEN_MS) }),
            false => (self.brightness, own),
        }
    }

    /// Say in short how the battery is, for the list of the settings.
    pub(crate) fn battery_note(&self) -> Text {
        let mut t = Text::new();
        match self.charge_now() {
            None => t.say(self.battery_state(), &[]),
            Some((percent, cable)) => {
                let _ = write!(t, "{percent}% · {}", tr(if self.saves_power() && !cable { "Saving power" } else { self.battery_state() }));
            }
        }
        t
    }

    fn battery_state(&self) -> &'static str {
        match (self.hardware.battery, self.power) {
            (None, _) => "No reading",
            (_, Power::Battery) => "On battery",
            (_, Power::Charging) => "Charging",
            (_, Power::Charged) => "Charged",
            (_, Power::Held) => "Kept at 80%",
            (_, Power::Cable) => "USB, no battery",
        }
    }

    pub(crate) fn battery_screen(&mut self, root: Obj) {
        title(root, "Battery");
        let charge = self.charge_now();
        let percent = charge.map_or(0, |c| c.0);
        let cable = self.hardware.battery.is_some_and(|b| b.charging);
        let saves = self.saves_power();
        let color = match () {
            _ if cable => good(),
            _ if percent <= 15 => bad(),
            _ if saves => warn(),
            _ => accent(),
        };

        let c = root.rect(8, TOP + pick(2, 1), WIDE - 16, pick(78, 58)).fill(card(), 12).border(line(), 1);
        let ring = c.ring(pick(7, 5), pick(2, 4), pick(72, 48), pick(7, 5), percent as i32, [color, raised(), card()]);
        let mut t = Text::new();
        if charge.is_some() {
            let _ = write!(t, "{percent}%");
        } else {
            let _ = t.write_str("–");
        }
        ring.label(0, pick(23, 15), pick(72, 48), if COMPACT { Font::Body } else { Font::DisplayTitle }, ink(), Align::Center, t.as_str());
        if cable {
            c.icon(pick(90, 59), pick(8, 5), &icons::BOLT_14, good());
        } else {
            c.icon(pick(90, 59), pick(8, 5), &icons::BATTERY_14, color);
        }
        c.label(pick(108, 76), pick(6, 3), WIDE - pick(130, 97), if COMPACT { Font::Body } else { Font::Large }, ink(), Align::Left, tr(self.battery_state())).ellipsis(18);
        let mut left = Text::new();
        match charge.and_then(|_| self.history.minutes_left(self.now, percent)) {
            _ if charge.is_none() || self.power == Power::Charged => {}
            _ if self.power == Power::Held => left.say("Runs from the battery, so that it lasts longer", &[]),
            Some(m) if m >= 60 => left.say(if cable { "Full in {} h {} min" } else { "{} h {} min left" }, &[&(m / 60), &(m % 60)]),
            Some(m) => left.say(if cable { "Full in {} min" } else { "{} min left" }, &[&m]),
            None => left.say("Time left: measuring", &[]),
        }
        c.label(pick(90, 59), pick(30, 22), WIDE - pick(112, 80), Font::Caption, ink2(), Align::Left, left.as_str()).ellipsis(pick(28, 32));
        if let Some(b) = self.hardware.battery.filter(|_| charge.is_some() && !COMPACT) {
            let mut v = Text::new();
            let _ = write!(v, "{}.{:02} ", b.millivolts / 1000, b.millivolts % 1000 / 10);
            let _ = v.write_str(tr("V"));
            c.label(90, 57, WIDE - 112, Font::Caption, ink2(), Align::Left, v.as_str());
        }

        // the last eight hours: 4 px a bar, 28 px high
        if !COMPACT {
        let c = root.rect(8, 126, WIDE - 16, 56).fill(card(), 12).border(line(), 1);
        c.label(10, 3, WIDE - 40, Font::Caption, ink2(), Align::Left, tr("Last 8 hours"));
        let first = BARS - self.history.len;
        c.rect(15, 49, WIDE - 48, 1).fill(line(), 0);
        for (i, bar) in self.history.bars[..self.history.len].iter().enumerate() {
            let (p, cable) = ((bar & 0x7f) as i32, bar & 0x80 != 0);
            let h = (p * 28 / 100).max(1);
            c.rect(15 + (first + i) as i32 * 4, 49 - h, 3, h).fill(if cable { good() } else if p <= 15 { bad() } else { accent() }, 0);
        }

        }
        let l = self.make_list(root, pick(187, 101), BAR - 1 - pick(187, 101), row_h());
        let r = row(l, 0, Some(&icons::BATTERY_14), tr("Save power"));
        row_switch(r, self.saving);
        self.rows[0] = Some(r);
        let mut name = Text::new();
        name.say("Save by itself at {}%", &[&LOW]);
        let r = row(l, row_h(), Some(&icons::BOLT_14), name.as_str());
        row_switch(r, self.saving_low);
        self.rows[1] = Some(r);
        let r = row(l, 2 * row_h(), Some(&icons::LOCK_14), tr("Charge to 80% only"));
        row_switch(r, self.charge_limit);
        self.rows[2] = Some(r);
        // what the selected switch does
        let note = ["Dim screen, off after 15 s, no motion", "The same, by itself without the cable", "The battery will serve longer"][self.sel.min(2)];
        l.label(10, 3 * row_h() + 3, WIDE - 20, Font::Caption, ink2(), Align::Left, tr(note)).ellipsis(14);
        self.count = 3;
        softkeys(root, "Change", "Back");
    }

    pub(crate) fn battery_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) {
        match k {
            key::UP => self.step_redrawn(ui, host, -1),
            key::DOWN => self.step_redrawn(ui, host, 1),
            key::SOFT_R => self.show_group(ui, host),
            key::OK | key::SOFT_L | key::CALL => {
                let s = match self.sel {
                    0 => &mut self.saving,
                    1 => &mut self.saving_low,
                    _ => &mut self.charge_limit,
                };
                *s = !*s;
                self.show(ui, host, Screen::Battery, self.sel)
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MIN: u32 = 60_000;

    #[test]
    fn time_left_comes_from_the_drain_after_the_cable_was_pulled() {
        let mut h = History::new();
        // starts near the end of the counter, which goes round every 49 days
        let start = u32::MAX - 5 * MIN;
        let at = |m: u32| start.wrapping_add(m * MIN);
        h.update(at(0), Some(90), true);
        h.update(at(1), Some(90), false);
        // walks to the other scale
        h.update(at(10), Some(80), false);
        assert_eq!(h.minutes_left(at(10), 80), None);
        h.update(at(16), Some(80), false);
        h.update(at(76), Some(80), false);
        assert_eq!(h.minutes_left(at(76), 80), None, "nothing was used yet");
        h.update(at(136), Some(75), false);
        assert_eq!(h.minutes_left(at(136), 75), Some(120 * 75 / 5));
        // on the cable it is the time until it is full
        h.update(at(140), Some(75), true);
        assert_eq!(h.minutes_left(at(140), 75), None);
        h.update(at(155), Some(80), true);
        h.update(at(185), Some(90), true);
        assert_eq!(h.minutes_left(at(185), 90), Some(30));
        h.update(at(186), None, true);
        assert_eq!(h.minutes_left(at(186), 90), None);
    }

    #[test]
    fn chart_keeps_the_newest_bars() {
        let mut h = History::new();
        for i in 0..60u32 {
            h.update(i * BAR_MS, Some(100 - i as u8), false);
            h.update(i * BAR_MS + 1, Some(99 - i as u8), false);
        }
        assert_eq!((h.len, h.bars[0], h.bars[BARS - 1]), (BARS, 87, 40));
    }

    #[test]
    fn saving_limits_the_screen_and_begins_by_itself() {
        let mut s = Shell::new();
        let battery = |percent, charging| Some(sc_hal::Battery { percent, millivolts: 3700, raw: 0, calibration: (0, 0), charging, charger: 0, detect: 0, present: true });
        assert_eq!(s.light().0, 16);
        s.saving = true;
        assert_eq!(s.light(), (6, 15_000));
        s.brightness = 2;
        assert_eq!(s.light().0, 2);
        (s.saving, s.saving_low) = (false, true);
        for (percent, cable, saves) in [(21, false, false), (20, false, true), (20, true, false)] {
            s.hardware.battery = battery(percent, cable);
            assert_eq!(s.saves_power(), saves);
        }
    }
}
