//! The call log (52:862): the list with its tabs, the search, the card of a number, options, totals. The calls are kept
//! by `calls.rs`.
use crate::calls::{Calls, Edit, Entry, Kind, MAX};
use crate::clock::{self, DateTime};
use crate::contacts::{upper, Contacts, Match};
use crate::draw::*;
use crate::lang::plural;
use crate::messages::same_number;
use crate::sms::{day, hour, who_is};
use crate::{dial_char, key, Action, Host, Screen, Shell, POOL};
use core::fmt::Write;
use sc_nui::{icons, text_width, Align, Font, Icon, Obj, Ui};

/// Height of a line with a date above a row.
const DATE: i32 = pick(20, 18);
/// The calls on the card of a number.
const PAST: (i32, i32) = (fit(158, 127, 112), BAR - fit(158, 127, 112));
/// Top and height of the list, of the found calls and of the calls to mark.
const LIST: (i32, i32) = (UNDER_TABS, BAR - UNDER_TABS);
const FOUND: (i32, i32) = (UNDER_FIELD, BAR - UNDER_FIELD);
const MARKS: (i32, i32) = (pick(68, 60), BAR - pick(68, 60));
/// Before what was found: call the typed number, keep it.
const OFFERS: usize = 2;
const TYPED: usize = 12;

/// Ready answers for someone who called.
const QUICK: [&str; 4] = ["I will call you back in 5 minutes", "I cannot talk now", "On my way, I will call later", "Write to me, please"];

#[derive(Clone, Copy, PartialEq)]
enum Do {
    Call,
    Quick,
    Change,
    Card,
    Save,
    Delete,
    Select,
    Clear,
    Times,
    Empty,
}

/// What the question on the screen is about.
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    /// The calls of the mask.
    Delete(u32),
    Reset,
}

pub(crate) struct Journal {
    /// All, missed, incoming, outgoing.
    tab: usize,
    /// The calls of each row.
    groups: [u32; MAX],
    /// The rows with a date above them.
    heads: u32,
    /// The selection and the scroll of the list while another screen is above it.
    at: (usize, i32),
    marks: u32,
    query: [u8; TYPED],
    query_len: usize,
    /// The number of the card.
    who: Text,
    /// The screen the options are above.
    under: Screen,
    ask: Ask,
    /// The calls on the card, and how far they are scrolled.
    past: Option<(Obj, i32)>,
    past_y: i32,
    /// The contact on the screen was opened from the card.
    pub(crate) left: bool,
}

impl Journal {
    pub(crate) const fn new() -> Self {
        Journal {
            tab: 0,
            groups: [0; MAX],
            heads: 0,
            at: (0, 0),
            marks: 0,
            query: [0; TYPED],
            query_len: 0,
            who: Text::new(),
            under: Screen::Calls,
            ask: Ask::Reset,
            past: None,
            past_y: 0,
            left: false,
        }
    }

    fn typed(&self) -> &str {
        core::str::from_utf8(&self.query[..self.query_len]).unwrap_or("")
    }

    /// A new call is the first of the list now.
    pub(crate) fn call_added(&mut self) {
        self.marks <<= 1;
        if let Ask::Delete(m) = &mut self.ask {
            *m <<= 1;
        }
    }
}

fn in_tab(tab: usize, kind: Kind) -> bool {
    match tab {
        0 => true,
        1 => kind.missed(),
        2 => matches!(kind, Kind::Answered | Kind::Declined),
        _ => kind == Kind::Ours,
    }
}

/// The calls of a tab, as a mask.
fn all_of(all: &Calls, tab: usize) -> u32 {
    all.iter().enumerate().filter(|(_, e)| in_tab(tab, e.kind)).fold(0, |m, (i, _)| m | 1 << i)
}

/// How many calls of a mask, and how long they were together.
fn sum(all: &Calls, mask: u32) -> (usize, u32) {
    let seconds = all.iter().enumerate().filter(|(i, _)| mask >> i & 1 != 0).map(|(_, e)| e.seconds as u32).sum();
    (mask.count_ones() as usize, seconds)
}

fn contact_of(contacts: &Contacts, number: &str) -> Option<usize> {
    (0..contacts.len()).find(|&i| !number.is_empty() && same_number(contacts.number(i), number))
}

fn find(contacts: &Contacts, number: &str, typed: &str) -> Option<Match> {
    if let Some(m) = contact_of(contacts, number).and_then(|i| contacts.find(i, typed.as_bytes())) {
        return Some(m);
    }
    number.find(typed).map(|at| Match::Number(at, typed.len()))
}

/// The same in small letters.
fn small(text: Text) -> Text {
    let mut t = Text::new();
    for c in text.as_str().chars() {
        let _ = t.write_char(crate::contacts::lower(c));
    }
    t
}

/// "4:12", "1:02:09"
fn length(seconds: u32) -> Text {
    let mut t = Text::new();
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let _ = if h > 0 { write!(t, "{h}:{m:02}:{s:02}") } else { write!(t, "{m}:{s:02}") };
    t
}

fn sign(kind: Kind, small: bool) -> (&'static Icon, u32) {
    match (kind, small) {
        (Kind::Ours, true) => (&icons::CALL_OUT_10, accent()),
        (Kind::Ours, _) => (&icons::CALL_OUT_14, accent()),
        (Kind::Answered | Kind::Declined, true) => (&icons::CALL_IN_10, info()),
        (Kind::Answered | Kind::Declined, _) => (&icons::CALL_IN_14, info()),
        (_, true) => (&icons::MISSED_10, bad()),
        _ => (&icons::MISSED_14, bad()),
    }
}

/// Under the name: whose number it is and how the call went.
fn how(known: bool, e: &Entry) -> Text {
    let mut t = Text::new();
    let _ = match (e.kind, e.seconds) {
        (Kind::Ours, 0) => t.write_str(tr("not answered")),
        (kind, seconds) => {
            let _ = t.write_str(if known { tr("mobile") } else { tr("unknown") });
            match (kind, seconds) {
                (Kind::Declined, _) => write!(t, " · {}", tr("declined")),
                (_, 0) => Ok(()),
                _ => write!(t, " · {}", length(seconds as u32).as_str()),
            }
        }
    };
    t
}

/// The network a Ukrainian number was given out by.
fn network(number: &str) -> Option<(&'static str, &str)> {
    let n = number.strip_prefix("+38").unwrap_or(number);
    let code = n.get(..3).filter(|_| n.len() == 10)?;
    let name = match code {
        "067" | "068" | "077" | "096" | "097" | "098" => tr("Kyivstar"),
        "050" | "066" | "075" | "095" | "099" => tr("Vodafone"),
        "063" | "073" | "093" => tr("lifecell"),
        _ => return None,
    };
    Some((name, code))
}

