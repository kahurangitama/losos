//! The screens around Home: notifications on Home, the widget screen to its left, the control panel (slides down from
//! the top) and the recent apps. See `docs/UX.md`.
use crate::draw::*;
use crate::{clock, Host, Shell, PROFILES};
use sc_abi::crc32;
use core::fmt::Write;
use sc_nui::{sym, Align, Font, Obj};

pub const NOTICES: usize = 6;
/// Notifications shown on Home at once.
const VISIBLE: usize = 3;
pub const RECENT: usize = 5;

#[derive(Clone, Copy, PartialEq)]
pub enum NoticeKind {
    LowBattery,
    ClockUnset,
    Alarm,
    Messages,
    Calls,
}

#[derive(Clone, Copy)]
pub struct Notice {
    pub kind: NoticeKind,
    text: [u8; 80],
    len: usize,
}

impl Notice {
    fn text(&self) -> &str {
        core::str::from_utf8(&self.text[..self.len]).unwrap_or("")
    }
}

/// Take the pending power bank switch request, if any.
impl Shell {
    pub fn take_power_bank_request(&mut self) -> Option<bool> {
        self.power_bank_request.take()
    }
    pub fn set_power_bank(&mut self, on: bool) {
        self.power_bank = on;
    }
    pub fn power_bank_is_on(&self) -> bool {
        self.power_bank
    }
    pub fn set_power_bank_supported(&mut self, yes: bool) {
        self.power_bank_supported = yes;
    }
    pub fn battery_now(&self) -> Option<sc_hal::Battery> {
        self.hardware.battery
    }
}

/// Rows of the control panel.
const CONTROL: [&str; 5] = ["Volume", "Brightness", "Profile", "Power bank", "Power off"];
pub(crate) const POWER_OFF_ROW: usize = 4;

impl Shell {
    /// Add a notice (newest first), replacing one of the same kind. The oldest is dropped when the list is full.
    pub fn post_notice(&mut self, kind: NoticeKind, text: &str) {
        self.drop_notice(kind);
        let mut n = Notice { kind, text: [0; 80], len: cut(text, 80) };
        n.text[..n.len].copy_from_slice(&text.as_bytes()[..n.len]);
        self.notices.copy_within(0..NOTICES - 1, 1);
        self.notices[0] = Some(n);
        self.notice_sel = None;
        self.notice_new = self.animate;
    }

    pub fn drop_notice(&mut self, kind: NoticeKind) {
        if let Some(i) = self.notices.iter().position(|n| n.is_some_and(|n| n.kind == kind)) {
            self.notices.copy_within(i + 1.., i);
            self.notices[NOTICES - 1] = None;
            self.notice_sel = None;
        }
    }

    /// The language changed: post the shown system notices again, in the new one.
    pub(crate) fn renew_notices(&mut self) {
        let shown = |s: &Self, kind| s.notices.iter().flatten().any(|n| n.kind == kind);
        if shown(self, NoticeKind::ClockUnset) {
            self.drop_notice(NoticeKind::ClockUnset);
            self.clock_notice_posted = false;
        }
        if shown(self, NoticeKind::LowBattery) {
            self.drop_notice(NoticeKind::LowBattery);
            self.low_battery_posted = false;
        }
    }

    pub fn notice_count(&self) -> usize {
        self.notices.iter().take_while(|n| n.is_some()).count()
    }

    /// End on Home: clear the selected notice. False if none was selected.
    pub fn clear_selected_notice(&mut self) -> bool {
        let Some(i) = self.notice_sel.take() else { return false };
        if i < self.notice_count() {
            self.notices.copy_within(i + 1.., i);
            self.notices[NOTICES - 1] = None;
        }
        true
    }

    /// Up (-1) / Down (+1) on Home moves through the notices; Up from the first one deselects.
    pub(crate) fn move_notice(&mut self, delta: i32) {
        let n = self.notice_count() as i32;
        if n == 0 {
            return;
        }
        let cur = self.notice_sel.map_or(-1, |i| i as i32);
        let next = (cur + delta).clamp(-1, n - 1);
        self.notice_sel = (next >= 0).then_some(next as usize);
    }

