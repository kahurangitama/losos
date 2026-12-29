//! Settings: the groups, sorted by purpose, and the pages of rows behind them.
use crate::clock;
use crate::draw::*;
use crate::wallpaper::{COLORS, SPEEDS};
use crate::{Action, BRIGHTEST, Host, Screen, Shell, BACKLIGHT_TIMES, LOCK_TIMES, LOUDEST, MENU_LAYOUTS, PROFILES};
use core::fmt::Write;
use sc_abi::key;
use sc_nui::{icons, Align, Font, Obj, Ui};

pub struct Group {
    /// The glyph of its tile and the colours under it.
    icon: Icon,
    colors: (u32, u32),
    pub name: &'static str,
    /// Empty: the entry opens a page of its own, or does something.
    pub items: &'static [(Icon, &'static str)],
}

pub const SOUND: usize = 0;
pub const DISPLAY: usize = 1;
pub const CONNECTIONS: usize = 3;
pub const TIME: usize = 5;

pub static GROUPS: [Group; 9] = [
    Group {
        icon: &icons::VOLUME_13,
        colors: (0xff51be, 0x8e28a6),
        name: "Sound",
        items: &[(&icons::EQUALIZER_14, "Mixer"), (&icons::SILENT_14, "Profile"), (&icons::BELL_14, "Ringtone"), (&icons::VOLUME_14, "Message tone")],
    },
    Group {
        icon: &icons::BRIGHTNESS_SOLID_13,
        colors: (0x9e5dff, 0x4924a6),
        name: "Display & theme",
        items: &[
            (&icons::MOON_14, "Theme"),
            (&icons::PALETTE_14, "Colour theme"),
            (&icons::BRIGHTNESS_14, "Brightness"),
            (&icons::EQUALIZER_14, "Screen picture"),
            (&icons::LANGUAGE_SOLID_14, "Font size"),
            (&icons::IMAGE_SOLID_14, "Wallpaper"),
            (&icons::SUN_14, "Backlight time"),
            (&icons::BELL_14, "Notices on the lock screen"),
            (&icons::LOCK_14, "Auto-lock"),
            (&icons::PALETTE_14, "Wallpaper colours"),
            (&icons::REFRESH_14, "Moving wallpaper"),
            (&icons::CLOCK_14, "Motion speed"),
            (&icons::GRID_14, "Menu layout"),
            (&icons::CONTRAST_14, "Colour mode"),
        ],
    },
    Group { icon: &icons::BATTERY_14, colors: (0x38db86, 0x108a51), name: "Battery", items: &[] },
    Group {
        icon: &icons::SIGNAL_13,
        colors: (0x30c39e, 0x107561),
        name: "Connections",
        items: &[(&icons::DATA_14, "Mobile network"), (&icons::STORAGE_14, "USB storage"), (&icons::BOLT_14, "Power bank")],
    },
    Group { icon: &icons::BLUETOOTH_13, colors: (0x5179ff, 0x283cae), name: "Bluetooth", items: &[] },
    Group {
        icon: &icons::CLOCK_SOLID_13,
        colors: (0xffcb49, 0xbe7110),
        name: "Date & time",
        items: &[(&icons::CLOCK_14, "Set the clock"), (&icons::ALARM_14, "Alarm")],
    },
    Group { icon: &icons::LANGUAGE_SOLID_13, colors: (0x00b6e7, 0x105d9e), name: "Language & input", items: &[(&icons::LANGUAGE_14, "Language")] },
    Group {
        icon: &icons::SHIELD_SOLID_13,
        colors: (0x8e9ab6, 0x495169),
        name: "Security & memory",
        items: &[(&icons::USERS_14, "Import contacts"), (&icons::REFRESH_14, "Reset settings")],
    },
    Group { icon: &icons::INFO_13, colors: (0x7186a6, 0x344561), name: "About phone", items: &[] },
];

