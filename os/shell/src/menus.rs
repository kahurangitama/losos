//! Settings: the groups, sorted by purpose, and the pages of rows behind them.
use crate::clock;
use crate::draw::*;
use crate::wallpaper::{COLORS, SPEEDS};
use crate::{Action, Host, Screen, Shell, BACKLIGHT_TIMES, FONT_SIZES, LOCK_TIMES, MENU_LAYOUTS, PROFILES};
use sc_abi::key;
use sc_nui::{icons, Align, Font, Obj, Ui};

pub struct Group {
    icon: Icon,
    pub name: &'static str,
    /// Empty: the entry opens a page of its own.
    pub items: &'static [(Icon, &'static str)],
}

pub const CONNECTIONS: usize = 4;
pub const TIME: usize = 5;

pub static GROUPS: [Group; 9] = [
    Group { icon: &icons::PERSON_14, name: "Profiles", items: &[] },
    Group {
        icon: &icons::BRIGHTNESS_14,
        name: "Display",
        items: &[
            (&icons::BRIGHTNESS_14, "Brightness"),
            (&icons::CLOCK_14, "Backlight time"),
            (&icons::LOCK_14, "Auto-lock"),
            (&icons::CONTRAST_14, "Colour mode"),
        ],
    },
    Group {
        icon: &icons::PALETTE_14,
        name: "Appearance",
        items: &[
            (&icons::IMAGE_14, "Wallpaper"),
            (&icons::PALETTE_14, "Wallpaper colours"),
            (&icons::REFRESH_14, "Moving wallpaper"),
            (&icons::CLOCK_14, "Motion speed"),
            (&icons::MOON_14, "Theme"),
            (&icons::LANGUAGE_14, "Font size"),
            (&icons::GRID_14, "Menu layout"),
        ],
    },
    Group { icon: &icons::VOLUME_14, name: "Sound", items: &[(&icons::VOLUME_14, "Volume"), (&icons::EQUALIZER_14, "Speaker")] },
    Group {
        icon: &icons::TRANSFER_14,
        name: "Connections",
        items: &[(&icons::BLUETOOTH_14, "Bluetooth"), (&icons::STORAGE_14, "USB storage"), (&icons::DATA_14, "Mobile network")],
    },
    Group { icon: &icons::CLOCK_14, name: "Date & time", items: &[(&icons::CLOCK_14, "Set the clock"), (&icons::ALARM_14, "Alarm")] },
    Group { icon: &icons::LANGUAGE_14, name: "Language & input", items: &[(&icons::LANGUAGE_14, "Language")] },
    Group {
        icon: &icons::SETTINGS_14,
        name: "System",
        items: &[(&icons::USERS_14, "Import contacts"), (&icons::REFRESH_14, "Reset settings")],
    },
    Group { icon: &icons::INFO_14, name: "About phone", items: &[] },
];