/// A name with the number of its calls after it.
#[allow(clippy::too_many_arguments)]
fn name_and_count(p: Obj, x: i32, y: i32, w: i32, font: Font, color: u32, name: &str, n: u32, quiet: u32) {
    let mut t = Text::new();
    if n > 1 {
        let _ = write!(t, " ({n})");
    }
    let room = w - text_width(font, t.as_str().as_bytes());
    let wide = text_width(font, name.as_bytes()).min(room);
    p.label(x, y, wide + 1, font, color, Align::Left, name).ellipsis(17);
    if n > 1 {
        p.label(x + wide, y, w - wide, font, quiet, Align::Left, t.as_str());
    }
}

/// An empty or a filled ring before a choice.
fn radio(p: Obj, x: i32, y: i32, on: bool) {
    let r = p.rect(x, y, 14, 14).fill_opa(0, 0, 7).border(if on { accent() } else { ink2() }, 1);
    if on {
        r.rect(3, 3, 6, 6).fill(accent(), 3);
    }
}

/// A pill with hints about keys: the sign of a key and what it does.
fn hints(root: Obj, x: i32, y: i32, w: i32, items: &[(i32, &str, &str)]) {
    let p = root.rect(x, y, w, 20).fill(card(), 9);
    for (at, sign, does) in items {
        key_chip(p, at - x, 2, false).label(0, 0, 14, Font::Caption, ink(), Align::Center, sign);
        p.label(at - x + 19, 3, w, Font::Caption, ink2(), Align::Left, does);
    }
}

impl Shell {
    /// The screen of the log that is on show or behind the options.
    fn log_base(&self) -> Screen {
        match self.screen {
            Screen::CallMenu | Screen::AskCalls | Screen::QuickSms | Screen::ClearCalls => self.journal.under,
            s => s,
        }
    }

    fn offers(&self) -> usize {
        if self.log_base() == Screen::Calls && self.journal.query_len > 0 { OFFERS } else { 0 }
    }

    pub(crate) fn lists_calls(&self) -> bool {
        matches!(self.screen, Screen::Calls | Screen::CallMarks)
    }

    /// Find the calls to show and put them into rows.
    fn list_calls(&mut self, all: &Calls, contacts: &Contacts) {
        let searching = self.offers() > 0;
        let together = !searching;
        let dated = !searching;
        self.journal.heads = 0;
        let mut n = 0;
        let mut last: Option<Entry> = None;
        for (i, e) in all.iter().enumerate() {
            let wanted = if searching { find(contacts, e.number, self.journal.typed()).is_some() } else { in_tab(self.journal.tab, e.kind) };
            if !wanted {
                continue;
            }
            if searching {
                // one row for a number
                let same = |m: &u32| all.get(m.trailing_zeros() as usize).is_some_and(|o| same_number(o.number, e.number));
                if let Some(m) = self.journal.groups[..n].iter_mut().find(|m| same(m)) {
                    *m |= 1 << i;
                    continue;
                }
            }
            if together && last.is_some_and(|l| l.repeats(&e)) {
                self.journal.groups[n - 1] |= 1 << i;
                continue;
            }
            if dated && e.time[1] != 0 && last.is_none_or(|l| l.time[..3] != e.time[..3]) {
                self.journal.heads |= 1 << n;
            }
            self.journal.groups[n] = 1 << i;
            n += 1;
            last = Some(e);
        }
        self.count = n + if searching { OFFERS } else { 0 };
    }

    /// The calls of row `i`.
    fn group(&self, i: usize) -> u32 {
        let first = self.offers();
        if i < first || i >= self.count { 0 } else { self.journal.groups[i - first] }
    }

    /// The date above row `i` included.
    fn call_top(&self, i: usize) -> i32 {
        let offers = self.offers();
        if i < offers {
            return i as i32 * row_h();
        }
        let i = i - offers;
        let heads = (self.journal.heads & ((1 << i) - 1)).count_ones() as i32;
        offers as i32 * row_h() + i as i32 * row2_h() + heads * DATE
    }

    fn has_date(&self, i: usize) -> bool {
        self.offers() == 0 && self.journal.heads >> i & 1 != 0
    }

    /// From where to where the list has to show the selected call.
    pub(crate) fn call_span(&self) -> Option<(i32, i32)> {
        let row = if self.sel < self.offers() { row_h() } else { row2_h() };
        let top = self.call_top(self.sel);
        matches!(self.log_base(), Screen::Calls | Screen::CallMarks).then_some((top, top + row + if self.has_date(self.sel) { DATE } else { 0 }))
    }

    fn call_rows<H: Host>(&mut self, root: Obj, host: &H, (y, h): (i32, i32)) {
        if self.count == 0 {
            return;
        }
        self.sel = self.sel.min(self.count - 1);
        let l = self.make_list(root, y, h, row2_h());
        l.resize(WIDE - 2, h);
        self.pool = POOL.min(self.count);
        let last = self.count - 1;
        let end = self.call_top(last) + if last < self.offers() { row_h() } else { row2_h() } + if self.has_date(last) { DATE } else { 0 };
        l.rect(0, end - 1, 1, 1);
        let first = self.sel.saturating_sub(self.pool / 2).min(self.count - self.pool);
        for i in first..first + self.pool {
            let slot = i % self.pool;
            self.rows[slot] = Some(l.rect(4, 0, WIDE - 12, row2_h() - 2));
            self.row_text[slot] = Some(l.rect(0, 0, WIDE - 20, DATE));
            self.place_call_row(host, i, slot);
        }
        self.scroll = self.journal.at.1.min(end - h).max(0);
        l.scroll_to(self.scroll, false);
    }

    /// Draw row `i` again if it is there.
    pub(crate) fn fill_call<H: Host>(&mut self, host: &H, i: usize) {
        let slot = i % self.pool;
        if self.shown[slot] == i {
            self.place_call_row(host, i, slot);
        }
    }

