//! The screens around Home: notifications on Home, the widget screen to its left, the control panel (slides down from
//! the top) and the recent apps. See `docs/UX.md`.
use crate::draw::*;
use crate::menus::{CONNECTIONS, DISPLAY, SOUND};
use crate::{clock, Action, Host, Screen, Shell};
use core::fmt::Write;
use sc_abi::{crc32, key};
use sc_nui::{icons, Align, Font, Obj, Ui};

pub const NOTICES: usize = 6;
/// Notifications shown on Home at once.
const VISIBLE: usize = if COMPACT { 2 } else { 4 };
/// Favourites side by side.
const FAVES: usize = if COMPACT { 3 } else { 4 };
pub const RECENT: usize = 5;

#[derive(Clone, Copy, PartialEq)]
pub enum NoticeKind {
    LowBattery,
    ClockUnset,
    /// It has gone off.
    Alarm,
    /// It is set; stays below the others.
    NextAlarm,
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
/// The contacts with a key, each with its key, in the order of the keys; and how many.
pub(crate) fn faves<H: Host>(host: &H) -> (usize, [(u8, usize); 8]) {
    let mut all = [(0, 0); 8];
    let mut n = 0;
    for key in 2..=9 {
        if let Some(who) = host.contacts().favourite(key) {
            all[n] = (key, who);
            n += 1;
        }
    }
    (n, all)
}

impl Shell {
    pub fn take_power_bank_request(&mut self) -> Option<bool> {
        self.power_bank_request.take()
    }
    pub fn set_power_bank(&mut self, on: bool) {
        self.power_bank = on;
    }
    pub fn set_power_bank_supported(&mut self, yes: bool) {
        self.power_bank_supported = yes;
    }
}

/// The tiles of the control panel; the levels follow them.
pub(crate) const TILES: [(Icon, &str); 6] = [
    (&icons::DATA_14, "Data"),
    (&icons::BLUETOOTH_14, "Bluetooth"),
    (&icons::FLASHLIGHT_14, "Torch"),
    (&icons::SILENT_14, "Silence"),
    (&icons::ALARM_14, "Alarm"),
    (&icons::GLOBE_14, "Flight"),
];
pub(crate) const BRIGHTNESS: usize = 6;
pub(crate) const VOLUME: usize = 7;
pub(crate) const POWER: usize = 8;
/// Index of the profile without sound.
const SILENT: usize = 2;

/// The cards of the widget screen: top row, two in the middle, bottom row.
pub(crate) const TODAY: usize = 0;
pub(crate) const ALARM: usize = 1;
pub(crate) const RADIO: usize = 2;
pub(crate) const MUSIC: usize = 3;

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

