//! Screens for making the phone yours: wallpaper, theme, font size, profiles, date and time, reset.
use crate::clock::{self, DateTime};
use crate::draw::*;
use crate::wallpaper::{BUILT_IN, MOUNTAINS};
use crate::{dial_char, Action, Host, Screen, Shell, FONT_SIZES, MENU_LAYOUTS, PROFILES};
use core::fmt::Write;
use sc_abi::key;
use sc_nui::{sym, Align, Font, Obj, Ui};

pub const PHONE_SETTINGS: [(Icon, &str); 6] = [
    (Icon::Sym(sym::EDIT), "Date & time"),
    (Icon::Grid, "Menu layout"),
    (Icon::People, "Import contacts"),
    (Icon::Sym(sym::TRASH), "Reset settings"),
    (Icon::Sym(sym::VOLUME), "Speaker"),
    (Icon::Info, "Language"),
];

impl Shell {
    /// Show `px` (a full-screen RGB565 frame) as the wallpaper candidate. The memory must stay valid and unchanged
    /// for as long as the preview is on screen.
    pub fn preview_wallpaper<H: Host>(&mut self, ui: &mut Ui, host: &H, px: &'static [u8]) {
        self.preview = px;
        self.show(ui, host, Screen::WallpaperPreview, 0);
    }

    /// Make `px` the wallpaper of the home and lock screens.
    pub fn set_wallpaper(&mut self, px: &'static [u8], name: &str) {
        self.wallpaper = px;
        self.wallpaper_name = Text::new();
        let _ = self.wallpaper_name.write_str(name);
    }

    pub fn wallpaper_failed(&mut self, ui: &Ui) {
        self.toast(ui, "Can't open this picture");
    }

    pub fn wallpaper_loading(&mut self, ui: &Ui) {
        self.toast(ui, "Loading...");
    }

    pub(crate) fn reset_settings(&mut self) {
        let fresh = Shell::new();
        self.brightness = fresh.brightness;
        self.volumes = fresh.volumes;
        self.profile = fresh.profile;
        self.backlight_time = fresh.backlight_time;
        self.lock_time = fresh.lock_time;
        self.font_size = 0;
        self.menu_layout = 0;
        self.speaker_off = false;
        self.saved_len = 0;
        self.alarm_on = false;
        set_theme(0);
        sc_nui::set_large_text(false);
        self.set_wallpaper(MOUNTAINS, BUILT_IN[0]);
        self.wallpaper_source = crate::settings::Source::NONE;
    }