/// The second colour of an icon: what is drawn over it in the colour of the text.
fn top_layer(name: &str) -> Option<Icon> {
    Some(match name {
        "Font size" => &icons::LANGUAGE_14,
        "Wallpaper" => &icons::IMAGE_14,
        "Backlight time" => &icons::SUN_TOP_14,
        "Notices on the lock screen" => &icons::BELL_TOP_14,
        "Auto-lock" => &icons::LOCK_TOP_14,
        _ => return None,
    })
}

/// The heading over the rows that start with this one.
fn heading_over(name: &str) -> Option<&'static str> {
    match name {
        "Theme" => Some("LOOK"),
        "Backlight time" => Some("LOCK SCREEN"),
        "Wallpaper colours" => Some("MORE"),
        _ => None,
    }
}
/// Its height.
const HEADING: i32 = 20;

/// The part of the page the lists of the settings take.
const LIST_H: i32 = PAGE_H;

impl Shell {
    /// The groups, each with what is set in it (56:1242).
    pub(crate) fn settings(&mut self, root: Obj) {
        title(root, "Settings");
        let l = self.make_list(root, TOP, LIST_H, row2_h());
        for (i, g) in GROUPS.iter().enumerate() {
            let r = row2(l, i as i32 * row2_h(), 40, tr(g.name), self.group_note(g.name).as_str());
            tile(r, 4, mid2(24), g.icon, g.colors);
            r.icon(WIDE - 25, mid2(12), &icons::CHEV_R_12, ink2());
            self.rows[i] = Some(r);
        }
        self.count = GROUPS.len();
        softkeys(root, "Open", "Back");
    }

    /// What is set in a group, in short.
    fn group_note(&self, name: &str) -> Text {
        let mut t = Text::new();
        match name {
            "Sound" => t.say("{} · volume {}%", &[&tr(PROFILES[self.profile]), &(self.volume() as u32 * 100 / LOUDEST as u32)]),
            "Display & theme" => t.say("{} · brightness {}%", &[&tr(THEMES[theme_index()]), &(self.brightness * 100 / BRIGHTEST)]),
            "Connections" if self.net_line == "On" && self.packets => t.say("SIM 1 · data", &[]),
            "Connections" if self.net_line == "On" => t.say("SIM 1", &[]),
            "Connections" => t.say(self.net_line, &[]),
            "Bluetooth" if !self.bt.state.ready() => t.say("Off", &[]),
            "Bluetooth" if self.bt.state.paired() => t.say("On · {}", &[&self.bt_peer_name()]),
            "Bluetooth" => t.say("On", &[]),
            "Date & time" => match clock::get(self.now) {
                Some(now) => t = now.date(),
                None => t.say("Clock is not set", &[]),
            },
            "Language & input" => {
                let _ = t.write_str(self.languages.name(self.languages.index(self.language)));
                let input = sc_kernel::input::get();
                if let Some((method, _)) = input.name(input.method()) {
                    let _ = write!(t, " · {method}");
                }
            }
            "Security & memory" => match self.info.card {
                Some((_, Some(free))) if free >= 1 << 20 => t.say("{}.{} GB free", &[&(free >> 20), &((free & 0xfffff) * 10 >> 20)]),
                Some((_, Some(free))) => t.say("{} MB free", &[&(free / 1024)]),
                Some((total, None)) => t.say("Card of {} MB", &[&(total / 1024)]),
                None => t.say("No card", &[]),
            },
            "About phone" => {
                let _ = t.write_str(self.version);
            }
            _ => t = self.battery_note(),
        }
        t
    }

