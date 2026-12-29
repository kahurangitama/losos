//! Pages of the small design that are more than the large ones with other places: there is no room for all their parts, so the parts say
//! less, or say it only for what the keys act on.
use crate::clock;
use crate::draw::*;
use crate::home::{ALARM, BRIGHTNESS, MUSIC, POWER, RADIO, TILES, TODAY, VOLUME};
use crate::Shell;
use core::fmt::Write;
use sc_nui::{icons, Align, Font, Obj};

impl Shell {
    /// Left of Home: one thing a card, in three rows.
    pub(crate) fn widgets_screen(&mut self, root: Obj) {
        root.fill(deep(), 0).gradient(bg());
        let chosen = self.sel;
        const HIGH: i32 = fit(0, 52, 38);
        let half = (WIDE - 20) / 2;
        const X: i32 = fit(0, 7, 36);
        let card_at = |i: usize, (x, row, w): (i32, i32, i32), glyph: Icon, colors, name: &str| {
            let on = i == chosen;
            let c = root.rect(x, fit(0, 23, 22) + row * (HIGH + 4), w, HIGH).fill(if on { sel() } else { card() }, 8).border(if on { sel_line() } else { line() }, 1);
            tile(c, 5, fit(0, 3, 6), glyph, colors);
            if FLAT {
                return c; // the thing itself stands beside its sign
            }
            c.label(33, 7, w - 38, Font::Caption, if on { sel_sub() } else { ink2() }, Align::Left, tr(name)).ellipsis(16);
            c
        };
        let c = card_at(TODAY, (8, 0, WIDE - 16), &icons::CALENDAR_13, (0xff5969, 0xa62049), "TODAY");
        let date = clock::get(self.now).map(|t| t.date());
        c.label(X, fit(0, 29, 9), WIDE - 23 - X, Font::Body, ink(), Align::Left, date.as_ref().map_or(tr("Clock is not set"), |d| d.as_str())).ellipsis(18);
        let c = card_at(ALARM, (8, 1, half), &icons::ALARM_13, (0xffcb49, 0xbe7110), "ALARM");
        let mut time = Text::new();
        let _ = write!(time, "{:02}:{:02}", self.alarm_h, self.alarm_m);
        c.label(X, fit(0, 27, 7), half - 5 - X, Font::Headline, if self.alarm_on { ink() } else { ink3() }, Align::Left, time.as_str());
        let c = card_at(RADIO, (12 + half, 1, half), &icons::RADIO_13, (0xff8a38, 0xae3820), "RADIO");
        c.label(X, fit(0, 27, 7), half - 5 - X, Font::Headline, ink(), Align::Left, "FM");
        let c = card_at(MUSIC, (8, 2, WIDE - 16), &icons::NOTE_13, (0xff51be, 0x8e28a6), "MUSIC");
        c.label(X, fit(0, 29, 9), WIDE - 53 - X, Font::Body, ink(), Align::Left, tr("Nothing is playing")).ellipsis(18);
        icon(c.rect(WIDE - 47, fit(0, 14, 6), 24, 24).fill(fill(), 12), &icons::PLAY_12, 0, 0, WHITE);
        keys(root, "", "Open", "Contacts");
    }