    /// End on Home: put the favourites away or clear the selected notice. False if there was neither.
    pub fn clear_selected_notice(&mut self) -> bool {
        if self.faves.take().is_some() {
            return true;
        }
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
        let next = (self.alarm_on && clock::get(self.now).is_some()).then_some((self.alarm_h, self.alarm_m));
        if next != self.next_alarm {
            self.next_alarm = next;
            self.drop_notice(NoticeKind::NextAlarm);
            let n = self.notice_count();
            if next.is_some() && n < NOTICES {
                self.notices[n] = Some(Notice { kind: NoticeKind::NextAlarm, text: [0; 80], len: 0 });
            }
            if self.screen == crate::Screen::Home {
                self.show(ui, host, crate::Screen::Home, 0);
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

    /// Notices as cards under the clock of Home (56:971). The selected one is in the focus.
    pub(crate) fn notice_cards<H: Host>(&mut self, root: Obj, host: &H) {
        self.cards_from(root, host, fit(112, 82, 64), VISIBLE);
    }

    /// The favourite in the focus: its key and which contact it is.
    pub(crate) fn fave<H: Host>(&self, host: &H) -> Option<(u8, usize)> {
        let (n, all) = faves(host);
        all[..n].get(self.faves?).copied()
    }

    pub(crate) fn move_fave<H: Host>(&mut self, host: &H, by: i32) {
        let n = faves(host).0 as i32;
        self.faves = self.faves.filter(|_| n > 0).map(|i| (i as i32 + by).rem_euclid(n) as usize);
    }

    /// The favourites under the clock of Home, four at a time, and the first notice below them (44:1741).
    pub(crate) fn faves_card<H: Host>(&mut self, root: Obj, host: &H) {
        let (n, all) = faves(host);
        let at = self.faves.unwrap_or(0).min(n.saturating_sub(1));
        let from = at / FAVES * FAVES;
        let shown = &all[from..n.min(from + FAVES)];
        let c = root.rect(8, fit(96, 80, 63), WIDE - 16, fit(108, 108, 84)).fill(card(), 8).border(line(), 1);
        c.icon(7, 7, &icons::STAR_12, warn());
        c.label(25, 4, 80, Font::Body, ink(), Align::Left, tr("Favourites")).ellipsis(17);
        if let (Some(a), Some(b)) = (shown.first(), shown.last()) {
            let mut t = Text::new();
            if a.0 == b.0 {
                t.say(if COMPACT { "{}" } else { "hold {}" }, &[&a.0]);
            } else {
                t.say(if COMPACT { "{}–{}" } else { "hold {}–{}" }, &[&a.0, &b.0]);
            }
            c.label(105, 5, WIDE - 130, Font::Caption, ink2(), Align::Right, t.as_str());
        }
        for (i, &(digit, who)) in shown.iter().enumerate() {
            let on = from + i == at;
            // children lie at the same places with a border and without it
            let f = c.rect(fit(5, 2, 9) + i as i32 * fit(54, 51, 64), pick(25, 24), 50, pick(56, 58));
            let edge = on as i32;
            if on {
                f.fill(sel(), 8).border(sel_line(), 1);
            }
            let name = host.contacts().name(who);
            crate::draw::avatar(f, 11 - edge, 4 - edge, 28, Some(name));
            crate::draw::badge(f, 33 - edge, 24 - edge, digit as usize);
            let name = name.split(' ').next().unwrap_or("");
            f.label(-edge, 38 - edge, 50, Font::Caption, if on { ink() } else { ink2() }, Align::Center, name).ellipsis(14);
        }
        if FLAT {
            return;
        }
        c.icon(24, 91, &icons::TRI_L_7, ink2());
        c.icon(35, 91, &icons::TRI_R_7, ink2());
        c.label(46, 87, WIDE - 68, Font::Caption, ink2(), Align::Left, tr("choose · green key: call")).ellipsis(14);
        if !COMPACT {
            self.cards_from(root, host, 210, 1);
        }
    }

    /// Up to `visible` notices from `y` down; a single one has a higher card.
    fn cards_from<H: Host>(&mut self, root: Obj, host: &H, mut y: i32, visible: usize) {
        let new = core::mem::take(&mut self.notice_new);
        let n = self.notice_count();
        let first = self.notice_sel.map_or(0, |s| (s + 1).saturating_sub(visible));
        for i in first..n.min(first + visible) {
            let Some(notice) = self.notices[i] else { continue };
            let (mut name, mut sub, mut note) = (Text::new(), Text::new(), "");
            let (icon, color) = match notice.kind {
                NoticeKind::Calls => (&icons::MISSED_12, bad()),
                NoticeKind::Messages => (&icons::MESSAGE_12, good()),
                NoticeKind::LowBattery => (&icons::BATTERY_12, bad()),
                NoticeKind::ClockUnset => (&icons::CLOCK_12, info()),
                NoticeKind::Alarm | NoticeKind::NextAlarm => (&icons::ALARM_12, warn()),
            };
            match notice.kind {
                NoticeKind::Calls => {
                    if let Some(all) = host.calls() {
                        crate::calls::missed_card(all, host.contacts(), clock::get(self.now), &mut name, &mut sub);
                    }
                }
                NoticeKind::Messages => {
                    if let Some(all) = host.messages() {
                        crate::sms::new_card(all, host.contacts(), &mut name, &mut sub);
                    }
                }
                NoticeKind::NextAlarm => {
                    name.say("Alarm at {}", &[&format_args!("{:02}:{:02}", self.alarm_h, self.alarm_m)]);
                    note = if self.alarm_is_today() { tr("today") } else { tr("tomorrow") };
                }
                _ => {}
            }
            if name.as_str().is_empty() {
                let _ = name.write_str(notice.text());
            }
            let on = self.notice_sel == Some(i);
            let two = !sub.as_str().is_empty();
            let (h, down) = if !two { (28, 0) } else if visible == 1 { (44, 3) } else { (pick(36, 38), 0) };
            let card = root.rect(8, y, WIDE - 16, h).fill(if on { sel() } else { card() }, 8).border(if on { sel_line() } else { line() }, 1);
            card.icon(7, if !two { 7 } else if down > 0 { 6 } else { 10 }, icon, color);
            let right = if note.is_empty() { 0 } else { sc_nui::text_width(Font::Caption, note.as_bytes()) + 6 };
            card.label(25, if two { 1 + down } else { 4 }, WIDE - 50 - right, Font::Body, ink(), Align::Left, name.as_str()).ellipsis(17);
            let quiet = if on { sel_sub() } else { ink2() };
            if two {
                card.label(25, 18 + down, WIDE - 50, Font::Caption, quiet, Align::Left, sub.as_str()).ellipsis(14);
            }
            if !note.is_empty() {
                card.label(WIDE - 115, 5, 90, Font::Caption, quiet, Align::Right, note);
            }
            if new && i == 0 {
                card.spring_from(230, 0, 380, 0);
            }
            y += h + 4;
        }
        if visible > 1 && n > first + visible && !FLAT {
            let mut t = Text::new();
            t.say("+{} more", &[&(n - first - visible)]);
            root.label(8, pick(276, 168), WIDE - 16, Font::Caption, ink2(), Align::Right, t.as_str());
        }
    }

    /// Where OK on the selected notice goes.
    pub(crate) fn notice_target(&self) -> Option<NoticeKind> {
        self.notice_sel.and_then(|i| self.notices[i]).map(|n| n.kind)
    }

    /// The page left of Home (56:1736).
    #[cfg(not(feature = "compact"))]
    pub(crate) fn widgets_screen(&mut self, root: Obj) {
        root.fill(deep(), 0).gradient(bg());
        let now = clock::get(self.now);
        let chosen = self.sel;
        let widget = |i: usize, (x, y, w): (i32, i32, i32), glyph: Icon, colors, name: &str| {
            let on = i == chosen;
            let c = root.rect(x, y, w, 72).fill(if on { sel() } else { card() }, 8).border(if on { sel_line() } else { line() }, 1);
            tile(c, 7, 4, glyph, colors);
            let quiet = if on { sel_sub() } else { ink2() };
            c.label(37, 9, w - 46, Font::Caption, quiet, Align::Left, tr(name)).ellipsis(14);
            (c, quiet)
        };
        let (c, quiet) = widget(TODAY, (8, 28, 224), &icons::CALENDAR_13, (0xff5969, 0xa62049), "TODAY");
        match now {
            Some(t) => {
                c.label(7, 33, WIDE - 32, Font::Body, ink(), Align::Left, t.date().as_str()).ellipsis(17);
                let mut week = Text::new();
                week.say("Week {}", &[&t.week()]);
                c.label(7, 54, WIDE - 32, Font::Caption, quiet, Align::Left, week.as_str());
            }
            None => {
                c.label(7, 33, WIDE - 32, Font::Body, ink(), Align::Left, tr("Clock is not set")).ellipsis(17);
            }
        }
        let (c, quiet) = widget(ALARM, (8, 104, 110), &icons::ALARM_13, (0xffcb49, 0xbe7110), "ALARM");
        let mut time = Text::new();
        let _ = write!(time, "{:02}:{:02}", self.alarm_h, self.alarm_m);
        c.label(7, 29, 94, Font::DisplayTitle, if self.alarm_on { ink() } else { quiet }, Align::Left, time.as_str());
        let when = if !self.alarm_on { "Off" } else if self.alarm_is_today() { "today" } else { "tomorrow" };
        c.label(7, 55, 94, Font::Caption, quiet, Align::Left, tr(when));
        let (c, quiet) = widget(RADIO, (122, 104, 110), &icons::RADIO_13, (0xff8a38, 0xae3820), "RADIO");
        c.label(7, 29, 94, Font::DisplayTitle, ink(), Align::Left, "FM");
        c.label(7, 55, 94, Font::Caption, quiet, Align::Left, tr("87.5–108 MHz")).ellipsis(14);
        let (c, _) = widget(MUSIC, (8, 180, 224), &icons::NOTE_13, (0xff51be, 0x8e28a6), "MUSIC");
        c.label(7, 31, WIDE - 60, Font::Body, ink(), Align::Left, tr("Nothing is playing")).ellipsis(17);
        c.rect(7, 56, WIDE - 70, 4).fill(raised(), 2);
        icon(c.rect(WIDE - 49, 27, 24, 24).fill(fill(), 12), &icons::PLAY_12, 0, 0, WHITE);
        keys(root, "", "Open", "Contacts");
    }

    /// Whether the alarm goes off before midnight.
    fn alarm_is_today(&self) -> bool {
        clock::get(self.now).is_some_and(|t| (self.alarm_h, self.alarm_m) > (t.hour, t.minute))
    }

    pub(crate) fn widgets_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let to = match (k, self.sel) {
            (key::SOFT_R, _) => {
                self.open_contacts(ui, host);
                return Action::None;
            }
            (key::OK | key::CALL, ALARM) => {
                self.edit_alarm(ui, host);
                return Action::None;
            }
            (key::OK | key::CALL, i) => {
                let id = match i {
                    TODAY => "com.sc6531e.calendar",
                    RADIO => "com.sc6531e.radio",
                    _ => "com.sc6531e.music",
                };
                if let Some((tile, _)) = host.find_app(id) {
                    return Action::Launch(tile);
                }
                self.toast(ui, "The app is not on the card");
                return Action::None;
            }
            (key::RIGHT, ALARM) => RADIO,
            (key::RIGHT, _) => {
                self.show(ui, host, Screen::Home, 0);
                return Action::None;
            }
            (key::LEFT, RADIO) => ALARM,
            (key::UP, ALARM | RADIO) => TODAY,
            (key::UP, MUSIC) => ALARM,
            (key::DOWN, TODAY) => ALARM,
            (key::DOWN, ALARM | RADIO) => MUSIC,
            _ => return Action::None,
        };
        self.show(ui, host, Screen::Widgets, to);
        Action::None
    }

    /// The level of programs changes by `delta`; returns the new one.
    pub fn change_volume(&mut self, delta: i32) -> u8 {
        self.set_volume((self.volume() as i32 + delta).max(0) as u8);
        self.volume()
    }

    /// Whether tile `i` of the control panel is on, and what it says.
    pub(crate) fn control_state(&self, i: usize) -> (bool, &str) {
        let plain = |on: bool| (on, tr(if on { "On" } else { "Off" }));
        match i {
            0 if self.net_line == "On" => (true, "SIM 1"),
            0 => (false, tr(self.net_line)),
            1 => match self.bt.busy {
                Some(busy) => (true, tr(busy)),
                None if self.bt.state.ready() && self.bt.state.paired() => (true, self.bt_peer_name()),
                None => plain(self.bt.state.ready()),
            },
            2 => plain(self.torch),
            3 => plain(self.profile == SILENT),
            4 => plain(self.alarm_on),
            _ => plain(self.flight.is_some()),
        }
    }

    #[cfg(not(feature = "compact"))]
    /// The panel above Home (56:1610). `sel`: the six tiles, then brightness, volume and power off.
    pub(crate) fn control_screen(&mut self, root: Obj) {
        for (i, (ic, name)) in TILES.into_iter().enumerate() {
            let (x, y) = (8 + i as i32 % 3 * 76, 28 + i as i32 / 3 * 76);
            let focus = self.sel == i;
            let t = root.rect(x, y, 72, 72).fill(if focus { sel() } else { card() }, 8).border(if focus { sel_line() } else { line() }, 1);
            let (on, state) = self.control_state(i);
            icon(t.rect(7, 9, 24, 24).fill(if on { fill() } else { off() }, 12), ic, 0, 0, if on { WHITE } else { ink2() });
            let digit = [b'1' + i as u8];
            key_chip(t, 51, 3, false).label(0, 0, 16, Font::Caption, ink(), Align::Center, core::str::from_utf8(&digit).unwrap_or(""));
            t.label(7, 38, 60, Font::Caption, ink(), Align::Left, tr(name)).ellipsis(14);
            let mut time = [0; 5];
            let state = match i {
                4 if on => clock::DateTime { hour: self.alarm_h, minute: self.alarm_m, ..clock::DEFAULT }.time(&mut time),
                _ => state,
            };
            let color = if focus { sel_sub() } else if on { info() } else { ink2() };
            t.label(7, 52, 60, Font::Caption, color, Align::Left, state).ellipsis(14);
        }
        let focus = self.sel == POWER;
        let r = root.rect(8, 256, WIDE - 16, 34).fill(if focus { sel() } else { card() }, 8).border(if focus { sel_line() } else { line() }, 1);
        r.icon(7, 10, &icons::CLOSE_12, bad());
        let armed = self.power_off_armed;
        r.label(25, 7, WIDE - 50, Font::Body, if armed { bad() } else { ink() }, Align::Left, tr(if armed { "Press OK again" } else { "Power off" })).ellipsis(17);
        for (i, y, ic, name) in [(BRIGHTNESS, 180, &icons::BRIGHTNESS_12, "Brightness"), (VOLUME, 218, &icons::VOLUME_12, "Volume")] {
            let focus = self.sel == i;
            let r = root.rect(8, y, WIDE - 16, 34).fill(if focus { sel() } else { card() }, 8).border(if focus { sel_line() } else { line() }, 1);
            r.icon(7, 10, ic, accent());
            r.label(25, 7, WIDE - 132, Font::Body, ink(), Align::Left, tr(name)).ellipsis(17);
            if i == BRIGHTNESS {
                let level = self.brightness as i32;
                let d = self.level_change(0, level as usize);
                for b in 0..16 {
                    segment_of(r.rect(WIDE - 102 + b * 5, 9, 4, 14), b, b / 2, level, d);
                }
            } else {
                // the louder, the higher
                let level = self.volume() as i32;
                let d = self.level_change(1, level as usize);
                for b in 0..16 {
                    let h = 4 + b * 2 / 3;
                    segment_of(r.rect(WIDE - 102 + b * 5, 23 - h, 4, h), b, b / 2, level, d);
                }
            }
        }
        let ok = match self.sel {
            POWER => "Power off",
            i if i >= BRIGHTNESS => "",
            i if self.control_state(i).0 => "Turn off",
            _ => "Turn on",
        };
        keys(root, if self.sel == POWER { "" } else { "Setup" }, ok, "Close");
    }

    pub(crate) fn control_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16, power_off_armed: bool) -> Action {
        let sel = self.sel;
        let to = match k {
            key::OK if sel == POWER && power_off_armed => return Action::PowerOff,
            key::OK if sel == POWER => {
                self.power_off_armed = true;
                sel
            }
            key::SOFT_R => {
                self.show(ui, host, Screen::Home, 0);
                return Action::None;
            }
            key::SOFT_L if sel != POWER => return self.control_setup(ui, host),
            k if (key::DIGIT0 + 1..=key::DIGIT0 + 6).contains(&k) => {
                let tile = (k - key::DIGIT0 - 1) as usize;
                return self.control_switch(ui, host, tile);
            }
            key::OK | key::CALL if sel < BRIGHTNESS => return self.control_switch(ui, host, sel),
            key::UP => match sel {
                0..=2 => sel,
                _ if FLAT && sel < BRIGHTNESS => sel, // they are in one row
                BRIGHTNESS => 3,
                VOLUME => BRIGHTNESS,
                POWER => VOLUME,
                _ => sel - 3,
            },
            key::DOWN => match sel {
                0..=2 if !FLAT => sel + 3,
                0..=5 => BRIGHTNESS,
                BRIGHTNESS => VOLUME,
                _ => POWER,
            },
            key::LEFT | key::RIGHT => {
                let d = if k == key::LEFT { -1 } else { 1 };
                match sel {
                    BRIGHTNESS => self.brightness = (self.brightness as i32 + d).clamp(1, crate::BRIGHTEST as i32) as u32,
                    VOLUME => {
                        self.change_volume(d);
                    }
                    _ => {}
                }
                if sel < BRIGHTNESS { (sel as i32 + d).clamp(0, 5) as usize } else { sel }
            }
            _ => return Action::None,
        };
        self.show(ui, host, Screen::Control, to);
        Action::None
    }

    /// Switch tile `i` on or off.
    fn control_switch<H: Host>(&mut self, ui: &mut Ui, host: &H, i: usize) -> Action {
        self.sel = i;
        let ask = match i {
            0 => Action::Network,
            1 if self.bt.state.status.is_none() => {
                self.toast(ui, "Not available yet");
                return Action::None;
            }
            1 => Action::BtPower(!self.bt.state.ready()),
            2 => Action::Torch,
            3 => {
                if self.profile == SILENT {
                    self.profile = self.loud_profile;
                } else {
                    (self.loud_profile, self.profile) = (self.profile, SILENT);
                }
                Action::None
            }
            4 => {
                self.alarm_on = !self.alarm_on;
                Action::None
            }
            _ => Action::Flight,
        };
        self.show(ui, host, Screen::Control, i);
        ask
    }

    /// The page with the settings of the selected tile or level.
    fn control_setup<H: Host>(&mut self, ui: &mut Ui, host: &H) -> Action {
        match self.sel {
            0 | 5 => {
                self.enter_group(CONNECTIONS, 0);
                self.show(ui, host, Screen::Group, 0)
            }
            1 => self.show(ui, host, Screen::BtSettings, 0),
            2 => self.show(ui, host, Screen::Settings, 0),
            3 => {
                self.enter_group(SOUND, 1);
                self.show(ui, host, Screen::Profiles, self.profile)
            }
            4 => self.edit_alarm(ui, host),
            BRIGHTNESS => {
                self.enter_group(DISPLAY, 2);
                self.show(ui, host, Screen::Brightness, 0)
            }
            _ => {
                self.enter_group(SOUND, 0);
                self.show(ui, host, Screen::Mixer, 0)
            }
        }
        Action::None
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
            self.rows[n] = Some(row(root, TOP + n as i32 * row_h(), None, tr(tile.name())));
            self.recent_tiles[n] = *i;
            n += 1;
        }
        if n == 0 {
            root.label(0, 130, WIDE, Font::S14, ink2(), Align::Center, tr("No recent apps"));
        }
        self.count = n;
        softkeys(root, if n > 0 { "Open" } else { "" }, "Back");
    }
}