    /// Put item `i` of the list into a recycled row.
    pub(crate) fn place_call_row<H: Host>(&mut self, host: &H, i: usize, slot: usize) {
        self.shown[slot] = i;
        let (Some(r), Some(date), Some(all)) = (self.rows[slot], self.row_text[slot], host.calls()) else { return };
        let mut top = self.call_top(i);
        let offers = self.offers();
        r.clear();
        date.clear();
        date.set_y(top);
        let marks = self.log_base() == Screen::CallMarks;
        let wide = if offers > 0 || marks { WIDE - 8 } else { WIDE - 12 };
        if i < offers {
            r.set_y(top + 1);
            r.resize(wide, row_h() - 2);
            let (icon, color) = if i == 0 { (&icons::PHONE_14, good()) } else { (&icons::PLUS_14, accent()) };
            r.icon(6, 6, icon, color);
            let mut t = Text::new();
            if i == 0 {
                t.say("Dial {}…", &[&self.journal.typed()]);
            } else {
                let _ = t.write_str(tr("Save as a new number"));
            }
            r.label(28, 5, WIDE - 44, Font::Row, ink(), Align::Left, t.as_str()).ellipsis(17);
            return;
        }
        let group = self.group(i);
        let Some(e) = all.get(group.trailing_zeros() as usize) else { return };
        if self.has_date(i) {
            let t = clock::day_name(e.time, self.now);
            let mut capitals = Text::new();
            for c in t.as_str().chars() {
                let _ = capitals.write_char(upper(c));
            }
            date.label(10, 4, WIDE - 40, Font::Caption, info(), Align::Left, capitals.as_str());
            top += DATE;
        }
        r.set_y(top + 1);
        r.resize(wide, row2_h() - 2);
        let quiet = if i == self.sel { sel_sub() } else { ink2() };
        let contacts = host.contacts();
        let contact = contact_of(contacts, e.number);
        let missed = e.kind.missed();
        let color = if missed { bad() } else { ink() };
        let right = wide - 6;
        let time = |color| r.label(right - 60, 2, 60, Font::Caption, color, Align::Right, hour(e.time).as_str());
        let name = if e.number.is_empty() { None } else { Some(who_is(contacts, e.number)) };
        let name = name.as_ref().map_or(tr("Unknown number"), |t| t.as_str());
        let (icon, tint) = sign(e.kind, true);
        if marks {
            crate::sms::check_box(r, 6, mid2(14), group & !self.journal.marks == 0);
            name_and_count(r, 28, 1, fit(162, 88, 130), Font::Row, color, name, group.count_ones(), quiet);
            let x = sub_sign(r, 28, icon, tint);
            r.label(x, sub_y(), WIDE - 49 - x, Font::RowSub, quiet, Align::Left, how(contact.is_some(), &e).as_str()).ellipsis(14);
            time(if missed { bad() } else { quiet });
            return;
        }
        avatar(r, 4, mid2(24), 24, contact.map(|c| contacts.name(c)));
        time(if missed { bad() } else { quiet });
        if offers > 0 {
            let name = if contact.is_some() { name } else { tr("Unknown") };
            let part = find(contacts, e.number, self.journal.typed());
            let in_name = part.and_then(|m| if let Match::Name(a, n) = m { Some((a, n)) } else { None });
            let in_number = part.and_then(|m| if let Match::Number(a, n) = m { Some(part_in_groups(e.number, (a, n))) } else { None });
            marked(r, 36, 1, WIDE - 86, Font::Row, color, name, in_name);
            marked(r, 36, sub_y(), WIDE - 110, Font::RowSub, quiet, phone_number(e.number).as_str(), in_number);
            if e.time[1] != 0 && !COMPACT {
                r.label(right - 60, sub_y(), 60, Font::Caption, quiet, Align::Right, small(day(e.time, self.now)).as_str());
            }
            return;
        }
        name_and_count(r, 36, 1, fit(150, 80, 122), Font::Row, color, name, group.count_ones(), quiet);
        let x = sub_sign(r, 36, icon, tint);
        r.label(x, sub_y(), WIDE - pick(55, 20) - x, Font::RowSub, quiet, Align::Left, how(contact.is_some(), &e).as_str()).ellipsis(14);
        if !COMPACT {
            r.label(right - 60, sub_y(), 60, Font::Caption, quiet, Align::Right, "SIM 1");
        }
    }

