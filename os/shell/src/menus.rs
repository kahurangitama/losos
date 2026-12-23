//! Settings: the groups, sorted by purpose, and the pages of rows behind them.
use crate::clock;
use crate::draw::*;
use crate::{Action, Host, Screen, Shell, BACKLIGHT_TIMES, FONT_SIZES, LOCK_TIMES, MENU_LAYOUTS, PROFILES};
use sc_abi::key;
use sc_nui::{sym, Align, Font, Obj, Ui};

pub struct Group {
    icon: Icon,
    pub name: &'static str,
    /// Empty: the entry opens a page of its own.
    pub items: &'static [(Icon, &'static str)],
}

pub const CONNECTIONS: usize = 4;
pub const TIME: usize = 5;

pub const GROUPS: [Group; 9] = [
    Group { icon: Icon::Person, name: "Profiles", items: &[] },
    Group {
        icon: Icon::Sun,
        name: "Display",
        items: &[
            (Icon::Sun, "Brightness"),
            (Icon::Sym(sym::EYE), "Backlight time"),
            (Icon::Sym(sym::EYE_CLOSE), "Auto-lock"),
            (Icon::Sym(sym::IMAGE), "Colour mode"),
        ],
    },
    Group {
        icon: Icon::Sym(sym::IMAGE),
        name: "Appearance",
        items: &[
            (Icon::Sym(sym::IMAGE), "Wallpaper"),
            (Icon::Sym(sym::TINT), "Theme"),
            (Icon::Sym(sym::EDIT), "Font size"),
            (Icon::Grid, "Menu layout"),
        ],
    },
    Group { icon: Icon::Sym(sym::VOLUME), name: "Sound", items: &[(Icon::Sym(sym::AUDIO), "Volume"), (Icon::Sym(sym::VOLUME), "Speaker")] },
    Group {
        icon: Icon::Sym(sym::BLUETOOTH),
        name: "Connections",
        items: &[(Icon::Sym(sym::BLUETOOTH), "Bluetooth"), (Icon::Sym(sym::SD_CARD), "USB storage"), (Icon::Sym(sym::CALL), "Mobile network")],
    },
    Group { icon: Icon::Clock, name: "Date & time", items: &[(Icon::Clock, "Set the clock"), (Icon::Sym(sym::AUDIO), "Alarm")] },
    Group { icon: Icon::Sym(sym::EDIT), name: "Language & input", items: &[(Icon::Sym(sym::LIST), "Language")] },
    Group {
        icon: Icon::Sym(sym::SETTINGS),
        name: "System",
        items: &[(Icon::People, "Import contacts"), (Icon::Sym(sym::LOOP), "Tests"), (Icon::Sym(sym::TRASH), "Reset settings")],
    },
    Group { icon: Icon::Info, name: "About phone", items: &[] },
];

impl Shell {
    pub(crate) fn settings(&mut self, root: Obj) {
        title(root, "Settings");
        let l = self.make_list(root, 54, 234, 39);
        for (i, g) in GROUPS.iter().enumerate() {
            let r = l.rect(2, i as i32 * 39 + 1, 219, 36);
            icon(r, g.icon, 10, 7, TEXT);
            r.label(44, 10, 150, Font::S14, TEXT, Align::Left, tr(g.name));
            r.label(192, 11, 18, Font::S12, TEXT, Align::Right, sym::RIGHT);
            if i + 1 < GROUPS.len() {
                l.rect(14, i as i32 * 39 + 38, 196, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = GROUPS.len();
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn group_screen(&mut self, root: Obj) {
        let g = &GROUPS[self.settings_sel];
        title(root, g.name);
        for (i, &(ic, name)) in g.items.iter().enumerate() {
            let y = 54 + i as i32 * 39;
            let r = root.rect(8, y, 224, 36);
            icon(r, ic, 10, 7, TEXT);
            r.label(44, 10, 150, Font::S14, TEXT, Align::Left, tr(name));
            let bars = match name {
                "Brightness" => Some(self.brightness as usize),
                "Volume" => Some(self.volumes[self.profile]),
                _ => None,
            };
            let value = match name {
                "Wallpaper" if self.wallpaper_source.is_file() => self.wallpaper_name.as_str(),
                "Wallpaper" => tr(self.wallpaper_name.as_str()),
                "Theme" => tr(THEMES[theme_index()].name),
                "Backlight time" => tr(BACKLIGHT_TIMES[self.backlight_time].1),
                "Font size" => tr(FONT_SIZES[self.font_size]),
                "Auto-lock" => tr(LOCK_TIMES[self.lock_time].1),
                "Colour mode" => self.color_mode.name(),
                "Menu layout" => tr(MENU_LAYOUTS[self.menu_layout]),
                "Mobile network" => tr(self.net_line),
                "Speaker" => tr(if self.speaker_off { "Off" } else { "On" }),
                "Language" => self.languages.name(self.languages.index(self.language)),
                _ => "",
            };
            if let Some(n) = bars {
                for b in 0..8 {
                    r.rect(142 + b * 9, 13, 7, 10).fill(if (b as usize) < n { accent() } else { off() }, 2);
                }
            } else if value.is_empty() {
                r.label(192, 11, 18, Font::S12, TEXT, Align::Right, sym::RIGHT);
            } else {
                r.label(134, 11, 80, Font::S12, SUB, Align::Right, value).ellipsis(15);
            }
            if i + 1 < g.items.len() {
                root.rect(18, y + 37, 206, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = g.items.len();
        if g.name == "Sound" {
            let mut t = Text::new();
            t.say("Profile: {}", &[&tr(PROFILES[self.profile].0)]);
            root.label(12, 146, 216, Font::S12, SUB, Align::Center, t.as_str());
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
                    "Tests" => self.show(ui, host, Tests, 0),
                    "Reset settings" => self.show(ui, host, Reset, 0),
                    // the rest change in place
                    name => {
                        match name {
                            "Backlight time" => self.backlight_time = (self.backlight_time + 1) % BACKLIGHT_TIMES.len(),
                            "Auto-lock" => self.lock_time = (self.lock_time + 1) % LOCK_TIMES.len(),
                            "Menu layout" => self.menu_layout = (self.menu_layout + 1) % MENU_LAYOUTS.len(),
                            "Speaker" => self.speaker_off = !self.speaker_off,
                            _ => {
                                self.color_mode = match self.color_mode {
                                    sc_hal::ColorMode::Rgb565 => sc_hal::ColorMode::Rgb666,
                                    sc_hal::ColorMode::Rgb666 => sc_hal::ColorMode::Rgb565,
                                }
                            }
                        }
                        self.slide = 0;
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
        assert!(GROUPS.iter().all(|g| g.items.len() <= 6), "more do not fit on the page");
    }
}