    /// Keep the system notices in step with the battery and the clock.
    pub(crate) fn update_notices<H: Host>(&mut self, ui: &mut sc_nui::Ui, host: &H) {
        let before = self.notice_count();
        if let Some(b) = self.hardware.battery {
            let percent = self.hardware.charge.percent().unwrap_or(b.percent);
            if percent <= 15 && !b.charging && !self.low_battery_posted {
                self.low_battery_posted = true;
                let mut t = Text::new();
                t.say("Battery low: {}%", &[&percent]);
                self.post_notice(NoticeKind::LowBattery, t.as_str());
            } else if (b.charging || percent > 20) && self.low_battery_posted {
                self.low_battery_posted = false;
                self.drop_notice(NoticeKind::LowBattery);
            }
        }
        if clock::get(self.now).is_some() {
            self.drop_notice(NoticeKind::ClockUnset);
        } else if !self.clock_notice_posted {
            self.clock_notice_posted = true;
            self.post_notice(NoticeKind::ClockUnset, tr("Clock not set - press OK to set it"));
        }
        if self.notice_count() != before && self.screen == crate::Screen::Home {
            self.show(ui, host, crate::Screen::Home, 0);
        }
    }

    /// Ring (once per minute it is due) when the clock reaches the alarm time.
    pub(crate) fn check_alarm<H: Host>(&mut self, ui: &mut sc_nui::Ui, host: &H) {
        if !self.alarm_on {
            return;
        }
        let Some(t) = clock::get(self.now) else { return };
        let minute = t.to_minutes();
        if t.hour == self.alarm_h && t.minute == self.alarm_m && self.alarm_last != Some(minute) {
            self.alarm_last = Some(minute);
            self.alarm_ring = true;
            let mut s = Text::new();
            s.say("Alarm {}", &[&format_args!("{:02}:{:02}", self.alarm_h, self.alarm_m)]);
            self.post_notice(NoticeKind::Alarm, s.as_str());
            if matches!(self.screen, crate::Screen::Home) {
                self.show(ui, host, crate::Screen::Home, 0);
            }
        }
    }

    /// True once after the alarm went off.
    pub fn take_alarm_ring(&mut self) -> bool {
        core::mem::take(&mut self.alarm_ring)
    }

    /// Notices as cards at the bottom of Home. The selected one is outlined.
    pub(crate) fn notice_cards(&mut self, root: Obj) {
        let new = core::mem::take(&mut self.notice_new);
        let n = self.notice_count();
        let first = self.notice_sel.map_or(0, |s| (s + 1).saturating_sub(VISIBLE));
        for (k, i) in (first..n.min(first + VISIBLE)).enumerate() {
            let Some(notice) = self.notices[i] else { continue };
            let card = root.rect(10, 200 + k as i32 * 30, 220, 26).fill(card(), 8);
            if new && i == 0 {
                card.spring_from(230, 0, 380, 0);
            }
            if self.notice_sel == Some(i) {
                card.border(accent(), 1);
            }
            card.label(10, 5, 200, Font::S12, ink(), Align::Left, notice.text()).ellipsis(15);
        }
        if n > VISIBLE {
            let mut t = Text::new();
            t.say("+{} more", &[&(n - VISIBLE)]);
            root.label(0, 284 - 3, 236, Font::S12, ink(), Align::Right, t.as_str());
        }
    }

    /// Where OK on the selected notice goes.
    pub(crate) fn notice_target(&self) -> Option<NoticeKind> {
        self.notice_sel.and_then(|i| self.notices[i]).map(|n| n.kind)
    }

    pub(crate) fn widgets_screen(&mut self, root: Obj) {
        title(root, "Widgets");
        let card = |y: i32, h: i32| root.rect(10, y, 220, h).fill(card(), 12);
        let c = card(54, 84);
        match clock::get(self.now) {
            Some(t) => {
                c.label(0, 8, 220, Font::S28, ink(), Align::Center, t.time(&mut [0; 5]));
                c.label(0, 52, 220, Font::S14, ink2(), Align::Center, t.date().as_str());
            }
            None => {
                c.label(0, 12, 220, Font::S28, ink(), Align::Center, "--:--");
                c.label(0, 54, 220, Font::S12, ink2(), Align::Center, tr("Clock is not set"));
            }
        }
        let c = card(146, 56);
        c.label(14, 8, 100, Font::S12, ink2(), Align::Left, tr("Battery"));
        let mut t = Text::new();
        match self.hardware.battery {
            Some(b) if !b.present => {
                let _ = t.write_str(tr("No battery"));
            }
            Some(b) => {
                let _ = write!(t, "{}%{}", self.hardware.charge.percent().unwrap_or(b.percent), if b.charging { tr("  charging") } else { "" });
            }
            None => {
                let _ = t.write_str(tr("No reading"));
            }
        }
        c.label(14, 26, 190, Font::S16, ink(), Align::Left, t.as_str());
        let c = card(210, 56);
        c.label(14, 8, 100, Font::S12, ink2(), Align::Left, tr("SD card"));
        let mut t = Text::new();
        match self.info.card {
            Some((total, Some(free))) => {
                t.say("{} MB free of {} MB", &[&(free / 1024), &(total / 1024)]);
            }
            Some((total, None)) => {
                t.say("{} MB", &[&(total / 1024)]);
            }
            None => {
                let _ = t.write_str(tr("No card"));
            }
        }
        c.label(14, 26, 200, Font::S14, ink(), Align::Left, t.as_str());
        softkeys(root, "", "Home");
    }