impl Shell {
    pub(crate) fn settings(&mut self, root: Obj) {
        title(root, "Settings");
        let l = self.make_list(root, 42, 252, ROW);
        for (i, g) in GROUPS.iter().enumerate() {
            let r = row(l, i as i32 * ROW, Some(g.icon), tr(g.name));
            row_opens(r, false);
            self.rows[i] = Some(r);
        }
        self.count = GROUPS.len();
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn group_screen(&mut self, root: Obj) {
        let g = &GROUPS[self.settings_sel];
        title(root, g.name);
        for (i, &(ic, name)) in g.items.iter().enumerate() {
            let r = row(root, 42 + i as i32 * ROW, Some(ic), tr(name));
            let bars = match name {
                "Brightness" => Some(self.brightness as usize),
                "Volume" => Some(self.volumes[self.profile]),
                _ => None,
            };
            let value = match name {
                "Wallpaper" if self.wallpaper_source.is_file() => self.wallpaper_name.as_str(),
                "Wallpaper" => tr(self.wallpaper_name.as_str()),
                "Wallpaper colours" => tr(COLORS[self.wallpaper_colors]),
                "Motion speed" => tr(SPEEDS[self.wallpaper_speed].0),
                "Theme" => tr(THEMES[theme_index()]),
                "Backlight time" => tr(BACKLIGHT_TIMES[self.backlight_time].1),
                "Font size" => tr(FONT_SIZES[self.font_size]),
                "Auto-lock" => tr(LOCK_TIMES[self.lock_time].1),
                "Colour mode" => self.color_mode.name(),
                "Menu layout" => tr(MENU_LAYOUTS[self.menu_layout]),
                "Mobile network" => tr(self.net_line),
                "Language" => self.languages.name(self.languages.index(self.language)),
                _ => "",
            };
            let opens = !matches!(name, "Backlight time" | "Auto-lock" | "Menu layout" | "Colour mode" | "Speaker" | "Moving wallpaper" | "Motion speed");
            if let Some(n) = bars {
                let mut t = Text::new();
                t.say("{} of {}", &[&n, &8]);
                row_value(r, t.as_str(), true);
            } else if name == "Speaker" {
                row_switch(r, !self.speaker_off);
            } else if name == "Moving wallpaper" {
                row_switch(r, self.wallpaper_moves);
            } else {
                row_value(r, value, opens);
            }
            self.rows[i] = Some(r);
        }
        self.count = g.items.len();
        if g.name == "Sound" {
            let mut t = Text::new();
            t.say("Profile: {}", &[&tr(PROFILES[self.profile].0)]);
            root.label(12, 110, 216, Font::Caption, ink2(), Align::Center, t.as_str());
        }
        softkeys(root, "Select", "Back");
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
        title(root, self.net_line);
        let len = self.sim_pin.1;
        root.label(12, 75, 216, Font::Body, ink(), Align::Center, &"********"[..len]);
        softkeys(root, if len >= 4 { "OK" } else { "" }, if len == 0 { "Cancel" } else { "Delete" });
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
            key::OK | key::SOFT_L | key::CALL => {
                self.group_sel = self.sel;
                match GROUPS[self.settings_sel].items[self.sel].1 {
                    "Brightness" => self.show(ui, host, Brightness, 0),
                    "Wallpaper" => self.show(ui, host, Wallpapers, self.wallpaper_sel),
                    "Wallpaper colours" => self.show(ui, host, WallpaperColors, self.wallpaper_colors),
                    "Theme" => self.show(ui, host, Theme, theme_index()),
                    "Font size" => self.show(ui, host, FontSize, self.font_size),
                    "Volume" => self.show(ui, host, Volume, 0),
                    "Bluetooth" => self.show(ui, host, BtSettings, 0),
                    "USB storage" => return Action::UsbStorage,
                    "Mobile network" => return Action::Network,
                    "Set the clock" => {
                        self.edit = clock::get(self.now).unwrap_or(clock::DEFAULT);
                        self.field_fresh = true;
                        self.show(ui, host, DateTime, 0)
                    }
                    "Alarm" => {
                        self.alarm_edit = true;
                        self.edit = clock::DateTime { hour: self.alarm_h, minute: self.alarm_m, ..clock::DEFAULT };
                        self.field_fresh = true;
                        self.show(ui, host, DateTime, 0)
                    }
                    "Language" => self.show(ui, host, Language, self.languages.index(self.language)),
                    "Import contacts" => return Action::ImportContacts,
                    "Reset settings" => self.show(ui, host, Reset, 0),
                    // the rest change in place
                    name => {
                        match name {
                            "Backlight time" => self.backlight_time = (self.backlight_time + 1) % BACKLIGHT_TIMES.len(),
                            "Auto-lock" => self.lock_time = (self.lock_time + 1) % LOCK_TIMES.len(),
                            "Menu layout" => self.menu_layout = (self.menu_layout + 1) % MENU_LAYOUTS.len(),
                            "Speaker" => self.speaker_off = !self.speaker_off,
                            "Moving wallpaper" => self.wallpaper_moves = !self.wallpaper_moves,
                            "Motion speed" => self.wallpaper_speed = (self.wallpaper_speed + 1) % SPEEDS.len(),
                            _ => {
                                self.color_mode = match self.color_mode {
                                    sc_hal::ColorMode::Rgb565 => sc_hal::ColorMode::Rgb666,
                                    sc_hal::ColorMode::Rgb666 => sc_hal::ColorMode::Rgb565,
                                }
                            }
                        }
                        self.show(ui, host, Group, self.sel)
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
        assert_eq!(GROUPS[CONNECTIONS].items[1].1, "USB storage");
        assert_eq!(GROUPS[TIME].items[1].1, "Alarm");
        assert!(GROUPS.iter().all(|g| g.items.len() <= 8), "more do not fit on the page");
    }
}
