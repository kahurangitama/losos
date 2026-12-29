//! Screens for making the phone yours: wallpaper, theme, font size, profiles, date and time, reset.
use crate::clock::{self, DateTime};
use crate::draw::*;
use crate::wallpaper::{self, swatch, Wallpaper, COLORS};
use crate::{dial_char, Action, Host, Screen, Shell, PROFILES};
use core::fmt::Write;
use sc_abi::key;
use sc_nui::{sym, Align, Font, Obj, Ui};

/// The selection rests this long before its tone is heard.
const TRY_MS: u32 = 500;

/// The name of a file without folder and end.
fn file_title(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |n| n.0)
}

impl Shell {
    /// Show `paper` as the wallpaper candidate. The memory of a picture must stay valid and unchanged
    /// for as long as the preview is on screen.
    pub fn preview_wallpaper<H: Host>(&mut self, ui: &mut Ui, host: &H, paper: Wallpaper) {
        self.preview = paper;
        self.show(ui, host, Screen::WallpaperPreview, 0);
    }

    /// Make `paper` the wallpaper of the home and lock screens.
    pub fn set_wallpaper(&mut self, paper: Wallpaper, name: &str) {
        self.wallpaper = paper;
        self.wallpaper_name = Text::new();
        let _ = self.wallpaper_name.write_str(name);
    }

    /// The style to keep repainting on the page that is shown.
    pub(crate) fn moving_wallpaper(&self) -> Option<usize> {
        let name = match self.screen() {
            _ if !self.wallpaper_moves || self.saves_power() || self.call_alive() => return None,
            Screen::Home | Screen::Lock => self.wallpaper_name.as_str(),
            Screen::WallpaperPreview => wallpaper::name(self.wallpaper_sel)?,
            _ => return None,
        };
        crate::wallpaper::style(name)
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
        self.mixer = fresh.mixer;
        self.profile = fresh.profile;
        self.backlight_time = fresh.backlight_time;
        self.lock_time = fresh.lock_time;
        self.font_size = fresh.font_size;
        (self.saving, self.saving_low, self.charge_limit) = (false, false, false);
        self.menu_layout = 0;
        self.speaker_off = false;
        self.picture = fresh.picture;
        self.wallpaper_moves = false;
        self.wallpaper_speed = 0;
        self.wallpaper_colors = 0;
        self.saved_len = 0;
        self.alarm_on = false;
        set_theme(0);
        set_hue(0);
        sc_nui::set_text_size(self.font_size);
        self.set_wallpaper(Wallpaper::PLAIN, wallpaper::DEFAULT_NAME);
        self.wallpaper_source = crate::settings::Source::NONE;
        self.ring_tones = [crate::settings::Source::NONE; 2];
        (self.vault, self.vault_gone) = (None, true);
    }