    pub(crate) fn personal_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        use Screen::*;
        let ok = k == key::OK || k == key::SOFT_L || k == key::CALL;
        let back = k == key::SOFT_R;
        match self.screen {
            Wallpapers => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Display, 0),
                _ if ok => {
                    self.wallpaper_sel = self.sel;
                    return Action::PreviewWallpaper(self.sel);
                }
                _ => {}
            },
            WallpaperPreview => match k {
                key::LEFT | key::RIGHT => {
                    let n = BUILT_IN.len() + host.picture_count();
                    self.wallpaper_sel = (self.wallpaper_sel + if k == key::RIGHT { 1 } else { n - 1 }) % n;
                    return Action::PreviewWallpaper(self.wallpaper_sel);
                }
                _ if back => self.show(ui, host, Wallpapers, self.wallpaper_sel),
                _ if ok => return Action::SetWallpaper(self.wallpaper_sel),
                _ => {}
            },
            Theme => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Display, 1),
                _ if ok => {
                    set_theme(self.sel);
                    self.show(ui, host, Theme, self.sel)
                }
                _ => {}
            },
            FontSize => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Display, 4),
                _ if ok => {
                    self.font_size = self.sel;
                    sc_nui::set_large_text(self.sel == 1);
                    self.show(ui, host, FontSize, self.sel)
                }
                _ => {}
            },
            Profiles => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Settings, self.settings_sel),
                _ if ok => {
                    self.profile = self.sel;
                    self.show(ui, host, Profiles, self.sel)
                }
                _ => {}
            },
            PhoneSettings => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Settings, self.settings_sel),
                _ if ok => match PHONE_SETTINGS[self.sel].1 {
                    "Date & time" => {
                        self.edit = clock::get(self.now).unwrap_or(clock::DEFAULT);
                        self.field_fresh = true;
                        self.show(ui, host, DateTime, 0)
                    }
                    "Menu layout" => {
                        self.menu_layout = (self.menu_layout + 1) % MENU_LAYOUTS.len();
                        self.show(ui, host, PhoneSettings, self.sel)
                    }
                    "Import contacts" => return Action::ImportContacts,
                    "Speaker" => {
                        self.speaker_off = !self.speaker_off;
                        self.show(ui, host, PhoneSettings, self.sel)
                    }
                    "Language" => self.show(ui, host, Language, self.languages.index(self.language)),
                    _ => self.show(ui, host, Reset, 0),
                },
                _ => {}
            },
            Language => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, PhoneSettings, 5),
                _ if ok => return Action::SetLanguage(self.sel),
                _ => {}
            },
            Reset => match k {
                _ if back => self.show(ui, host, PhoneSettings, 3),
                _ if ok => {
                    self.reset_settings();
                    self.show(ui, host, PhoneSettings, 2);
                    self.toast(ui, "Settings were reset")
                }
                _ => {}
            },
            DateTime => match k {
                key::LEFT | key::RIGHT => {
                    self.field_fresh = true;
                    let n = if self.alarm_edit { 2 } else { 5 };
                    self.show(ui, host, DateTime, (self.sel + if k == key::RIGHT { 1 } else { n - 1 }) % n)
                }
                key::STAR if self.alarm_edit => {
                    self.alarm_edit = false;
                    self.alarm_on = false;
                    self.show(ui, host, Settings, 1);
                    self.toast(ui, "Alarm off")
                }
                _ if ok && self.alarm_edit => {
                    self.alarm_edit = false;
                    (self.alarm_h, self.alarm_m) = (self.edit.hour.min(23), self.edit.minute.min(59));
                    self.alarm_on = true;
                    self.alarm_last = None;
                    self.show(ui, host, Settings, 1);
                    self.toast(ui, "Alarm on")
                }
                _ if back && self.alarm_edit => {
                    self.alarm_edit = false;
                    self.show(ui, host, Settings, 1)
                }
                key::UP | key::DOWN => {
                    adjust(&mut self.edit, self.sel, k == key::UP);
                    self.field_fresh = true;
                    self.show(ui, host, DateTime, self.sel)
                }
                _ if back => self.show(ui, host, PhoneSettings, 0),
                _ if ok => {
                    let mut t = self.edit;
                    t.month = t.month.clamp(1, 12);
                    t.day = t.day.clamp(1, clock::days_in_month(t.year, t.month));
                    t.hour = t.hour.min(23);
                    t.minute = t.minute.min(59);
                    clock::set(t, self.now);
                    self.show(ui, host, PhoneSettings, 0);
                    self.toast(ui, "Clock set")
                }
                _ => {
                    if let Some(c @ b'0'..=b'9') = dial_char(k) {
                        type_digit(&mut self.edit, self.sel, (c - b'0') as u16, self.field_fresh);
                        self.field_fresh = false;
                        self.show(ui, host, DateTime, self.sel)
                    }
                }
            },
            _ => {}
        }
        Action::None
    }

    pub(crate) fn wallpapers<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Wallpaper");
        softkeys(root, "Preview", "Back");
        let l = self.make_list(root, 54, 234, 39);
        self.count = (BUILT_IN.len() + host.picture_count()).min(crate::MAX_ROWS);
        for i in 0..self.count {
            let r = l.rect(2, i as i32 * 39 + 1, 219, 36);
            icon(r, Icon::Sym(sym::IMAGE), 10, 7, if i < BUILT_IN.len() { TEXT } else { accent() });
            let name = wallpaper_name(host, i);
            r.label(44, 10, 168, Font::S14, TEXT, Align::Left, name).ellipsis(17);
            self.rows[i] = Some(r);
        }
    }

    pub(crate) fn wallpaper_preview<H: Host>(&mut self, root: Obj, host: &H) {
        root.image(240, 320, self.preview);
        let card = root.rect(14, 236, 212, 46).fill_opa(0x0c1626, 185, 10);
        card.label(8, 7, 196, Font::S14, TEXT, Align::Center, wallpaper_name(host, self.wallpaper_sel)).ellipsis(17);
        let mut t = Text::new();
        t.say("{}  {} of {}  {}", &[&sym::LEFT, &(self.wallpaper_sel + 1), &(BUILT_IN.len() + host.picture_count()), &sym::RIGHT]);
        card.label(0, 27, 212, Font::S12, SUB, Align::Center, t.as_str());
        self.clock_face(root);
        softkeys(root, "Set", "Back");
    }

    /// The big time and date of the home and lock screens.
    pub(crate) fn clock_face(&self, root: Obj) {
        match clock::get(self.now) {
            Some(t) => {
                root.label(0, 46, 240, Font::S48, TEXT, Align::Center, t.time(&mut [0; 5]));
                root.label(0, 104, 240, Font::S16, TEXT, Align::Center, t.date().as_str());
            }
            None => {
                root.label(0, 46, 240, Font::S48, TEXT, Align::Center, "--:--");
                root.label(0, 104, 240, Font::S12, TEXT, Align::Center, tr("Clock is not set"));
            }
        }
    }

    fn choices(&mut self, root: Obj, name: &str, items: &[&str], current: usize) {
        title(root, name);
        for (i, t) in items.iter().enumerate() {
            let y = 54 + i as i32 * 39;
            let r = root.rect(8, y, 224, 36);
            r.label(14, 10, 160, Font::S14, TEXT, Align::Left, tr(t));
            if i == current {
                r.label(186, 10, 24, Font::S14, accent(), Align::Right, sym::OK);
            }
            if i + 1 < items.len() {
                root.rect(18, y + 37, 206, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = items.len();
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn theme_screen(&mut self, root: Obj) {
        let names = THEMES.map(|t| t.name);
        self.choices(root, "Theme", &names, theme_index());
        for (i, t) in THEMES.iter().enumerate() {
            if let Some(r) = self.rows[i] {
                r.rect(160, 10, 16, 16).fill(t.accent, 8);
            }
        }
    }

    pub(crate) fn font_screen(&mut self, root: Obj) {
        self.choices(root, "Font size", &FONT_SIZES, self.font_size);
    }

    pub(crate) fn language_screen(&mut self, root: Obj) {
        let all = core::mem::take(&mut self.languages);
        let names: [&str; crate::lang::MAX + 1] = core::array::from_fn(|i| all.name(i));
        self.choices(root, "Language", &names[..all.count()], all.index(self.language));
        if all.count() == 1 {
            root.label(12, 110, 216, Font::S12, SUB, Align::Center, tr("Put language files (.lng) in the"));
            root.label(12, 126, 216, Font::S12, SUB, Align::Center, tr("lang folder on the memory card"));
        }
        self.languages = all;
    }

    pub(crate) fn profiles_screen(&mut self, root: Obj) {
        let names = PROFILES.map(|p| p.0);
        self.choices(root, "Profiles", &names, self.profile);
        root.label(12, 186, 216, Font::S12, SUB, Align::Center, tr("Each profile has its own volume."));
        root.label(12, 202, 216, Font::S12, SUB, Align::Center, tr("Change it in Settings > Sound."));
    }

    pub(crate) fn phone_settings(&mut self, root: Obj) {
        title(root, "Phone settings");
        for (i, (ic, t)) in PHONE_SETTINGS.into_iter().enumerate() {
            let y = 54 + i as i32 * 39;
            let r = root.rect(8, y, 224, 36);
            icon(r, ic, 10, 7, TEXT);
            r.label(44, 10, 150, Font::S14, TEXT, Align::Left, tr(t));
            if t == "Menu layout" {
                r.label(120, 11, 93, Font::S12, SUB, Align::Right, tr(MENU_LAYOUTS[self.menu_layout]));
            } else if t == "Speaker" {
                r.label(120, 11, 93, Font::S12, SUB, Align::Right, tr(if self.speaker_off { "Off" } else { "On" }));
            } else if t == "Language" {
                r.label(120, 11, 93, Font::S12, SUB, Align::Right, self.languages.name(self.languages.index(self.language)));
            } else {
                r.label(192, 11, 18, Font::S12, TEXT, Align::Right, sym::RIGHT);
            }
            self.rows[i] = Some(r);
        }
        self.count = PHONE_SETTINGS.len();
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn reset_screen(&mut self, root: Obj) {
        title(root, "Reset settings");
        for (i, t) in ["Put display, sound, profiles,", "theme and wallpaper back", "to their defaults?"].into_iter().enumerate() {
            root.label(10, 110 + i as i32 * 20, 220, Font::S14, TEXT, Align::Center, tr(t));
        }
        softkeys(root, "Reset", "Back");
    }

    pub(crate) fn date_time(&mut self, root: Obj) {
        title(root, if self.alarm_edit { "Alarm" } else { "Date & time" });
        let t = self.edit;
        // field: x, y, width, value, digits
        let fields: [(i32, i32, i32, u16, usize); 5] = [
            (48, 78, 66, t.hour as u16, 2),
            (126, 78, 66, t.minute as u16, 2),
            (20, 168, 52, t.day as u16, 2),
            (80, 168, 52, t.month as u16, 2),
            (140, 168, 80, t.year, 4),
        ];
        root.label(0, 58, 240, Font::S12, SUB, Align::Center, tr("Time"));
        if !self.alarm_edit {
            root.label(0, 148, 240, Font::S12, SUB, Align::Center, tr("Day   /   Month   /   Year"));
        }
        root.label(114, 88, 12, Font::S28, TEXT, Align::Center, ":");
        for (i, (x, y, w, v, digits)) in fields.into_iter().enumerate().take(if self.alarm_edit { 2 } else { 5 }) {
            let on = i == self.sel;
            let b = root.rect(x, y, w, 52).fill(if on { sel() } else { card() }, 10).border(accent(), on as i32);
            let mut s = Text::new();
            let _ = if digits == 4 { write!(s, "{v:04}") } else { write!(s, "{v:02}") };
            b.label(0, 10, w, Font::S28, TEXT, Align::Center, s.as_str());
        }
        if self.alarm_edit {
            root.label(0, 160, 240, Font::S12, SUB, Align::Center, tr(if self.alarm_on { "The alarm is on" } else { "The alarm is off" }));
            root.label(0, 200, 240, Font::S12, SUB, Align::Center, tr("* turns the alarm off"));
        }
        root.label(0, 244, 240, Font::S12, SUB, Align::Center, tr("Type, or use Up and Down"));
        root.label(0, 260, 240, Font::S12, SUB, Align::Center, tr("Left and Right change field"));
        softkeys(root, "Save", "Back");
    }
}

fn wallpaper_name<H: Host>(host: &H, i: usize) -> &str {
    match BUILT_IN.get(i) {
        Some(n) => tr(n),
        None => host.picture_name(i - BUILT_IN.len()),
    }
}

fn adjust(t: &mut DateTime, field: usize, up: bool) {
    let cycle = |v: u16, min: u16, max: u16| {
        let v = v.clamp(min, max);
        match up {
            true if v == max => min,
            true => v + 1,
            false if v == min => max,
            false => v - 1,
        }
    };
    match field {
        0 => t.hour = cycle(t.hour as u16, 0, 23) as u8,
        1 => t.minute = cycle(t.minute as u16, 0, 59) as u8,
        2 => t.day = cycle(t.day as u16, 1, clock::days_in_month(t.year, t.month.clamp(1, 12)) as u16) as u8,
        3 => t.month = cycle(t.month as u16, 1, 12) as u8,
        _ => t.year = cycle(t.year, 2000, 2099),
    }
}

/// Typing into a field shifts digits in from the right; the first digit after selecting the field replaces its value.
/// Out-of-range results are clamped when the clock is saved.
fn type_digit(t: &mut DateTime, field: usize, d: u16, fresh: bool) {
    let push = |v: u16| if fresh { d } else { (v % 10) * 10 + d };
    match field {
        0 => t.hour = push(t.hour as u16) as u8,
        1 => t.minute = push(t.minute as u16) as u8,
        2 => t.day = push(t.day as u16) as u8,
        3 => t.month = push(t.month as u16) as u8,
        _ => t.year = 2000 + push(t.year % 100),
    }
}