    /// Volume bars (0..=8) change by `delta`; returns the new value.
    pub fn change_volume(&mut self, delta: i32) -> usize {
        let v = &mut self.volumes[self.profile];
        *v = (*v as i32 + delta).clamp(0, 8) as usize;
        *v
    }

    pub(crate) fn control_screen(&mut self, root: Obj) {
        title(root, "Control panel");
        for (i, name) in CONTROL.into_iter().enumerate() {
            let y = 54 + i as i32 * 39;
            let r = root.rect(8, y, 224, 36);
            r.label(14, 10, 100, Font::S14, ink(), Align::Left, tr(name));
            match i {
                0 | 1 => {
                    let level = if i == 0 { self.volumes[self.profile] as u32 } else { self.brightness };
                    let d = self.level_change(i, level as usize);
                    for b in 0..8 {
                        let on = b < level as i32;
                        let block = r.rect(104 + b * 14, 12, 11, 12).fill(if on { accent() } else { off() }, 3);
                        hop_changed(block, b, level as i32, d);
                    }
                }
                2 => {
                    r.label(100, 11, 112, Font::S14, ink2(), Align::Right, tr(PROFILES[self.profile].0));
                }
                POWER_OFF_ROW => {}
                _ if !self.power_bank_supported => {
                    r.label(100, 11, 112, Font::S12, ink2(), Align::Right, tr("Not available yet"));
                }
                _ => {
                    r.label(100, 11, 112, Font::S14, if self.power_bank { accent() } else { ink2() }, Align::Right, tr(if self.power_bank { "On" } else { "Off" }));
                }
            }
            if i + 1 < CONTROL.len() {
                root.rect(18, y + 37, 206, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = CONTROL.len();
        let _ = sym::OK;
        softkeys(root, "", "Close");
    }

    /// Left/Right on a control panel row.
    pub(crate) fn control_adjust(&mut self, delta: i32) {
        match self.sel {
            0 => {
                self.change_volume(delta);
            }
            1 => self.brightness = (self.brightness as i32 + delta).clamp(1, 8) as u32,
            2 => self.profile = (self.profile as i32 + delta).rem_euclid(PROFILES.len() as i32) as usize,
            3 if self.power_bank_supported => self.power_bank_request = Some(delta > 0),
            _ => {}
        }
    }

    /// Remember a launched app, most recent first.
    pub(crate) fn push_recent<H: Host>(&mut self, host: &H, tile: usize) {
        let Some(app) = host.tile(tile).map(|t| crc32(0, t.id().as_bytes())) else { return };
        let at = self.recent[..self.recent_len].iter().position(|&a| a == app).unwrap_or(self.recent_len.min(RECENT - 1));
        self.recent.copy_within(0..at, 1);
        self.recent[0] = app;
        self.recent_len = (self.recent_len + 1).min(RECENT).max(at + 1);
    }

    pub(crate) fn recents_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Recent apps");
        // the apps that are still there
        let mut found = [None; RECENT];
        let recent = &self.recent[..self.recent_len];
        if !recent.is_empty() {
            host.each_tile(&mut |i, t| {
                let id = crc32(0, t.id().as_bytes());
                if let Some(at) = recent.iter().position(|&r| r == id) {
                    found[at] = Some((i, *t));
                }
                found[..recent.len()].iter().all(|f| f.is_some())
            });
        }
        let mut n = 0;
        for (i, tile) in found.iter().flatten() {
            self.rows[n] = Some(row(root, 42 + n as i32 * ROW, None, tr(tile.name())));
            self.recent_tiles[n] = *i;
            n += 1;
        }
        if n == 0 {
            root.label(0, 130, 240, Font::S14, ink2(), Align::Center, tr("No recent apps"));
        }
        self.count = n;
        softkeys(root, if n > 0 { "Open" } else { "" }, "Back");
    }
}