    pub(crate) fn group_screen(&mut self, root: Obj) {
        let g = &GROUPS[self.settings_sel];
        title(root, g.name);
        let l = self.make_list(root, TOP, LIST_H, row_h());
        let mut y = 0;
        for (i, &(ic, name)) in g.items.iter().enumerate() {
            if let Some(over) = heading_over(name) {
                // not half a heading at the end of the first page
                if y < LIST_H && y + HEADING + row_h() > LIST_H {
                    y = LIST_H;
                }
                heading(l, y + 4, over);
                y += HEADING;
            }
            let r = row(l, y, Some(ic), tr(name));
            y += row_h();
            if let Some(top) = top_layer(name) {
                row_icon(r, top, ink());
            }
            let no_engine = crate::wallpaper::styles() == 0;
            let mut size = Text::new();
            size.say("{} pt", &[&self.font_size]);
            let value = match name {
                "Wallpaper" if self.wallpaper_source.is_file() => self.wallpaper_name.as_str(),
                "Wallpaper" => tr(self.wallpaper_name.as_str()),
                "Wallpaper colours" | "Motion speed" if no_engine => tr("No extension"),
                "Wallpaper colours" => tr(COLORS[self.wallpaper_colors]),
                "Motion speed" => tr(SPEEDS[self.wallpaper_speed].0),
                "Theme" => tr(THEMES[theme_index()]),
                "Colour theme" => tr(HUES[hue()]),
                "Backlight time" => tr(BACKLIGHT_TIMES[self.backlight_time].1),
                "Font size" => size.as_str(),
                "Auto-lock" => tr(LOCK_TIMES[self.lock_time].1),
                "Colour mode" => self.color_mode.name(),
                "Screen picture" => tr(self.picture_name()),
                "Menu layout" => tr(MENU_LAYOUTS[self.menu_layout]),
                "Mobile network" => tr(self.net_line),
                "Language" => self.languages.name(self.languages.index(self.language)),
                "Profile" => tr(PROFILES[self.profile]),
                "Ringtone" => self.tone_name(0),
                "Message tone" => self.tone_name(1),
                "Power bank" if !self.power_bank_supported => tr("Not available yet"),
                _ => "",
            };
            match name {
                "Brightness" => {
                    let level = self.brightness as usize;
                    if !COMPACT {
                        r.texts_until(WIDE - 96);
                    }
                    let d = self.level_change(0, level);
                    // half as many on a small screen
                    for b in 0..pick(16, 8) {
                        let (b, level) = (b * pick(1, 2), level + COMPACT as usize);
                        segment_of(r.rect(WIDE - pick(92, 53) + b * 5 / pick(1, 2), (row_h() - 16) / 2, 4, 14), b, b / 2, level as i32, d);
                    }
                }
                "Moving wallpaper" if no_engine => row_value(r, tr("No extension"), true),
                "Moving wallpaper" => row_switch(r, self.wallpaper_moves),
                "Notices on the lock screen" => row_switch(r, self.lock_notices),
                "Power bank" if self.power_bank_supported => row_switch(r, self.power_bank),
                _ => row_value(r, value, name != "Power bank"),
            }
            self.rows[i] = Some(r);
        }
        self.count = g.items.len();
        softkeys(root, "Change", "Back");
    }