    /// The log (52:927), one of its tabs (52:1033) or what was found in it (52:3022).
    pub(crate) fn calls_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let empty = Calls::new();
        let all = host.calls().unwrap_or(&empty);
        self.list_calls(all, host.contacts());
        let mut note = Text::new();
        if self.journal.query_len > 0 {
            title(root, "Search in the log");
            let n = self.count - OFFERS;
            note.say(plural(n, "{} match", "{} matches|few", "{} matches"), &[&n]);
            title_note(root, note.as_str());
            let f = root.rect(8, FIELD, WIDE - 16, FIELD_H).fill(raised(), 6).border(sel_line(), 1);
            f.icon(7, 7, &icons::SEARCH_12, ink2());
            f.label(25, 5, WIDE - 90, Font::Body, ink(), Align::Left, self.journal.typed());
            f.rect(25 + text_width(Font::Body, self.journal.typed().as_bytes()) + 1, 5, 1, 16).fill(accent2(), 0);
            mode_chip(f, WIDE - 23, 6, "123");
            self.call_rows(root, host, FOUND);
            keys(root, "Options", if self.sel == 1 { "Save" } else { "Dial" }, "Erase");
            return;
        }
        let tab = self.journal.tab;
        let new = all.missed();
        let (n, seconds) = sum(all, all_of(all, tab));
        match tab {
            0 => {
                title(root, "Call log");
                note.say(plural(n, "{} call", "{} calls|few", "{} calls"), &[&n]);
            }
            1 => {
                title(root, "Missed calls");
                if new > 0 {
                    note.say(plural(new, "{} unseen call", "{} unseen calls", "{} unseen calls"), &[&new]);
                } else {
                    let _ = note.write_str(tr("no new ones"));
                }
            }
            _ => {
                if tab == 2 {
                    title(root, "Incoming calls")
                } else {
                    title(root, "Outgoing calls")
                };
                let _ = write!(note, "{n} · {}", length(seconds).as_str());
            }
        }
        title_note(root, note.as_str());
        let names = [tr("All"), tr("Missed calls"), tr("Incoming calls"), tr("Outgoing calls")];
        let ends = chips(root, &names, tab);
        if ends[1] > 0 {
            badge(root, ends[1] - 9, pick(41, 35), new);
        }
        if self.count > 0 {
            let hint = tab == 1 && new > 0 && !COMPACT; // it is among the options too
            self.call_rows(root, host, (LIST.0, if hint { LIST.1 - 24 } else { LIST.1 }));
            if hint {
                let text = tr("mark all as seen");
                let w = text_width(Font::Caption, text.as_bytes()) + 40;
                hints(root, (WIDE - w) / 2, BAR - 22, w, &[((WIDE - w) / 2 + 10, "#", text)]);
            }
            keys(root, "Options", "Dial", "Back");
            return;
        }
        root.rect((WIDE - 48) / 2, fit(110, 66, 58), 48, 48).fill(raised(), 24).icon(12, 12, if tab == 1 { &icons::MISSED_24 } else { &icons::PHONE_24 }, accent());
        root.label(8, fit(172, 122, 110), WIDE - 16, if COMPACT { Font::Caption } else { Font::Body }, ink(), Align::Center, if tab == 1 { tr("No missed calls") } else { tr("No calls yet") }).ellipsis(14);
        if tab == 1 && !FLAT {
            root.label(pick(20, 8), fit(194, 142, 126), WIDE - pick(40, 16), Font::Caption, ink2(), Align::Center, tr("Everyone who called you got an answer.")).wrap();
        }
        keys(root, "", "Enter number", "Back");
    }

    /// Several calls are chosen (54:1141).
    pub(crate) fn call_marks_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let Some(all) = host.calls() else { return };
        self.list_calls(all, host.contacts());
        let chosen = (0..self.count).filter(|&i| self.group(i) & !self.journal.marks == 0).count();
        let mut t = Text::new();
        t.say("Chosen: {}", &[&chosen]);
        title_text(root, t.as_str());
        let mut t = Text::new();
        t.say("of {}", &[&self.count]);
        title_note(root, t.as_str());
        // the design also has "OK marks" here, but its OK deletes and the left key marks
        const X: i32 = pick(54, 19);
        hints(root, X, pick(46, 38), 132, &[(X + 10, "#", tr("all ·")), (X + 54, "*", tr("none"))]);
        self.call_rows(root, host, MARKS);
        let on = self.count > 0 && self.group(self.sel) & !self.journal.marks == 0;
        keys(root, if on { "Unmark" } else { "Mark" }, "Delete", "Cancel");
    }

    /// Everything about one number (52:3168, 53:863).
    pub(crate) fn call_card_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let Some(all) = host.calls() else { return };
        let number = self.journal.who;
        let number = number.as_str();
        let contacts = host.contacts();
        let contact = contact_of(contacts, number);
        match contact {
            Some(i) => {
                title_text(root, contacts.name(i));
                title_note(root, tr("contact"));
            }
            None => {
                title(root, "Unknown number");
            }
        }
        let c = root.rect(8, pick(46, 40), WIDE - 16, 40).fill(card(), 8).border(line(), 1);
        avatar(c, 7, 7, 24, contact.map(|i| contacts.name(i)));
        let grouped = phone_number(number);
        c.label(pick(39, 35), 3, WIDE - pick(62, 52), if NARROW { Font::Caption } else { Font::Body }, ink(), Align::Left, if number.is_empty() { tr("No number") } else { grouped.as_str() });
        let mut t = Text::new();
        match network(number) {
            Some((name, code)) if contact.is_none() => t.say("{}, by its code {}", &[&name, &code]),
            _ => {
                let _ = write!(t, "{} · SIM 1", tr("Mobile"));
            }
        }
        c.label(pick(39, 35), 20, WIDE - pick(62, 52), Font::Caption, ink2(), Align::Left, t.as_str()).ellipsis(14);
        let last = if contact.is_some() { (&icons::PERSON_14, info(), tr("Contact")) } else { (&icons::PLUS_14, info(), tr("Save")) };
        self.sel = self.sel.min(2);
        self.count = 3;
        let tiles = [(&icons::PHONE_14, good(), tr("Dial")), (&icons::MESSAGE_14, good(), tr("SMS")), last];
        for (n, ((x, w), (icon, color, name))) in if COMPACT { [(8, (WIDE - 24) / 3), (12 + (WIDE - 24) / 3, (WIDE - 24) / 3), (16 + 2 * ((WIDE - 24) / 3), (WIDE - 24) / 3)] } else { [(8, 71), (85, 70), (161, 71)] }.into_iter().zip(tiles).enumerate() {
            let on = self.sel == n;
            let b = root.rect(x, pick(92, 84), w, pick(40, 25)).fill(if on { sel() } else { card() }, 8).border(if on { sel_line() } else { line() }, 1);
            b.icon(w / 2 - 8, 4, icon, color);
            if COMPACT {
                continue; // the sign alone
            }
            b.label(0, 21, w - 2, Font::Caption, if on { ink() } else { ink2() }, Align::Center, name);
        }
        let of_this = |e: &Entry| if number.is_empty() { e.number.is_empty() } else { same_number(e.number, number) };
        let mask = all.iter().enumerate().filter(|(_, e)| of_this(e)).fold(0u32, |m, (i, _)| m | 1 << i);
        if !FLAT {
            root.label(10, pick(142, 111), WIDE - pick(120, 90), Font::Caption, info(), Align::Left, tr("HISTORY"));
        }
        let (n, seconds) = sum(all, mask);
        let lost = all.iter().filter(|e| of_this(e) && e.kind.missed()).count();
        let mut t = Text::new();
        if FLAT {
        } else if contact.is_none() && lost > 0 {
            t.say(plural(lost, "{} missed", "{} missed|few", "{} missed"), &[&lost]);
            root.label(pick(110, 70), pick(141, 111), WIDE - pick(120, 80), Font::Caption, bad(), Align::Right, t.as_str());
        } else {
            let _ = write!(t, "{n} · {}", length(seconds).as_str());
            root.label(pick(110, 70), pick(141, 111), WIDE - pick(120, 80), Font::Caption, ink2(), Align::Right, t.as_str());
        }
        let l = root.rect(0, PAST.0, WIDE - 2, PAST.1).scrollable();
        let n = n.min(POOL);
        for (row, i) in (0..MAX).filter(|i| mask >> i & 1 != 0).take(n).enumerate() {
            let Some(e) = all.get(i) else { continue };
            let y = row as i32 * ROW2;
            let (icon, color) = sign(e.kind, false);
            l.icon(10, y + 11, icon, color);
            let (name, color) = match e.kind {
                Kind::Ours => (tr("Outgoing"), ink()),
                Kind::Answered => (tr("Incoming"), ink()),
                Kind::Declined => (tr("Declined"), ink()),
                _ => (tr("Missed"), bad()),
            };
            l.label(32, y + 2, WIDE - pick(110, 84), Font::Body, color, Align::Left, name);
            let mut t = Text::new();
            if e.time[1] != 0 {
                let _ = write!(t, "{}, {} · ", clock::day_short(e.time, self.now).as_str(), hour(e.time).as_str());
            }
            let _ = t.write_str("SIM 1");
            l.label(32, y + 19, WIDE - 50, Font::Caption, ink2(), Align::Left, t.as_str()).ellipsis(14);
            if e.seconds > 0 {
                let mut t = length(e.seconds as u32);
                if e.seconds < 60 {
                    t = Text::new();
                    t.say("{} s", &[&e.seconds]);
                }
                l.label(WIDE - 80, y + 3, 70, Font::Caption, ink2(), Align::Right, t.as_str());
            }
        }
        if contact.is_none() && n < 3 && !COMPACT {
            root.label(10, PAST.0 + 4 + n as i32 * ROW2, WIDE - 20, Font::Caption, ink2(), Align::Left, tr("On the right: how long the call was"));
        }
        let hidden = (n as i32 * ROW2 - PAST.1).max(0);
        self.journal.past_y = self.journal.past_y.min(hidden);
        l.scroll_to(self.journal.past_y, false);
        self.journal.past = Some((l, hidden));
        match self.sel {
            2 if contact.is_none() => keys_action(root, "Options", "Save", "Back"),
            0 => keys(root, "Options", "Dial", "Back"),
            _ => keys(root, "Options", "Select", "Back"),
        }
    }

    /// Draw the screen that the options or the question are above.
    fn call_behind<H: Host>(&mut self, root: Obj, host: &H) {
        let sel = self.sel;
        match self.journal.under {
            Screen::CallCard => {
                self.sel = self.journal.at.0;
                self.call_card_screen(root, host);
                self.count = 0;
            }
            Screen::Dial => {
                self.sel = 0;
                self.dial(root, host)
            }
            Screen::CallMarks => {
                self.sel = self.journal.at.0;
                self.call_marks_screen(root, host)
            }
            Screen::CallTimes => self.call_times_screen(root, host),
            _ => {
                self.sel = self.journal.at.0;
                self.calls_screen(root, host)
            }
        }
        self.behind(root);
        self.sel = sel;
    }

    /// The calls that are chosen: those of the row, or all of the card.
    fn chosen<H: Host>(&self, host: &H) -> u32 {
        let Some(all) = host.calls() else { return 0 };
        match self.journal.under {
            Screen::CallCard => {
                let who = self.journal.who.as_str();
                all.iter().enumerate().filter(|(_, e)| if who.is_empty() { e.number.is_empty() } else { same_number(e.number, who) }).fold(0, |m, (i, _)| m | 1 << i)
            }
            Screen::CallMarks => self.journal.marks,
            _ => self.journal.at.0.checked_sub(if self.journal.query_len > 0 { OFFERS } else { 0 }).and_then(|i| self.journal.groups.get(i)).copied().unwrap_or(0),
        }
    }

    fn call_ops<H: Host>(&self, host: &H) -> &'static [Do] {
        use Do::*;
        let known = contact_of(host.contacts(), self.journal.who.as_str()).is_some();
        match self.journal.under {
            Screen::Dial if self.number_len == 0 => &[Times],
            Screen::Dial => &[Call, Quick, Save, Empty],
            Screen::CallCard if known => &[Call, Quick, Change, Card, Delete],
            Screen::CallCard => &[Call, Quick, Change, Save, Delete],
            // one of the offers above what was found
            _ if self.chosen(host) == 0 => &[Call, Save],
            _ => &[Call, Quick, Change, Card, Delete, Select, Clear, Times],
        }
    }

    /// 54:863
    pub(crate) fn call_menu_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.call_behind(root, host);
        let known = contact_of(host.contacts(), self.journal.who.as_str()).is_some();
        let ops = self.call_ops(host);
        let mut items = [("", ""); 8];
        for (item, op) in items.iter_mut().zip(ops) {
            item.0 = match op {
                Do::Call => tr("Call the number"),
                Do::Quick => tr("Send SMS"),
                Do::Change => tr("Change the number and dial"),
                Do::Card if known => tr("Open the contact"),
                Do::Card => tr("Open the number"),
                Do::Save => tr("Save the number"),
                Do::Delete => tr("Delete entry"),
                Do::Select => tr("Select several"),
                Do::Clear => tr("Clear the log"),
                Do::Times => tr("Call duration"),
                Do::Empty => tr("Erase all"),
            };
        }
        self.options(root, (224, 210), "", &items[..ops.len()]);
    }

    /// 53:1314
    pub(crate) fn quick_sms_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.call_behind(root, host);
        let mut t = Text::new();
        t.say("SMS to: {}", &[&who_is(host.contacts(), self.journal.who.as_str()).as_str()]);
        let mut items = [(tr("Write your own…"), tr("in SMS")); QUICK.len() + 1];
        for (item, text) in items.iter_mut().zip(QUICK) {
            *item = (tr(text), "");
        }
        self.options_box(root, (224, 210), t.as_str(), &items);
        if self.sel < QUICK.len() {
            keys_action(root, "", "Send", "Close");
        } else {
            keys(root, "", "Select", "Close");
        }
    }

    /// 54:1021
    pub(crate) fn ask_calls_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.call_behind(root, host);
        let mut t = Text::new();
        let Ask::Delete(mask) = self.journal.ask else {
            let _ = t.write_str(tr("The calls in the log stay."));
            return self.question_at(root, 110, "Reset the counters?", t.as_str(), "Reset");
        };
        let n = mask.count_ones() as usize;
        let first = host.calls().and_then(|c| c.get(mask.trailing_zeros() as usize));
        match first {
            Some(e) if self.journal.under != Screen::CallMarks => {
                let name = who_is(host.contacts(), e.number);
                let _ = t.write_str(if e.number.is_empty() { tr("Unknown number") } else { name.as_str() });
                let _ = t.write_str(", ");
                let mut count = Text::new();
                if e.kind.missed() && self.journal.under != Screen::CallCard {
                    count.say(plural(n, "{} missed", "{} missed|few", "{} missed"), &[&n]);
                } else {
                    count.say(plural(n, "{} call", "{} calls|few", "{} calls"), &[&n]);
                }
                let _ = t.write_str(count.as_str());
                if self.journal.under == Screen::Calls && self.journal.query_len == 0 && e.time[1] != 0 {
                    let mut at = Text::new();
                    at.say("{} at {}", &[&small(clock::day_short(e.time, self.now)).as_str(), &hour(e.time).as_str()]);
                    let _ = write!(t, ", {}", at.as_str());
                }
                let _ = t.write_str(". ");
                if contact_of(host.contacts(), e.number).is_some() {
                    let _ = t.write_str(tr("The contact stays."));
                }
            }
            _ => t.say(plural(n, "{} call", "{} calls|few", "{} calls"), &[&n]),
        }
        self.question_at(root, 110, if n == 1 || self.journal.under == Screen::Calls { "Delete the entry?" } else { "Delete the entries?" }, t.as_str(), "Delete");
    }

    /// 54:1232
    pub(crate) fn clear_calls_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.call_behind(root, host);
        let Some(all) = host.calls() else { return };
        let b = root.rect(pick(14, 8), fit(79, 42, 22), WIDE - pick(28, 16), fit(178, 144, 125)).fill(card(), 12).border(bad(), 1);
        b.label(pick(7, 2), fit(11, 8, 1), WIDE - pick(44, 22), Font::Headline, ink(), Align::Center, tr("Clear the log?")).ellipsis(20);
        if !COMPACT {
            b.label(5, 31, WIDE - 40, Font::Caption, ink2(), Align::Center, tr("The duration counters stay as they are."));
        }
        self.sel = self.sel.min(3);
        self.count = 4;
        for (i, name) in [tr("All calls"), tr("Missed calls"), tr("Incoming calls"), tr("Outgoing calls")].into_iter().enumerate() {
            let r = b.rect(5, fit(56, 34, 22) + i as i32 * fit(28, 26, 25), WIDE - pick(40, 28), pick(26, 24));
            radio(r, 8, pick(6, 4), i == self.sel);
            let mut t = Text::new();
            let _ = write!(t, "{name} ({})", all_of(all, i).count_ones());
            r.label(28, pick(5, 2), WIDE - pick(80, 60), Font::Body, ink(), Align::Left, t.as_str());
            self.rows[i] = Some(r);
        }
        keys_danger(root, "", "Clear", "Cancel");
        self.dialog = Some(b);
    }

    /// 54:1357
    pub(crate) fn call_times_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let empty = Calls::new();
        let all = host.calls().unwrap_or(&empty);
        let t = all.totals();
        title(root, "Call duration");
        if !COMPACT {
            chips(root, &["SIM 1"], 0);
        }
        let total = t.seconds[0].saturating_add(t.seconds[1]);
        let percent = |n: u32| if total == 0 { 0 } else { ((n as u64 * 100 + total as u64 / 2) / total as u64) as i32 };
        // off a lying screen: there the sum stands in one line
        let c = root.rect(8, fit(68, 41, 400), WIDE - 16, 72).fill(card(), 8).border(line(), 1);
        let mut s = Text::new();
        if t.since[1] == 0 {
            let _ = s.write_str(tr("In all"));
        } else {
            let since = DateTime { year: 2000 + t.since[0] as u16, month: t.since[1], day: t.since[2], ..clock::DEFAULT };
            s.say("In all since {}", &[&since.day_month().as_str()]);
        }
        c.label(9, 7, WIDE - 94, Font::Caption, ink2(), Align::Left, s.as_str()).ellipsis(14);
        let full = |n: u32| {
            let mut t = Text::new();
            let _ = write!(t, "{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60);
            t
        };
        if FLAT {
            root.label(10, 41, WIDE - 90, Font::Caption, ink2(), Align::Left, s.as_str()).ellipsis(14);
            root.label(WIDE - 90, 39, 80, Font::Body, ink(), Align::Right, full(total).as_str());
        }
        c.label(9, pick(23, 26), WIDE - 94, if COMPACT { Font::Headline } else { Font::DisplayTitle }, ink(), Align::Left, full(total).as_str());
        c.label(9, 51, WIDE - 94, Font::Caption, ink2(), Align::Left, tr("h : min : s"));
        let out = percent(t.seconds[0]);
        let mut s = Text::new();
        let _ = write!(s, "{out}%");
        c.ring(WIDE - 81, 9, 52, 5, out, [accent(), raised(), card()]).label(0, 19, 52, Font::Caption, ink(), Align::Center, s.as_str());
        let last = all.iter().find(|e| e.seconds > 0);
        let mut about = Text::new();
        let _ = match last {
            Some(e) => write!(about, "{}, {}", who_is(host.contacts(), e.number).as_str(), hour(e.time).as_str()),
            None => about.write_str(tr("No calls yet")),
        };
        let part = |n: u32, seconds: u32| {
            let mut t = Text::new();
            t.say(plural(n as usize, "{} call", "{} calls|few", "{} calls"), &[&n]);
            let _ = write!(t, ", {}%", percent(seconds));
            t
        };
        let mut missed = Text::new();
        let _ = write!(missed, "{}", t.calls[2]);
        let mut none = Text::new();
        let _ = none.write_str(tr("without duration"));
        let rows = [
            (&icons::CALL_OUT_14, accent(), tr("Outgoing calls"), part(t.calls[0], t.seconds[0]), full(t.seconds[0]), ink()),
            (&icons::CALL_IN_14, info(), tr("Incoming calls"), part(t.calls[1], t.seconds[1]), full(t.seconds[1]), ink()),
            (&icons::CLOCK_14, warn(), tr("Last call"), about, length(last.map_or(0, |e| e.seconds as u32)), ink()),
            (&icons::MISSED_14, bad(), tr("Missed calls"), none, missed, bad()),
        ];
        for (i, (icon, color, name, note, value, tint)) in rows.iter().enumerate() {
            if COMPACT {
                let y = fit(0, 117, 62) + i as i32 * fit(0, 18, 21);
                root.icon(10, y + 2, icon, *color);
                root.label(32, y, WIDE - 90, Font::Body, ink(), Align::Left, name).ellipsis(18);
                root.label(WIDE - 90, y + 1, 80, Font::Caption, *tint, Align::Right, value.as_str());
                continue;
            }
            let y = 146 + i as i32 * ROW2;
            root.icon(10, y + 11, icon, *color);
            root.label(32, y + 2, WIDE - 110, Font::Body, ink(), Align::Left, name);
            root.label(32, y + 19, WIDE - 50, Font::Caption, ink2(), Align::Left, note.as_str()).ellipsis(14);
            root.label(WIDE - 90, y + 3, 80, Font::Caption, *tint, Align::Right, value.as_str());
        }
        keys(root, "Reset", "", "Back");
    }

    /// The missed calls, open on Home (52:864).
    pub(crate) fn missed_on_home<H: Host>(&mut self, root: Obj, host: &H) {
        let Some(all) = host.calls() else { return };
        let n = all.missed();
        let c = root.rect(8, fit(100, 80, 63), WIDE - 16, fit(148, 108, 84)).fill(card(), 8).border(line(), 1);
        c.icon(7, 8, &icons::MISSED_12, bad());
        let mut t = Text::new();
        t.say(plural(n, "{} call you missed", "{} calls you missed|few", "{} calls you missed"), &[&n]);
        c.label(25, 5, WIDE - 90, Font::Body, ink(), Align::Left, t.as_str()).ellipsis(17);
        let new = |e: &Entry| e.kind == Kind::New;
        if let Some(e) = all.iter().find(new) {
            c.label(WIDE - 85, 6, 60, Font::Caption, ink2(), Align::Right, hour(e.time).as_str());
        }
        let mut before: Option<Entry> = None;
        let mut row = 0;
        for e in all.iter().filter(new) {
            if before.is_some_and(|b| b.repeats(&e)) {
                continue;
            }
            before = Some(e);
            if row == if FLAT { 1 } else { 2 } {
                break;
            }
            let many = all.iter().filter(|o| new(o) && (o.repeats(&e) || *o == e)).count() as u32;
            let on = row == 0;
            let r = c.rect(3, pick(30, 28) + row * pick(ROW2, 38), WIDE - 24, pick(ROW2 - 2, 36));
            if on {
                r.fill(sel(), 6).border(sel_line(), 1);
            }
            let (d, quiet) = if on { (1, sel_sub()) } else { (0, ink2()) };
            let contact = contact_of(host.contacts(), e.number);
            avatar(r, 4 - d, 5 - d, 24, contact.map(|i| host.contacts().name(i)));
            r.label(WIDE - 90 - d, 2 - d, 60, Font::Caption, bad(), Align::Right, hour(e.time).as_str());
            if !COMPACT {
                r.label(WIDE - 90 - d, 18 - d, 60, Font::Caption, quiet, Align::Right, "SIM 1");
            }
            let name = who_is(host.contacts(), e.number);
            name_and_count(r, 36 - d, 1 - d, fit(138, 68, 105), Font::Body, bad(), if e.number.is_empty() { tr("Unknown number") } else { name.as_str() }, many, quiet);
            r.icon(36 - d, 20 - d, &icons::MISSED_10, bad());
            r.label(49 - d, 18 - d, WIDE - pick(120, 80), Font::Caption, quiet, Align::Left, if contact.is_some() { tr("mobile") } else { tr("unknown number") }).ellipsis(14);
            row += 1;
        }
        if COMPACT {
            return;
        }
        c.rect(7, 105, WIDE - 32, 1).fill(line(), 0);
        c.label(5, 112, WIDE - 28, Font::Caption, ink2(), Align::Center, tr("Green key: call back")).ellipsis(14);
    }

    /// Call the one who called last and was missed.
    pub(crate) fn call_back_missed<H: Host>(&mut self, ui: &Ui, host: &H) -> Action {
        let number = host.calls().and_then(|c| c.iter().find(|e| e.kind == Kind::New)).map_or("", |e| e.number);
        self.dial_number(ui, number)
    }

    fn dial_number(&mut self, ui: &Ui, number: &str) -> Action {
        self.take_number(number);
        if self.number_len == 0 {
            self.toast(ui, "No number");
        }
        self.place_call(ui)
    }

    fn take_number(&mut self, number: &str) {
        self.number_len = number.len().min(self.number.len());
        self.number[..self.number_len].copy_from_slice(&number.as_bytes()[..self.number_len]);
    }

    pub(crate) fn open_calls<H: Host>(&mut self, ui: &mut Ui, host: &H, tab: usize) {
        (self.journal.tab, self.journal.at, self.journal.query_len) = (tab, (0, 0), 0);
        self.show(ui, host, Screen::Calls, 0)
    }

    /// Back to the list as it was left.
    fn back_to_calls<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, Screen::Calls, self.journal.at.0)
    }

    /// The card of the number of the selected call; its missed calls are seen then.
    fn open_call_card<H: Host>(&mut self, ui: &mut Ui, host: &H) -> Action {
        self.journal.under = Screen::Calls;
        let known = contact_of(host.contacts(), self.journal.who.as_str()).is_some();
        self.journal.past_y = 0;
        self.show(ui, host, Screen::CallCard, if known { 0 } else { 2 });
        self.journal.under = Screen::CallCard;
        let seen = self.chosen(host);
        Action::ChangeCalls(Edit::Seen(seen))
    }

    /// The log has changed.
    pub(crate) fn calls_changed<H: Host>(&mut self, ui: &mut Ui, host: &H, what: Edit) {
        self.animate = false;
        match (what, self.screen) {
            (Edit::Delete(_), _) => {
                self.journal.marks = 0;
                self.back = true;
                self.back_to_calls(ui, host)
            }
            (Edit::ResetTotals, _) => self.show(ui, host, Screen::CallTimes, 0),
            (_, Screen::Calls | Screen::CallCard | Screen::Home) => self.show(ui, host, self.screen, self.sel),
            _ => {}
        }
    }

    fn call_do<H: Host>(&mut self, ui: &mut Ui, host: &H, what: Do) -> Action {
        let who = self.journal.who;
        let who = who.as_str();
        match what {
            Do::Call => return self.dial_number(ui, who),
            Do::Quick if who.is_empty() => self.toast(ui, "No number"),
            Do::Quick => self.show(ui, host, Screen::QuickSms, 0),
            Do::Change => {
                self.take_number(who);
                self.show(ui, host, Screen::Dial, 0)
            }
            Do::Card if self.journal.under == Screen::CallCard => self.open_contact_of(ui, host),
            Do::Card => return self.open_call_card(ui, host),
            Do::Save => {
                self.journal.left = self.journal.under == Screen::CallCard;
                self.editor.open(None, "", who);
                self.show(ui, host, Screen::EditContact, 0)
            }
            Do::Delete => {
                self.journal.ask = Ask::Delete(self.chosen(host));
                self.show(ui, host, Screen::AskCalls, 0)
            }
            Do::Select => {
                self.journal.query_len = 0;
                (self.journal.marks, self.journal.at) = (0, (0, 0));
                self.show(ui, host, Screen::CallMarks, 0)
            }
            Do::Clear => self.show(ui, host, Screen::ClearCalls, self.journal.tab),
            Do::Times => {
                self.journal.under = Screen::Calls;
                self.show(ui, host, Screen::CallTimes, 0)
            }
            Do::Empty => {
                self.number_len = 0;
                self.show(ui, host, Screen::Dial, 0)
            }
        }
        Action::None
    }

    fn open_contact_of<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        if let Some(i) = contact_of(host.contacts(), self.journal.who.as_str()) {
            (self.contact, self.journal.left) = (i, true);
            self.show(ui, host, Screen::Contact, 0)
        }
    }

    /// The options of the number on the Dial screen.
    pub(crate) fn dial_options<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.journal.under = Screen::Dial;
        let mut t = Text::new();
        let _ = t.write_str(self.dialled());
        self.journal.who = t;
        self.show(ui, host, Screen::CallMenu, 0)
    }

    fn close_above<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.back = true;
        let sel = if matches!(self.journal.under, Screen::Dial | Screen::CallTimes) { 0 } else { self.journal.at.0 };
        self.show(ui, host, self.journal.under, sel)
    }

    pub(crate) fn calls_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        use Screen::*;
        let back = k == key::SOFT_R;
        match self.screen {
            Calls | CallMarks => {
                self.journal.at = (self.sel, self.scroll);
                self.journal.under = self.screen;
                let group = self.group(self.sel);
                let mut t = Text::new();
                let _ = t.write_str(match host.calls().and_then(|c| c.get(group.trailing_zeros() as usize)) {
                    Some(e) if group != 0 => e.number,
                    _ => self.journal.typed(),
                });
                self.journal.who = t;
                match k {
                    key::UP => self.step(host, -1),
                    key::DOWN => self.step(host, 1),
                    _ if self.screen == CallMarks => return self.marks_key(ui, host, k, group),
                    _ if back && self.journal.query_len > 0 => {
                        self.journal.query_len -= 1;
                        self.search_calls(ui, host)
                    }
                    _ if back && self.dial_from_home => self.show(ui, host, Home, 0),
                    _ if back => self.show(ui, host, Menu, self.menu_sel),
                    key::LEFT | key::RIGHT if self.journal.query_len == 0 => {
                        self.page_turn = if k == key::LEFT { -1 } else { 1 };
                        let tab = (self.journal.tab + if k == key::LEFT { 3 } else { 1 }) % 4;
                        self.open_calls(ui, host, tab)
                    }
                    key::OK if self.count == 0 => {
                        self.number_len = 0;
                        self.show(ui, host, Dial, 0)
                    }
                    key::OK if group == 0 && self.sel == 1 => return self.call_do(ui, host, Do::Save),
                    key::OK | key::CALL if self.count > 0 => return self.call_do(ui, host, Do::Call),
                    key::SOFT_L if self.count > 0 => self.show(ui, host, CallMenu, 0),
                    key::POUND if self.journal.query_len == 0 => return Action::ChangeCalls(Edit::Seen(u32::MAX)),
                    _ => {
                        if let Some(c @ b'0'..=b'9') = dial_char(k).filter(|_| self.journal.query_len < TYPED && host.calls().is_some_and(|c| c.len() > 0)) {
                            self.journal.query[self.journal.query_len] = c;
                            self.journal.query_len += 1;
                            self.search_calls(ui, host)
                        }
                    }
                }
            }
            CallCard => {
                self.journal.under = CallCard;
                match k {
                    key::LEFT | key::RIGHT => self.show(ui, host, CallCard, (self.sel + if k == key::LEFT { 2 } else { 1 }) % 3),
                    key::UP | key::DOWN => {
                        if let Some((l, hidden)) = self.journal.past {
                            self.journal.past_y = (self.journal.past_y + if k == key::UP { -ROW2 } else { ROW2 }).clamp(0, hidden);
                            l.scroll_to(self.journal.past_y, self.animate);
                        }
                    }
                    key::CALL => return self.call_do(ui, host, Do::Call),
                    key::SOFT_L => {
                        self.journal.at.0 = self.sel;
                        self.show(ui, host, CallMenu, 0)
                    }
                    _ if back => {
                        // the place in the list was that of the tile under the options
                        self.journal.at = (0, 0);
                        self.back_to_calls(ui, host)
                    }
                    key::OK => match self.sel {
                        0 => return self.call_do(ui, host, Do::Call),
                        1 if self.journal.who.as_str().is_empty() => self.toast(ui, "No number"),
                        1 => self.write_from_card(ui, host),
                        _ if contact_of(host.contacts(), self.journal.who.as_str()).is_some() => self.open_contact_of(ui, host),
                        _ => return self.call_do(ui, host, Do::Save),
                    },
                    _ => {}
                }
            }
            CallMenu => match self.options_key(ui, host, k) {
                Some(i) => {
                    let what = self.call_ops(host)[i];
                    return self.call_do(ui, host, what);
                }
                None if back => self.close_above(ui, host),
                None => {}
            },
            QuickSms => match self.options_key(ui, host, k) {
                Some(i) if i < QUICK.len() => {
                    let who = self.journal.who;
                    self.begin(who.as_str(), tr(QUICK[i]));
                    return Action::SendMessage;
                }
                Some(_) => self.write_from_card(ui, host),
                None if back => self.close_above(ui, host),
                None => {}
            },
            ClearCalls => match k {
                key::UP => self.step_redrawn(ui, host, -1),
                key::DOWN => self.step_redrawn(ui, host, 1),
                key::OK => {
                    self.journal.at = (0, 0);
                    return Action::ChangeCalls(Edit::Delete(host.calls().map_or(0, |c| all_of(c, self.sel))));
                }
                _ if back => self.close_above(ui, host),
                _ => {}
            },
            AskCalls => match k {
                key::OK => {
                    return Action::ChangeCalls(match self.journal.ask {
                        Ask::Delete(mask) => {
                            self.journal.at = (0, 0);
                            Edit::Delete(mask)
                        }
                        Ask::Reset => Edit::ResetTotals,
                    })
                }
                _ if back => self.close_above(ui, host),
                _ => {}
            },
            _ => match k {
                // CallTimes
                key::SOFT_L => {
                    (self.journal.under, self.journal.ask) = (CallTimes, Ask::Reset);
                    self.show(ui, host, AskCalls, 0)
                }
                _ if back => self.back_to_calls(ui, host),
                _ => {}
            },
        }
        Action::None
    }

    fn search_calls<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.journal.at = (0, 0);
        // the first call found is chosen, if there is one
        let found = self.journal.query_len > 0 && host.calls().is_some_and(|c| c.iter().any(|e| find(host.contacts(), e.number, self.journal.typed()).is_some()));
        self.show(ui, host, Screen::Calls, if found { OFFERS } else { 0 })
    }

    fn marks_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16, group: u32) -> Action {
        let marks = self.journal.marks;
        match k {
            key::SOFT_L => self.journal.marks = if group & !marks == 0 { marks & !group } else { marks | group },
            key::POUND => self.journal.marks = host.calls().map_or(0, |c| all_of(c, self.journal.tab)),
            key::STAR => self.journal.marks = 0,
            key::OK if marks == 0 => {
                self.toast(ui, "Nothing is marked");
                return Action::None;
            }
            key::OK => {
                self.journal.ask = Ask::Delete(marks);
                self.show(ui, host, Screen::AskCalls, 0);
                return Action::None;
            }
            key::SOFT_R => {
                self.journal.marks = 0;
                self.back_to_calls(ui, host);
                return Action::None;
            }
            _ => return Action::None,
        }
        self.show(ui, host, Screen::CallMarks, self.sel);
        Action::None
    }

    fn write_from_card<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        let who = self.journal.who;
        let from = self.journal.under;
        self.write_message(ui, host, who.as_str(), "", true);
        self.sms.draft.from = from;
    }
}