    /// The panel above Home. The tiles are signs only; what the chosen one is, and how it stands, is said once under them.
    pub(crate) fn control_screen(&mut self, root: Obj) {
        let edge = |c: Obj, on: bool| c.fill(if on { sel() } else { card() }, 8).border(if on { sel_line() } else { line() }, 1);
        const COLS: i32 = if FLAT { 6 } else { 3 };
        let w = (WIDE - 16 - 4 * (COLS - 1)) / COLS;
        for (i, (ic, _)) in TILES.into_iter().enumerate() {
            let t = edge(root.rect(8 + i as i32 % COLS * (w + 4), 22 + i as i32 / COLS * 36, w, fit(0, 33, 31)), self.sel == i);
            let on = self.control_state(i).0;
            icon(t.rect((w - 26) / 2, fit(0, 3, 2), 24, 24).fill(if on { fill() } else { off() }, 12), ic, 0, 0, if on { WHITE } else { ink2() });
        }
        let mut t = Text::new();
        match self.sel {
            i @ 0..=5 => {
                let (on, state) = self.control_state(i);
                let _ = write!(t, "{} · ", tr(TILES[i].1));
                let _ = match i {
                    4 if on => write!(t, "{:02}:{:02}", self.alarm_h, self.alarm_m),
                    _ => t.write_str(state),
                };
            }
            BRIGHTNESS => t.say("Brightness", &[]),
            VOLUME => t.say("Volume", &[]),
            _ => {}
        }
        root.label(8, fit(0, 94, 54), WIDE - 16, Font::Body, ink(), Align::Center, t.as_str()).ellipsis(18);
        for (i, y, ic) in [(BRIGHTNESS, fit(0, 114, 73), &icons::BRIGHTNESS_12), (VOLUME, fit(0, 139, 98), &icons::VOLUME_12)] {
            let r = edge(root.rect(8, y, WIDE - 16, 23), self.sel == i);
            r.icon(6, 5, ic, accent());
            let level = if i == BRIGHTNESS { self.brightness as i32 } else { self.volume() as i32 };
            let d = self.level_change((i == VOLUME) as usize, level as usize);
            for b in 0..16 {
                // the louder, the higher
                let h = if i == BRIGHTNESS { 11 } else { 3 + b / 2 };
                segment_of(r.rect(26 + b * fit(0, 8, 10), 16 - h, fit(0, 6, 8), h), b, b / 2, level, d);
            }
        }
        let armed = self.power_off_armed;
        let r = edge(root.rect(8, fit(0, 164, 123), WIDE - 16, 23), self.sel == POWER);
        r.icon(6, 5, &icons::CLOSE_12, bad());
        r.label(26, 2, WIDE - 48, Font::Body, if armed { bad() } else { ink() }, Align::Left, tr(if armed { "Press OK again" } else { "Power off" })).ellipsis(18);
        let ok = match self.sel {
            POWER => "Power off",
            i if i >= BRIGHTNESS => "",
            i if self.control_state(i).0 => "Turn off",
            _ => "Turn on",
        };
        // the name of what OK does takes the whole width when it is a long one
        keys(root, if self.sel == POWER || !ok.is_empty() { "" } else { "Setup" }, ok, "Close");
    }
}

/// Three soft keys on 171 units. Each takes what its name needs, so OK is not always in the middle; if all of that is too much, the sides end
/// in dots.
pub(crate) fn soft_keys(root: Obj, left: &str, ok: &str, right: &str, under: u32, on: u32) {
    let of = |f, s: &str| if s.is_empty() { 0 } else { sc_nui::text_width(f, s.as_bytes()) + 1 };
    let (mut l, mut r) = (of(Font::SoftKey, left), of(Font::SoftKey, right));
    let wide = (of(Font::Pill, ok) + 11).min(100);
    const GAP: i32 = 3;
    let over = l + r + wide + 6 + 2 * GAP - WIDE;
    if over > 0 {
        // the longer side gives first
        let give = over.min((l - r).abs());
        if l > r { l -= give } else { r -= give }
        (l, r) = (l - (over - give + 1) / 2, r - (over - give + 1) / 2);
    }
    if l > 0 {
        root.label(3, BAR + 3, l, Font::SoftKey, ink(), Align::Left, left).ellipsis(16);
    }
    if r > 0 {
        root.label(WIDE - 3 - r, BAR + 3, r, Font::SoftKey, ink(), Align::Right, right).ellipsis(16);
    }
    let (from, to) = (3 + l + GAP, WIDE - 3 - r - GAP);
    // in the middle of the screen if it has room there
    let x = ((WIDE - wide) / 2).clamp(from, (to - wide).max(from));
    root.rect(x, BAR + 3, wide, 17).fill(under, 9).label(5, 2, wide - 9, Font::Pill, on, Align::Center, ok).ellipsis(14);
}