    /// Draw the page again after a change on it, where it was scrolled to.
    pub(crate) fn show_again<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        let scroll = self.scroll;
        self.show(ui, host, self.screen, self.sel);
        if let Some(l) = self.list {
            self.scroll = scroll;
            l.scroll_to(scroll, false);
        }
    }

    /// Where row `sel` of a page with headings begins, its heading included, and where it ends.
    pub(crate) fn group_span(&self) -> Option<(i32, i32)> {
        let name = GROUPS[self.settings_sel].items.get(self.sel)?.1;
        let (_, y, _, _) = self.rows[self.sel]?.geom();
        Some((y - 1 - if heading_over(name).is_some() { HEADING } else { 0 }, y - 1 + row_h()))
    }

    pub(crate) fn edit_alarm<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.enter_group(TIME, 1);
        self.alarm_edit = true;
        self.edit = clock::DateTime { hour: self.alarm_h, minute: self.alarm_m, ..clock::DEFAULT };
        self.field_fresh = true;
        self.show(ui, host, Screen::DateTime, 0)
    }

    /// OK on a group of the settings.
    pub(crate) fn open_group<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.settings_sel = self.sel;
        match GROUPS[self.sel].name {
            "Bluetooth" => self.show(ui, host, Screen::BtSettings, 0),
            "About phone" => self.show(ui, host, Screen::About, 0),
            "Battery" => self.show(ui, host, Screen::Battery, 0),
            _ => self.show(ui, host, Screen::Group, 0),
        }
    }

    /// Back from a page to the group it was opened from.
    pub(crate) fn show_group<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        if GROUPS[self.settings_sel].items.is_empty() {
            self.show(ui, host, Screen::Settings, self.settings_sel)
        } else {
            self.show(ui, host, Screen::Group, self.group_sel)
        }
    }

    /// For a page that can also be opened from outside Settings: where Back leads.
    pub(crate) fn enter_group(&mut self, group: usize, item: usize) {
        (self.settings_sel, self.group_sel) = (group, item);
    }

    pub(crate) fn on_mobile_network(&self) -> bool {
        self.screen == Screen::Group && self.settings_sel == CONNECTIONS
            && GROUPS[CONNECTIONS].items[self.sel].1 == "Mobile network"
    }

    pub(crate) fn sim_pin_screen(&self, root: Obj) {
        root.fill(deep(), 0).gradient(bg());
        let len = self.sim_pin.1;
        // the word stays until the next digit
        let wrong = self.net_line == "Wrong PIN" && len == 0;
        let glyph = root.rect(if FLAT { -60 } else { (WIDE - 48) / 2 }, pick(76, 34), 48, 48).fill(raised(), 24);
        glyph.icon(12, 12, if wrong { &icons::ALERT_24 } else { &icons::LOCK_24 }, if wrong { bad() } else { accent() });
        root.label(8, fit(138, 90, 40), WIDE - 16, Font::Headline, ink(), Align::Center, tr(if wrong { "Wrong PIN" } else { "Enter the PIN" }));
        let left = self.pin_tries as usize;
        let mut sub = Text::new();
        match left {
            1 => sub.say("Last try: unlock the SIM in another phone", &[]),
            _ if wrong => sub.say(crate::lang::plural(left, "{} try left", "{} tries left|few", "{} tries left"), &[&left]),
            _ => sub.say("SIM 1", &[]),
        }
        root.label(8, fit(160, 110, 62), WIDE - 16, Font::Caption, if wrong || left == 1 { bad() } else { ink2() }, Align::Center, sub.as_str());
        // a PIN has 4 to 8 digits: four places, and more as they are needed
        let places = len.max(4) as i32;
        let step = if places == 4 { 30 } else { pick(24, 20) };
        let row = root.rect(0, fit(186, 140, 94), WIDE, 22);
        for i in 0..places {
            let c = row.rect((WIDE - (places - 1) * step - 14) / 2 + i * step, 4, 14, 14);
            if (i as usize) < len {
                c.fill(accent(), 7);
            } else {
                c.fill(raised(), 7).border(if wrong { bad() } else { line() }, 1 + wrong as i32);
            }
        }
        if wrong && self.animate {
            row.shake(9, 320);
        }
        keys_action(root, "", "Enter", if len == 0 { "Cancel" } else { "Erase" });
    }

    pub(crate) fn sim_pin_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let (digits, len) = &mut self.sim_pin;
        match k {
            key::END | key::SOFT_R if k == key::END || *len == 0 => {
                self.show_group(ui, host);
                return Action::None;
            }
            key::SOFT_R => {
                *len -= 1;
                digits[*len] = 0;
            }
            key::OK | key::SOFT_L if *len >= 4 => {
                return Action::SubmitSimPin;
            }
            key::OK => {
                self.toast(ui, "A PIN has 4 to 8 digits");
                return Action::None;
            }
            k if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) && *len < digits.len() => {
                digits[*len] = b'0' + (k - key::DIGIT0) as u8;
                *len += 1;
            }
            _ => return Action::None,
        }
        self.show(ui, host, Screen::SimPin, 0);
        Action::None
    }

    pub(crate) fn group_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        use Screen::*;
        match k {
            key::UP => self.step(host, -1),
            key::DOWN => self.step(host, 1),
            key::SOFT_R => self.show(ui, host, Settings, self.settings_sel),
            key::LEFT | key::RIGHT => {
                let d = if k == key::LEFT { -1 } else { 1 };
                match GROUPS[self.settings_sel].items[self.sel].1 {
                    "Brightness" => self.brightness = (self.brightness as i32 + d).clamp(1, BRIGHTEST as i32) as u32,
                    _ => return Action::None,
                }
                self.show_again(ui, host)
            }
            key::OK | key::SOFT_L | key::CALL => {
                self.group_sel = self.sel;
                match GROUPS[self.settings_sel].items[self.sel].1 {
                    "Brightness" => self.show(ui, host, Brightness, 0),
                    "Screen picture" => self.show(ui, host, Picture, 0),
                    "Wallpaper" => self.show(ui, host, Wallpapers, self.wallpaper_sel),
                    "Wallpaper colours" | "Moving wallpaper" | "Motion speed" if crate::wallpaper::styles() == 0 => self.toast(ui, "Get the wallpapers in Caviar"),
                    "Wallpaper colours" => self.show(ui, host, WallpaperColors, self.wallpaper_colors),
                    "Theme" => self.show(ui, host, Theme, theme_index()),
                    "Colour theme" => self.show(ui, host, Hue, hue()),
                    "Font size" => self.show(ui, host, FontSize, (self.font_size - sc_nui::TEXT_SIZES.start()) as usize),
                    "Mixer" => self.show(ui, host, Mixer, 0),
                    "Profile" => self.show(ui, host, Profiles, self.profile),
                    "Ringtone" => return Action::Tones(0),
                    "Message tone" => return Action::Tones(1),
                    "Power bank" if self.power_bank_supported => self.power_bank_request = Some(!self.power_bank),
                    "Power bank" => self.toast(ui, "Not available yet"),
                    "USB storage" => return Action::UsbStorage,
                    "Mobile network" => return Action::Network,
                    "Set the clock" => {
                        self.edit = clock::get(self.now).unwrap_or(clock::DEFAULT);
                        self.field_fresh = true;
                        self.show(ui, host, DateTime, 0)
                    }
                    "Alarm" => self.edit_alarm(ui, host),
                    "Language" => self.show(ui, host, Language, self.languages.index(self.language)),
                    "Import contacts" => return Action::ImportContacts,
                    "Reset settings" => self.show(ui, host, Reset, 0),
                    // the rest change in place
                    name => {
                        match name {
                            "Backlight time" => self.backlight_time = (self.backlight_time + 1) % BACKLIGHT_TIMES.len(),
                            "Auto-lock" => self.lock_time = (self.lock_time + 1) % LOCK_TIMES.len(),
                            "Menu layout" => self.menu_layout = (self.menu_layout + 1) % MENU_LAYOUTS.len(),
                            "Notices on the lock screen" => self.lock_notices = !self.lock_notices,
                            "Moving wallpaper" => self.wallpaper_moves = !self.wallpaper_moves,
                            "Motion speed" => self.wallpaper_speed = (self.wallpaper_speed + 1) % SPEEDS.len(),
                            _ => {
                                self.color_mode = match self.color_mode {
                                    sc_hal::ColorMode::Rgb565 => sc_hal::ColorMode::Rgb666,
                                    sc_hal::ColorMode::Rgb666 => sc_hal::ColorMode::Rgb565,
                                }
                            }
                        }
                        self.show_again(ui, host)
                    }
                }
            }
            _ => {}
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_groups_are_where_the_constants_say() {
        assert_eq!((GROUPS[CONNECTIONS].name, GROUPS[TIME].name), ("Connections", "Date & time"));
        assert_eq!((GROUPS[SOUND].name, GROUPS[DISPLAY].name), ("Sound", "Display & theme"));
        assert_eq!((GROUPS[SOUND].items[0].1, GROUPS[SOUND].items[1].1, GROUPS[DISPLAY].items[2].1), ("Mixer", "Profile", "Brightness"));
        assert_eq!(GROUPS[CONNECTIONS].items[0].1, "Mobile network");
        assert_eq!(GROUPS[TIME].items[1].1, "Alarm");
    }
}