    pub(crate) fn personal_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        use Screen::*;
        let ok = k == key::OK || k == key::SOFT_L || k == key::CALL;
        let back = k == key::SOFT_R;
        match self.screen {
            Wallpapers => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show_group(ui, host),
                _ if ok => {
                    self.wallpaper_sel = self.sel;
                    return Action::PreviewWallpaper(self.sel);
                }
                _ => {}
            },
            WallpaperPreview => match k {
                key::LEFT | key::RIGHT => {
                    let n = wallpaper::count() + host.picture_count();
                    self.wallpaper_sel = (self.wallpaper_sel + if k == key::RIGHT { 1 } else { n - 1 }) % n;
                    return Action::PreviewWallpaper(self.wallpaper_sel);
                }
                _ if back => self.show(ui, host, Wallpapers, self.wallpaper_sel),
                _ if ok => return Action::SetWallpaper(self.wallpaper_sel),
                _ => {}
            },
            WallpaperColors => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show_group(ui, host),
                _ if ok => {
                    self.wallpaper_colors = self.sel;
                    self.show(ui, host, WallpaperColors, self.sel)
                }
                _ => {}
            },
            Theme => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show_group(ui, host),
                _ if ok => {
                    set_theme(self.sel);
                    self.show(ui, host, Theme, self.sel)
                }
                _ => {}
            },
            Hue => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show_group(ui, host),
                _ if ok => {
                    set_hue(self.sel);
                    self.show(ui, host, Hue, self.sel)
                }
                _ => {}
            },
            FontSize => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show_group(ui, host),
                _ if ok => {
                    self.font_size = sc_nui::TEXT_SIZES.start() + self.sel as u8;
                    sc_nui::set_text_size(self.font_size);
                    self.show(ui, host, FontSize, self.sel)
                }
                _ => {}
            },
            Tones => match k {
                key::UP | key::DOWN => {
                    self.step(host, if k == key::UP { -1 } else { 1 });
                    self.tone_try = Some((self.sel, self.now));
                }
                _ if back => {
                    self.tone_try = None;
                    self.show_group(ui, host)
                }
                _ if ok => {
                    self.ring_tones[self.tone_of] = match self.sel {
                        0 => crate::settings::Source::NONE,
                        i => crate::settings::Source::new(host.tone_path(i - 1)),
                    };
                    self.show_again(ui, host)
                }
                _ => {}
            },
            Profiles => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show_group(ui, host),
                _ if ok => {
                    self.profile = self.sel;
                    self.show(ui, host, Profiles, self.sel)
                }
                _ => {}
            },
            Language => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show_group(ui, host),
                _ if ok => return Action::SetLanguage(self.sel),
                _ => {}
            },
            Reset => match k {
                _ if back => self.show_group(ui, host),
                _ if ok => {
                    self.reset_settings();
                    self.show_group(ui, host);
                    self.toast(ui, "Settings were reset");
                    return Action::DefaultWallpaper;
                }
                _ => {}
            },
            DateTime => match k {
                key::LEFT | key::RIGHT => {
                    self.field_fresh = true;
                    settle(&mut self.edit, self.sel);
                    let n = if self.alarm_edit { 2 } else { 5 };
                    self.show(ui, host, DateTime, (self.sel + if k == key::RIGHT { 1 } else { n - 1 }) % n)
                }
                key::STAR if self.alarm_edit => {
                    self.alarm_edit = false;
                    self.alarm_on = false;
                    self.show_group(ui, host);
                    self.toast(ui, "Alarm off")
                }
                _ if ok && self.alarm_edit => {
                    self.alarm_edit = false;
                    (self.alarm_h, self.alarm_m) = (self.edit.hour, self.edit.minute);
                    self.alarm_on = true;
                    self.alarm_last = None;
                    self.show_group(ui, host);
                    self.toast(ui, "Alarm on")
                }
                _ if back && self.alarm_edit => {
                    self.alarm_edit = false;
                    self.show_group(ui, host)
                }
                key::UP | key::DOWN => {
                    adjust(&mut self.edit, self.sel, k == key::UP);
                    settle(&mut self.edit, self.sel);
                    self.field_fresh = true;
                    self.show(ui, host, DateTime, self.sel)
                }
                _ if back => self.show_group(ui, host),
                _ if ok => {
                    settle(&mut self.edit, YEAR);
                    clock::set(self.edit, self.now);
                    self.show_group(ui, host);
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
        let l = self.make_list(root, TOP, PAGE_H, row_h());
        self.count = (wallpaper::count() + host.picture_count()).min(crate::MAX_ROWS);
        for i in 0..self.count {
            let name = wallpaper_name(host, i);
            let r = row(l, i as i32 * row_h(), None, name);
            row_radio(r, name == tr(self.wallpaper_name.as_str()));
            self.rows[i] = Some(r);
        }
    }

    pub(crate) fn wallpaper_preview<H: Host>(&mut self, root: Obj, host: &H) {
        self.preview.show(root);
        let card = root.rect(14, fit(236, 138, 98), WIDE - 28, 46).fill_opa(0x0c1626, 185, 10);
        card.label(8, 7, WIDE - 44, Font::S14, ink(), Align::Center, wallpaper_name(host, self.wallpaper_sel)).ellipsis(17);
        let mut t = Text::new();
        t.say("{}  {} of {}  {}", &[&sym::LEFT, &(self.wallpaper_sel + 1), &(wallpaper::count() + host.picture_count()), &sym::RIGHT]);
        card.label(0, 27, WIDE - 28, Font::S12, ink2(), Align::Center, t.as_str());
        self.clock_face(root, -1, pick(34, 22));
        softkeys(root, "Set", "Back");
    }

    /// The big time and date of the home and lock screens.
    pub(crate) fn clock_face(&self, root: Obj, x: i32, y: i32) {
        if FLAT {
            // side by side: the time and, in two lines, the date
            let now = clock::get(self.now);
            let mut buf = [0; 5];
            let time = now.map_or("--:--", |t| t.time(&mut buf));
            let face = root.label(x + 4, y - 2, WIDE / 2, Font::Clock, ink(), Align::Center, time);
            if self.minute_new {
                face.hop(-10, 420, 0);
            }
            let date = now.map(|t| t.date());
            // the day of the week, and the date under it
            let (day, rest) = date.as_ref().map_or((tr("Clock is not set"), ""), |d| d.as_str().split_once(", ").unwrap_or((d.as_str(), "")));
            for (line, text) in [day, rest].into_iter().enumerate() {
                root.label(WIDE / 2 + 6, y + 6 + 16 * line as i32, WIDE / 2 - 10, Font::Caption, ink2(), Align::Left, text).ellipsis(14);
            }
            return;
        }
        match clock::get(self.now) {
            Some(t) => {
                let face = root.label(x, y, WIDE, Font::Clock, ink(), Align::Center, t.time(&mut [0; 5]));
                if self.minute_new {
                    face.hop(-10, 420, 0);
                }
                root.label(0, y + pick(46, 42), WIDE, Font::Caption, ink2(), Align::Center, t.date().as_str());
            }
            None => {
                root.label(x, y, WIDE, Font::Clock, ink(), Align::Center, "--:--");
                root.label(0, y + pick(46, 42), WIDE, Font::Caption, ink2(), Align::Center, tr("Clock is not set"));
            }
        }
    }

    fn choices(&mut self, root: Obj, name: &str, items: &[&str], current: usize) {
        title(root, name);
        let l = self.make_list(root, TOP, PAGE_H, row_h());
        for (i, t) in items.iter().enumerate() {
            let r = row(l, i as i32 * row_h(), None, tr(t));
            row_radio(r, i == current);
            self.rows[i] = Some(r);
        }
        self.count = items.len();
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn wallpaper_colors_screen(&mut self, root: Obj) {
        self.choices(root, "Wallpaper colours", &COLORS, self.wallpaper_colors);
        let Some(l) = self.list else { return };
        for i in 0..COLORS.len() {
            for (k, c) in swatch(i).into_iter().flatten().enumerate() {
                l.rect(WIDE - 104 + k as i32 * 16, i as i32 * row_h() + (row_h() - 12) / 2, 12, 12).fill(c, 3);
            }
        }
    }

    pub(crate) fn theme_screen(&mut self, root: Obj) {
        self.choices(root, "Theme", &THEMES, theme_index());
    }

    pub(crate) fn hue_screen(&mut self, root: Obj) {
        self.choices(root, "Colour theme", &HUES, hue());
        let Some(l) = self.list else { return };
        for i in 0..HUES.len() {
            let accent = with_hue(i, accent);
            l.rect(WIDE - 56, 1 + i as i32 * row_h() + (row_h() - 2 - 14) / 2, 14, 14).fill(accent, 7);
        }
    }

    pub(crate) fn font_screen(&mut self, root: Obj) {
        title(root, "Font size");
        let l = self.make_list(root, TOP, PAGE_H, row_h());
        for (i, px) in sc_nui::TEXT_SIZES.enumerate() {
            let r = l.rect(4, i as i32 * row_h() + 1, WIDE - 8, row_h() - 2);
            let mut t = Text::new();
            t.say("{} pt", &[&px]);
            // each in its own size
            r.label_of(6, (row_h() - 2 - px as i32 - 5) / 2, WIDE - 50, px, ink(), t.as_str());
            row_radio(r, px == self.font_size);
            self.rows[i] = Some(r);
        }
        self.count = sc_nui::TEXT_SIZES.count();
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn language_screen(&mut self, root: Obj) {
        let all = core::mem::take(&mut self.languages);
        let names: [&str; crate::lang::MAX + 1] = core::array::from_fn(|i| all.name(i));
        self.choices(root, "Language", &names[..all.count()], all.index(self.language));
        if all.count() == 1 {
            root.label(12, pick(110, 90), WIDE - 24, Font::S12, ink2(), Align::Center, tr("More languages are in Caviar"));
            root.label(12, pick(126, 106), WIDE - 24, Font::S12, ink2(), Align::Center, tr("under Extensions"));
        }
        self.languages = all;
    }

    /// Choose the tone for calls (0) or messages (1).
    pub(crate) fn choose_tone<H: Host>(&mut self, ui: &mut Ui, host: &H, of: usize) {
        (self.tone_of, self.tone_try) = (of, None);
        let now = self.ring_tones[of].as_str();
        let at = (0..host.tone_count().unwrap_or(0).min(crate::MAX_ROWS - 1)).find(|&i| host.tone_path(i) == now);
        self.show(ui, host, Screen::Tones, at.map_or(0, |i| i + 1));
    }

    /// The row whose tone is to be heard now: the selection has rested on it.
    pub(crate) fn tone_to_try(&mut self, now: u32) -> Option<usize> {
        let (row, since) = self.tone_try.filter(|_| self.screen == Screen::Tones)?;
        (now.wrapping_sub(since) >= TRY_MS).then(|| {
            self.tone_try = None;
            row
        })
    }

    pub(crate) fn tone_of(&self) -> usize {
        self.tone_of
    }

    /// As the user knows it.
    pub(crate) fn tone_name(&self, of: usize) -> &str {
        match self.ring_tones[of].as_str() {
            "" => tr("Built-in"),
            path => file_title(path),
        }
    }

    pub(crate) fn tones_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, ["Ringtone", "Message tone"][self.tone_of]);
        let l = self.make_list(root, TOP, PAGE_H, row_h());
        let files = host.tone_count();
        self.count = (1 + files.unwrap_or(0)).min(crate::MAX_ROWS);
        let now = self.ring_tones[self.tone_of];
        for i in 0..self.count {
            let path = if i == 0 { "" } else { host.tone_path(i - 1) };
            let r = row(l, i as i32 * row_h(), None, if i == 0 { tr("Built-in") } else { file_title(path) });
            row_radio(r, path == now.as_str());
            self.rows[i] = Some(r);
        }
        if self.count == 1 {
            let lines = if files.is_some() { ["Put MIDI files (.mid)", "on the memory card"] } else { ["For MIDI files get the", "synthesizer in Caviar"] };
            for (i, t) in lines.into_iter().enumerate() {
                root.label(12, pick(110, 90) + 16 * i as i32, WIDE - 24, Font::S12, ink2(), Align::Center, tr(t));
            }
        }
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn profiles_screen(&mut self, root: Obj) {
        self.choices(root, "Profiles", &PROFILES, self.profile);
        if COMPACT {
            return; // its rows fill the page
        }
        root.label(12, 186, WIDE - 24, Font::S12, ink2(), Align::Center, tr("For calls and messages; music keeps"));
        root.label(12, 202, WIDE - 24, Font::S12, ink2(), Align::Center, tr("the level it has in the mixer."));
    }

    pub(crate) fn reset_screen(&mut self, root: Obj) {
        title(root, "Reset settings");
        for (i, t) in ["Put display, sound, profiles,", "theme and wallpaper back", "to their defaults?"].into_iter().enumerate() {
            root.label(pick(10, 2), pick(110, 74) + i as i32 * 20, WIDE - pick(20, 4), if COMPACT { Font::S12 } else { Font::S14 }, ink(), Align::Center, tr(t));
        }
        softkeys(root, "Reset", "Back");
    }

    pub(crate) fn date_time(&mut self, root: Obj) {
        title(root, if self.alarm_edit { "Alarm" } else { "Date & time" });
        let t = self.edit;
        // field: x, y, width, value, digits
        let fields: [(i32, i32, i32, u16, usize); 5] = [
            (WIDE / 2 - pick(72, 58), fit(78, 54, 41), pick(66, 52), t.hour as u16, 2),
            (WIDE / 2 + 6, fit(78, 54, 41), pick(66, 52), t.minute as u16, 2),
            (fit(20, 8, 29), fit(168, 118, 80), pick(52, 42), t.day as u16, 2),
            (fit(80, 54, 75), fit(168, 118, 80), pick(52, 42), t.month as u16, 2),
            (fit(140, 100, 121), fit(168, 118, 80), pick(80, 63), t.year, 4),
        ];
        if !FLAT {
            root.label(0, pick(58, 38), WIDE, Font::S12, ink2(), Align::Center, tr("Time"));
        }
        if !self.alarm_edit && !FLAT {
            root.label(0, pick(148, 101), WIDE, Font::S12, ink2(), Align::Center, tr("Day   /   Month   /   Year"));
        }
        root.label(WIDE / 2 - 6, fit(88, 59, 42), 12, if FLAT { Font::Headline } else { Font::S28 }, ink(), Align::Center, ":");
        for (i, (x, y, w, v, digits)) in fields.into_iter().enumerate().take(if self.alarm_edit { 2 } else { 5 }) {
            let on = i == self.sel;
            let b = root.rect(x, y, w, fit(52, 42, 34)).fill(if on { sel() } else { card() }, 10).border(accent(), on as i32);
            let mut s = Text::new();
            let _ = if digits == 4 { write!(s, "{v:04}") } else { write!(s, "{v:02}") };
            b.label(0, fit(10, 5, 6), w, if FLAT { Font::Headline } else { Font::S28 }, ink(), Align::Center, s.as_str());
        }
        if self.alarm_edit {
            root.label(0, fit(160, 108, 82), WIDE, Font::S12, ink2(), Align::Center, tr(if self.alarm_on { "The alarm is on" } else { "The alarm is off" }));
            root.label(0, fit(200, 126, 98), WIDE, Font::S12, ink2(), Align::Center, tr("* turns the alarm off"));
        }
        root.label(0, fit(244, 162, 118), WIDE, Font::S12, ink2(), Align::Center, tr("Type, or use Up and Down"));
        root.label(0, fit(260, 175, 132), WIDE, Font::S12, ink2(), Align::Center, tr("Left and Right change field"));
        softkeys(root, "Save", "Back");
    }
}

fn wallpaper_name<H: Host>(host: &H, i: usize) -> &str {
    match wallpaper::name(i) {
        Some(n) => tr(n),
        None => host.picture_name(i - wallpaper::count()),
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

/// Field numbers of the Date & time editor; 0 and 1 are the hour and the minute.
const DAY: usize = 2;
const MONTH: usize = 3;
const YEAR: usize = 4;

/// Typing into a field shifts digits in from the right; the first digit after selecting the field, or one that would make
/// the value too large, starts it again. The day goes up to 31 here: the month may be chosen after it, see [`settle`].
fn type_digit(t: &mut DateTime, field: usize, d: u16, fresh: bool) {
    let push = |v: u16, max: u16| match (v % 10) * 10 + d {
        both if !fresh && both <= max => both,
        _ => d,
    };
    match field {
        0 => t.hour = push(t.hour as u16, 23) as u8,
        1 => t.minute = push(t.minute as u16, 59) as u8,
        DAY => t.day = push(t.day as u16, 31) as u8,
        MONTH => t.month = push(t.month as u16, 12) as u8,
        _ => t.year = 2000 + push(t.year % 100, 99),
    }
}

/// Make the date a real one when `field` is left: no day or month 0, and no 31 February once the month or the year is chosen.
fn settle(t: &mut DateTime, field: usize) {
    t.month = t.month.max(1);
    let last = if field == DAY { 31 } else { clock::days_in_month(t.year, t.month) };
    t.day = t.day.clamp(1, last);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(t: &mut DateTime, field: usize, digits: &[u16]) {
        for (i, d) in digits.iter().enumerate() {
            type_digit(t, field, *d, i == 0);
        }
    }

    #[test]
    fn typed_fields_stay_in_range() {
        for field in 0..=YEAR {
            for n in 0..1000u16 {
                let mut t = clock::DEFAULT;
                typed(&mut t, field, &[n / 100, n / 10 % 10, n % 10]);
                assert!(t.hour < 24 && t.minute < 60 && t.day <= 31 && t.month <= 12 && t.year < 2100, "{field} {n}");
                settle(&mut t, field);
                assert!(t.month >= 1 && (1..=clock::days_in_month(t.year, t.month)).contains(&t.day), "{field} {n}");
            }
        }
        let mut t = clock::DEFAULT;
        typed(&mut t, 0, &[2, 3]);
        typed(&mut t, 1, &[9, 9]);
        assert_eq!((t.hour, t.minute), (23, 9));
    }

    #[test]
    fn day_fits_the_month_and_the_year() {
        let mut t = DateTime { month: 2, ..clock::DEFAULT };
        typed(&mut t, DAY, &[3, 1]);
        settle(&mut t, DAY);
        assert_eq!(t.day, 31);
        typed(&mut t, MONTH, &[0, 3]);
        settle(&mut t, MONTH);
        assert_eq!((t.day, t.month), (31, 3));
        typed(&mut t, MONTH, &[0, 2]);
        typed(&mut t, YEAR, &[2, 0, 2, 8]);
        settle(&mut t, YEAR);
        assert_eq!((t.day, t.month, t.year), (29, 2, 2028));
    }
}
