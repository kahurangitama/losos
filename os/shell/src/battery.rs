//! Settings > Battery: the charge, how it went lately, how long it will last, and the saving mode.
use crate::draw::*;
use crate::{Host, Screen, Shell};
use core::fmt::Write;
use sc_abi::key;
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
const SAVING_LIGHT: u32 = 3;
const SAVING_SCREEN_MS: u32 = 15_000;
/// CHGR_STATUS: the charger holds its final voltage.
const FULL_VOLTAGE: u16 = 1 << 4;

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

    /// Call after every reading of the battery.
    pub(crate) fn battery_read(&mut self, now: u32) {
        let charge = self.charge_now();
        self.history.update(now, charge.map(|c| c.0), charge.is_some_and(|c| c.1));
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
            None => t.say("No battery", &[]),
            Some((percent, cable)) => {
                let _ = write!(t, "{percent}% · {}", tr(if self.saves_power() { "Saving power" } else { self.battery_state(percent, cable) }));
            }
        }
        t
    }

    fn battery_state(&self, percent: u8, cable: bool) -> &'static str {
        let holds = self.hardware.battery.is_some_and(|b| b.charger & FULL_VOLTAGE != 0);
        match cable {
            true if percent >= 100 || holds => "Charged",
            true => "Charging",
            false => "On battery",
        }
    }

    pub(crate) fn battery_screen(&mut self, root: Obj) {
        title(root, "Battery");
        let charge = self.charge_now();
        let (percent, cable) = charge.unwrap_or((0, false));
        let saves = self.saves_power();
        let color = match () {
            _ if cable => good(),
            _ if percent <= 15 => bad(),
            _ if saves => warn(),
            _ => accent(),
        };

        let c = root.rect(8, 46, 224, 84).fill(card(), 12).border(line(), 1);
        let ring = c.ring(7, 5, 72, 7, percent as i32, [color, raised(), card()]);
        let mut t = Text::new();
        if charge.is_some() {
            let _ = write!(t, "{percent}%");
        } else {
            let _ = t.write_str("–");
        }
        ring.label(0, 23, 72, Font::DisplayTitle, ink(), Align::Center, t.as_str());
        if cable {
            c.icon(90, 8, &icons::BOLT_14, good());
        } else {
            c.icon(90, 8, &icons::BATTERY_14, color);
        }
        c.label(108, 6, 110, Font::Large, ink(), Align::Left, tr(if charge.is_some() { self.battery_state(percent, cable) } else { "No battery" })).ellipsis(18);
        let mut left = Text::new();
        match charge.and_then(|_| self.history.minutes_left(self.now, percent)) {
            _ if charge.is_none() || cable && self.battery_state(percent, cable) == "Charged" => {}
            Some(m) if m >= 60 => left.say(if cable { "Full in {} h {} min" } else { "{} h {} min left" }, &[&(m / 60), &(m % 60)]),
            Some(m) => left.say(if cable { "Full in {} min" } else { "{} min left" }, &[&m]),
            None => left.say("Time left: measuring", &[]),
        }
        c.label(90, 30, 128, Font::Caption, ink2(), Align::Left, left.as_str()).ellipsis(28);
        if let Some(b) = self.hardware.battery {
            let mut v = Text::new();
            let _ = write!(v, "{}.{:02} ", b.millivolts / 1000, b.millivolts % 1000 / 10);
            let _ = v.write_str(tr("V"));
            c.label(90, 61, 128, Font::Caption, ink2(), Align::Left, v.as_str());
        }

        // the last eight hours: 4 px a bar, 30 px high
        let c = root.rect(8, 136, 224, 64).fill(card(), 12).border(line(), 1);
        c.label(10, 5, 200, Font::Caption, ink2(), Align::Left, tr("Last 8 hours"));
        let first = BARS - self.history.len;
        c.rect(15, 56, 192, 1).fill(line(), 0);
        for (i, bar) in self.history.bars[..self.history.len].iter().enumerate() {
            let (p, cable) = ((bar & 0x7f) as i32, bar & 0x80 != 0);
            let h = (p * 32 / 100).max(1);
            c.rect(15 + (first + i) as i32 * 4, 56 - h, 3, h).fill(if cable { good() } else if p <= 15 { bad() } else { accent() }, 0);
        }

        let l = self.make_list(root, 206, 86, row_h());
        let r = row(l, 0, Some(&icons::BATTERY_14), tr("Save power"));
        row_switch(r, self.saving);
        self.rows[0] = Some(r);
        let mut name = Text::new();
        name.say("Save by itself at {}%", &[&LOW]);
        let r = row(l, row_h(), Some(&icons::BOLT_14), name.as_str());
        row_switch(r, self.saving_low);
        self.rows[1] = Some(r);
        l.label(10, 2 * row_h() + 6, 220, Font::Caption, ink2(), Align::Left, tr("Dim screen, off after 15 s, no motion")).ellipsis(14);
        self.count = 2;
        softkeys(root, "Change", "Back");
    }

    pub(crate) fn battery_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) {
        match k {
            key::UP => self.step(host, -1),
            key::DOWN => self.step(host, 1),
            key::SOFT_R => self.show_group(ui, host),
            key::OK | key::SOFT_L | key::CALL => {
                let s = if self.sel == 0 { &mut self.saving } else { &mut self.saving_low };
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
        assert_eq!(s.light().0, 8);
        s.saving = true;
        assert_eq!(s.light(), (3, 15_000));
        s.brightness = 2;
        assert_eq!(s.light().0, 2);
        (s.saving, s.saving_low) = (false, true);
        for (percent, cable, saves) in [(21, false, false), (20, false, true), (20, true, false)] {
            s.hardware.battery = battery(percent, cable);
            assert_eq!(s.saves_power(), saves);
        }
    }
}
