//! The Messages screens for reading: the conversations, one of them, the folders, and what can be done with a message.
use crate::contacts::Contacts;
use crate::draw::*;
use crate::lang::plural;
use crate::messages::{same_number, Line, Messages, Record, State, MAX, TEXT as LONG, WHO};
use crate::{clock, Action, Host, Screen, Shell, POOL};
use core::fmt::Write;
use sc_abi::key;
use sc_nui::{icons, line_height, text_block, text_width, Align, Font, Obj, Ui};

/// What is longer than this is cut, on the screen only.
const SHOWN: usize = 3600;
/// To how many people at once a message can go.
pub(crate) const PEOPLE: usize = 6;
/// The conversations of the list: their place and the height of the screen for them.
const LIST: (i32, i32) = (pick(44, 40), BAR - pick(44, 40));
/// The same for the bubbles of a conversation.
const TALK: (i32, i32) = (TOP, PAGE_H - pick(38, 0));
/// Widest text in a bubble: more for a large text, or its lines would be a word each.
fn bubble_w() -> i32 {
    fit(151, 118, 155) + ((line_height(Font::Row) - 17) * 8).clamp(0, pick(48, 12))
}
/// Where a line of it ends: a letter may reach a little into the margin.
pub(crate) fn wrap() -> i32 {
    bubble_w() + 4
}
/// Height of a bubble with this many lines of text and the time under them.
fn bubble_h(lines: i32) -> i32 {
    lines * line_height(Font::Row) + 24
}

/// What the list shows.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Folder {
    Talks,
    Received,
    Sent,
    Unsent,
}

/// What the runner has to change in the messages, by [`Shell::change_messages`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edit {
    /// The open conversation was read.
    Read,
    Delete,
    DeleteTalk,
    DeleteMarked,
    ReadMarked,
    DeleteTemplate,
    /// Keep what was written as a draft, or forget the draft if nothing is left of it.
    Keep,
}

/// What the options offer.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Do {
    Again,
    Reply,
    Call,
    Forward,
    Info,
    Delete,
    DeleteTalk,
    New,
    Folders,
    Mark,
    MarkAll,
    ReadMarked,
    DeleteMarked,
    Template,
    NewTemplate,
    EditTemplate,
    DeleteTemplate,
    StandardTemplates,
    Symbol,
    Layout,
    Keep,
}

impl Do {
    fn name(self) -> &'static str {
        match self {
            Do::Again => tr("Send again"),
            Do::Reply => tr("Reply"),
            Do::Call => tr("Call"),
            Do::Forward => tr("Forward"),
            Do::Info => tr("Details"),
            Do::Delete => tr("Delete message"),
            Do::DeleteTalk => tr("Delete conversation"),
            Do::New => tr("New message"),
            Do::Folders => tr("Folders"),
            Do::Mark => tr("Mark several"),
            Do::MarkAll => tr("Mark all"),
            Do::ReadMarked => tr("Mark as read"),
            Do::DeleteMarked => tr("Delete the marked"),
            Do::Template => tr("Insert a template"),
            Do::NewTemplate => tr("New template"),
            Do::EditTemplate => tr("Edit"),
            Do::DeleteTemplate => tr("Delete"),
            Do::StandardTemplates => tr("Standard templates"),
            Do::Symbol => tr("Insert a symbol"),
            Do::Layout => tr("Next input language"),
            Do::Keep => tr("Save as a draft"),
        }
    }
}

pub(crate) struct Sms {
    /// The messages in the order of the list, or of the open conversation.
    pub(crate) ids: [u16; MAX],
    pub(crate) folder: Folder,
    /// The list was opened from the folders.
    from_folders: bool,
    /// Where the list was: its selection and scroll.
    pub(crate) at: (usize, i32),
    /// Whose conversation is open, and its selected message.
    pub(crate) with: Line<WHO>,
    pub(crate) open: u16,
    /// Top and height of the bubbles, what they were computed for, and the height of all.
    spans: [(i16, i16); MAX],
    laid: u32,
    high: i32,
    /// How far the conversation is scrolled.
    scroll: i32,
    marked: [u16; MAX],
    marks: usize,
    /// The screen under the options or a question.
    pub(crate) under: Screen,
    ask: Edit,
    /// Read from the lock screen: the phone stays locked.
    pub(crate) from_lock: bool,
    pub(crate) draft: crate::write::Written,
}

impl Sms {
    pub const fn new() -> Self {
        Sms {
            ids: [0; MAX],
            folder: Folder::Talks,
            from_folders: false,
            at: (0, 0),
            with: Line::new(),
            open: 0,
            spans: [(0, 0); MAX],
            laid: 0,
            high: 0,
            scroll: 0,
            marked: [0; MAX],
            marks: 0,
            under: Screen::Messages,
            ask: Edit::Delete,
            from_lock: false,
            draft: crate::write::Written::new(),
        }
    }

    fn is_marked(&self, id: u16) -> bool {
        self.marked[..self.marks].contains(&id)
    }

    pub(crate) fn mark(&mut self, id: u16) {
        match self.marked[..self.marks].iter().position(|m| *m == id) {
            Some(i) => {
                self.marks -= 1;
                self.marked[i] = self.marked[self.marks];
            }
            None if self.marks < MAX => {
                self.marked[self.marks] = id;
                self.marks += 1;
            }
            None => {}
        }
    }
}

/// The contact with this number.
pub(crate) fn name_of<'a>(contacts: &'a Contacts, number: &str) -> Option<&'a str> {
    (0..contacts.len()).find(|&i| same_number(contacts.number(i), number)).map(|i| contacts.name(i))
}

/// The name of the contact, or the number in groups.
pub(crate) fn who_is(contacts: &Contacts, who: &str) -> Text {
    let mut t = Text::new();
    match name_of(contacts, who) {
        Some(name) => {
            let _ = t.write_str(name);
        }
        None if is_number(who) => return phone_number(who),
        None => {
            let _ = t.write_str(who);
        }
    }
    t
}

pub(crate) fn is_number(who: &str) -> bool {
    who.bytes().any(|b| b.is_ascii_digit()) && who.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'*' | b'#'))
}

/// "22.12 20:05", or nothing if the time is not known.
pub(crate) fn when(t: [u8; 5]) -> Text {
    let mut s = Text::new();
    if t[1] != 0 {
        let _ = write!(s, "{:02}.{:02} {:02}:{:02}", t[2], t[1], t[3], t[4]);
    }
    s
}

pub(crate) fn hour(t: [u8; 5]) -> Text {
    let mut s = Text::new();
    if t[1] != 0 {
        let _ = write!(s, "{:02}:{:02}", t[3], t[4]);
    }
    s
}

/// "Today", "Yesterday" or "22.12".
pub(crate) fn day(t: [u8; 5], now: u32) -> Text {
    let mut s = Text::new();
    let date = |back: u64| clock::unix(now).map(|n| clock::DateTime::from_minutes(((n - 946_684_800) / 60).saturating_sub(back * 1440) as u32));
    let is = |d: Option<clock::DateTime>| d.is_some_and(|d| crate::messages::stamp(&d)[..3] == t[..3]);
    let _ = match () {
        _ if is(date(0)) => s.write_str(tr("Today")),
        _ if is(date(1)) => s.write_str(tr("Yesterday")),
        _ => write!(s, "{:02}.{:02}", t[2], t[1]),
    };
    s
}

/// The time of today's messages, the day of older ones.
pub(crate) fn short_when(t: [u8; 5], now: u32) -> Text {
    match clock::get(now) {
        _ if t[1] == 0 => Text::new(),
        Some(d) if crate::messages::stamp(&d)[..3] != t[..3] => day(t, now),
        _ => hour(t),
    }
}

/// The start of a text on one line.
fn preview(s: &str, most: usize) -> Text {
    let mut line = Text::new();
    for c in s.chars().take(most) {
        let _ = line.write_char(if c < ' ' { ' ' } else { c });
    }
    line
}

/// A box to mark a row.
pub(crate) fn check_box(p: Obj, x: i32, y: i32, on: bool) {
    let b = p.rect(x, y, 14, 14);
    if on {
        b.fill(fill(), 3).icon(2, 2, &icons::CHECK_10, WHITE);
    } else {
        b.fill_opa(0, 0, 3).border(ink2(), 1);
    }
}

/// Lines and width of the text of a bubble.
pub(crate) fn measure(text: &str) -> (i32, i32) {
    let (lines, wide) = text_block(Font::Row, text.as_bytes(), wrap());
    (lines, if lines > 1 { bubble_w() - 1 } else { wide })
}

/// Half a pixel more for the border of `b`, whose size is `w` x `h`.
fn thicker(b: Obj, w: i32, h: i32, under: u32, edge: u32) {
    let half = (under >> 1 & 0x7f7f7f) + (edge >> 1 & 0x7f7f7f);
    b.rect(0, 0, w - 2, h - 2).fill_opa(0, 0, 7).border(half, 1);
}

/// A message in its bubble, whose upper edge is at `y`.
pub(crate) fn bubble(p: Obj, y: i32, m: &Record, text: &str, (lines, wide): (i32, i32), selected: bool) -> Obj {
    let time = hour(m.time);
    let mark = if m.received() { 0 } else { 14 };
    let w = wide.max(text_width(Font::Caption, time.as_str().as_bytes()) + mark) + 16;
    let (h, under_text) = (bubble_h(lines), bubble_h(lines) - 24);
    // a border moves what is inside by its width
    let (b, i, color, faint) = if m.received() {
        let b = p.rect(8, y, w, h);
        let (under, edge) = if selected { (sel(), sel_line()) } else { (card(), line()) };
        b.fill(under, 8).border(edge, 1);
        if selected {
            thicker(b, w, h, sel(), sel_line());
        }
        (b, 1, ink(), ink2())
    } else {
        let b = p.rect(WIDE - 8 - w, y, w, h);
        match m.state {
            State::Failed | State::Unsure => {
                let edge = if m.state == State::Failed { bad() } else { warn() };
                b.fill(raised(), 8).border(edge, 1);
                thicker(b, w, h, raised(), edge);
                (b, 1, ink(), ink2())
            }
            _ if selected => (b.fill(fill(), 8).border(sel_sub(), 1), 1, WHITE, WHITE),
            _ => (b.fill(fill(), 8), 0, WHITE, WHITE),
        }
    };
    b.label(8 - i, 5 - i, if lines > 1 { wrap() } else { wide + 1 }, Font::Row, color, Align::Left, text).ellipsis(under_text);
    b.label(8 - i, under_text + 6 - i, w - 16 - mark, Font::Caption, faint, Align::Right, time.as_str());
    let (sign, color) = match m.state {
        State::New | State::Read | State::Draft => return b,
        State::Sent => (&icons::CHECK_10, WHITE),
        State::Leaving => (&icons::CLOCK_10, WHITE),
        State::Unsure => (&icons::ALERT_10, warn()),
        State::Failed => (&icons::ALERT_10, bad()),
    };
    b.icon(w - 18 - i, under_text + 8 - i, sign, color);
    b
}

impl Shell {
    /// Fill `ids` with what the list shows; returns how many.
    fn listed(&mut self, all: &Messages) -> usize {
        let ids = &mut self.sms.ids;
        match self.sms.folder {
            Folder::Talks => all.talks(ids),
            Folder::Received => all.only(ids, |r| r.received()),
            Folder::Sent => all.only(ids, |r| r.state == State::Sent),
            Folder::Unsent => all.only(ids, |r| matches!(r.state, State::Leaving | State::Unsure | State::Failed)),
        }
    }

    pub(crate) fn open_messages<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        (self.sms.folder, self.sms.from_folders, self.sms.at) = (Folder::Talks, false, (0, 0));
        self.show(ui, host, Screen::Messages, 0);
    }

    /// LEFT and RIGHT in the list: the folder before or after this one, around the ends.
    fn turn_folder<H: Host>(&mut self, ui: &mut Ui, host: &H, by: i32) {
        // the drafts have a page of their own
        const ORDER: [Option<Folder>; 5] = [Some(Folder::Talks), Some(Folder::Received), Some(Folder::Sent), None, Some(Folder::Unsent)];
        let now = Some(self.sms.folder).filter(|_| self.screen != Screen::Drafts);
        let at = ORDER.iter().position(|f| *f == now).unwrap_or(0) as i32;
        (self.sms.at, self.sms.from_folders) = ((0, 0), false);
        (self.back, self.page_turn) = (by < 0, by);
        match ORDER[(at + by).rem_euclid(ORDER.len() as i32) as usize] {
            Some(folder) => {
                self.sms.folder = folder;
                self.show(ui, host, Screen::Messages, 0)
            }
            None => self.show(ui, host, Screen::Drafts, 0),
        }
    }

    fn list_again<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, Screen::Messages, self.sms.at.0)
    }

    /// The conversations or a folder (47:879, 51:969).
    pub(crate) fn messages_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let Some(all) = host.messages() else { return };
        // what was laid out for another conversation, or another size of the font
        self.sms.laid = 0;
        self.count = self.listed(all);
        let mut note = Text::new();
        let new = all.count_new();
        match self.sms.folder {
            Folder::Talks => {
                folder_title(root, tr("Messages"));
                if new > 0 {
                    note.say(plural(new, "{} new|one", "{} new|few", "{} new"), &[&new]);
                }
            }
            other => {
                folder_title(root, folder_name(other));
                note.say("{}", &[&self.count]);
            }
        }
        title_note(root, note.as_str());
        if self.count == 0 {
            let first = self.sms.folder == Folder::Talks;
            root.rect((WIDE - 52) / 2, fit(111, 60, 41), 52, 52).fill(card(), 26).icon(14, 14, &icons::MESSAGE_24, ink3());
            root.label(8, fit(171, 118, 98), WIDE - 16, Font::Body, ink(), Align::Center, tr(if first { "Nothing here yet" } else { "No messages" }));
            if first {
                root.label(pick(30, 8), fit(196, 138, 118), WIDE - pick(60, 16), Font::Caption, ink2(), Align::Center, tr("Press OK to write the first SMS.")).ellipsis(28);
            }
            keys(root, if first { "Options" } else { "" }, if first { "Write SMS" } else { "" }, "Back");
            return;
        }
        self.talk_list(root, host);
        keys(root, "Options", "Open", "Back");
    }

    /// Choosing several conversations (49:2252).
    pub(crate) fn marks_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let Some(all) = host.messages() else { return };
        self.sms.folder = Folder::Talks;
        self.count = self.listed(all);
        let mut t = Text::new();
        t.say("Marked: {}", &[&self.sms.marks]);
        title_text(root, t.as_str());
        let mut note = Text::new();
        note.say("of {}", &[&self.count]);
        title_note(root, note.as_str());
        self.talk_list(root, host);
        let on = self.count > 0 && self.sms.is_marked(self.sms.ids[self.sel]);
        keys(root, "Options", if on { "Unmark" } else { "Mark" }, "Done");
    }

    fn talk_list<H: Host>(&mut self, root: Obj, host: &H) {
        if self.count == 0 {
            return;
        }
        self.sel = self.sel.min(self.count - 1);
        let l = self.make_list(root, LIST.0, LIST.1, row2_h());
        l.resize(WIDE - 2, LIST.1);
        self.pool = POOL.min(self.count);
        let end = self.count as i32 * row2_h();
        l.rect(0, end - 1, 1, 1);
        let first = self.sel.saturating_sub(self.pool / 2).min(self.count - self.pool);
        for i in first..first + self.pool {
            let slot = i % self.pool;
            self.shown[slot] = i;
            self.rows[slot] = Some(l.rect(4, i as i32 * row2_h() + 1, WIDE - 16, row2_h() - 2));
            self.fill_talk(host, i);
        }
        self.scroll = self.sms.at.1.min(end - LIST.1).max(0);
        l.scroll_to(self.scroll, false);
    }

    /// Whether the rows of the screen are those of [`Shell::fill_talk`].
    pub(crate) fn lists_talks(&self) -> bool {
        matches!(self.screen, Screen::Messages | Screen::Marks)
    }

    /// Draw the row of item `i`; the time of the selected one is brighter.
    pub(crate) fn fill_talk<H: Host>(&self, host: &H, i: usize) {
        let (Some(r), Some(all)) = (self.row_obj(i), host.messages()) else { return };
        r.clear();
        let id = self.sms.ids[i];
        let Some(m) = all.first(id) else { return };
        let marking = self.screen == Screen::Marks || self.sms.under == Screen::Marks && self.screen != Screen::Messages;
        let name = who_is(host.contacts(), m.who);
        let (x, w) = if marking { (28, fit(154, 121, 163)) } else { (36, fit(146, 113, 155)) };
        if marking {
            check_box(r, 6, mid2(14), self.sms.is_marked(id));
        } else {
            avatar(r, 4, mid2(24), 24, name_of(host.contacts(), m.who).or(Some(m.who).filter(|w| !is_number(w))));
        }
        r.label(x, 1, w - pick(0, 36), Font::Row, ink(), Align::Left, name.as_str()).ellipsis(17);
        let new = if self.sms.folder == Folder::Talks { all.new_from(m.who) } else { all.is_new(id) as usize };
        r.label(WIDE - 82, 2, 60, Font::Caption, if i == self.sel || new > 0 { ink() } else { ink2() }, Align::Right, short_when(m.time, self.now).as_str());
        badge(r, if new > 9 { WIDE - 39 } else { WIDE - 34 }, sub_y() + 1, new);
        let (sign, start) = match m.state {
            State::Sent => (Some((&icons::CHECK_10, info())), None),
            State::Leaving => (Some((&icons::CLOCK_10, ink2())), None),
            State::Failed => (Some((&icons::ALERT_10, bad())), Some((tr("Not sent: "), bad()))),
            State::Unsure => (Some((&icons::ALERT_10, warn())), None),
            State::Draft => (None, Some((tr("Draft: "), accent2()))),
            State::New | State::Read => (None, None),
        };
        let mut at = x;
        if let Some((sign, color)) = sign {
            at = sub_sign(r, x, sign, color);
        }
        if let Some((start, color)) = start {
            let wide = text_width(Font::RowSub, start.as_bytes());
            r.label(at, sub_y(), wide + 1, Font::RowSub, color, Align::Left, start);
            at += wide;
        }
        let w = if COMPACT && new > 0 { w - 18 } else { w };
        // the selected one moves, so it has more to show
        r.label(at, sub_y(), x + w - at, Font::RowSub, ink2(), Align::Left, preview(m.text, if i == self.sel { 100 } else { 39 }).as_str()).ellipsis(14);
    }

    /// Compute where the bubbles of the open conversation are, if it changed.
    fn lay_out(&mut self, all: &Messages, n: usize) {
        let s = &mut self.sms;
        let print = s.ids[..n].iter().fold(n as u32 + 1, |h, id| {
            let mut len = all.first(*id).map_or(0, |r| r.state as u32);
            all.text(*id, &mut |t| len = len.wrapping_mul(8).wrapping_add(t.len() as u32));
            h.wrapping_mul(0x0100_0193) ^ (*id as u32) << 16 ^ len
        });
        if print == s.laid {
            return;
        }
        s.laid = print;
        let mut y = 6;
        let mut last = [0; 3];
        for (i, id) in s.ids[..n].iter().enumerate() {
            let Some(m) = all.first(*id) else { continue };
            let date = [m.time[0], m.time[1], m.time[2]];
            if date != last && date[1] != 0 {
                y += if last[1] != 0 { 28 } else { 0 };
                last = date;
            }
            let h = bubble_h(measure(whole(all, *id).as_str()).0);
            s.spans[i] = (y as i16, h as i16);
            y += h + if matches!(m.state, State::Failed | State::Unsure | State::Leaving) { 28 } else { 6 };
        }
        s.high = y + 5;
    }

    /// One conversation (47:958, 48:1315). From the lock screen it is only the newest message.
    pub(crate) fn message_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let Some(all) = host.messages() else { return };
        let who = who_is(host.contacts(), self.sms.with.as_str());
        title_text(root, who.as_str()).resize(WIDE - 54, 18);
        title_note(root, "SIM 1");
        let n = if self.sms.from_lock {
            self.sms.ids[0] = self.sms.open;
            all.first(self.sms.open).is_some() as usize
        } else {
            all.talk(self.sms.with.as_str(), &mut self.sms.ids)
        };
        if n == 0 {
            keys(root, "", "", "Back");
            return;
        }
        let at = self.sms.ids[..n].iter().position(|id| *id == self.sms.open).unwrap_or(n - 1);
        self.sms.open = self.sms.ids[at];
        self.lay_out(all, n);
        // from where the screen is to where the selected message can be seen
        let end = (self.sms.high - TALK.1).max(0);
        let from = self.sms.scroll.clamp(0, end);
        let (top, high) = (self.sms.spans[at].0 as i32, self.sms.spans[at].1 as i32);
        let to = match () {
            _ if at + 1 == n && high < TALK.1 - 30 => end,
            _ if top + high <= from || top >= from + TALK.1 => if top < from { top + high - TALK.1 + 6 } else { top - 6 },
            _ if high > TALK.1 - 12 => from,
            _ => from.min(top - 6).max(top + high + 28 - TALK.1),
        };
        let to = to.clamp(0, end);
        self.sms.scroll = to;
        let l = root.rect(0, TALK.0, WIDE, TALK.1).scrollable();
        l.rect(0, self.sms.high.max(1) - 1, 1, 1);
        let far = (to - from).abs() > TALK.1;
        let (first, last) = if far { (to, to + TALK.1) } else { (from.min(to), from.max(to) + TALK.1) };
        let mut room = 5000usize;
        let mut before = [0; 5];
        for i in 0..n {
            let Some(m) = all.first(self.sms.ids[i]) else { continue };
            let (y, h) = (self.sms.spans[i].0 as i32, self.sms.spans[i].1 as i32);
            let changed = m.time[..3] != before[..3] && m.time[1] != 0;
            let new_day = changed && before[1] != 0;
            if changed {
                before = m.time;
            }
            if y + h + 28 < first || y - 24 > last {
                continue;
            }
            if new_day {
                let d = day(m.time, self.now);
                let w = text_width(Font::Caption, d.as_str().as_bytes()) + 16;
                l.rect((WIDE - w) / 2, y - 24, w, 16).fill(raised(), 9).label(8, 1, w - 15, Font::Caption, ink2(), Align::Left, d.as_str());
            }
            let text = whole(all, self.sms.ids[i]);
            let size = measure(text.as_str());
            let shown = crate::messages::cut(text.as_str(), room);
            room -= shown.len();
            bubble(l, y, &m, shown, size, i == at && !self.sms.from_lock);
            self.fate(l, y + h, m.state, i == at);
        }
        l.scroll_to(if far { to } else { from }, false);
        l.scroll_to(to, self.animate && !far);
        let m = all.first(self.sms.open);
        if self.sms.from_lock {
            keys(root, "", "", "Back");
            return;
        }
        let answers = is_number(self.sms.with.as_str());
        if answers && !COMPACT {
            let f = root.rect(8, 262, WIDE - 16, 26).fill(card(), 6).border(line(), 1);
            f.icon(7, 7, &icons::EDIT_10, ink2());
            let last_in = all.first(self.sms.ids[n - 1]).is_some_and(|m| m.received());
            f.label(23, 4, WIDE - 50, Font::Body, ink2(), Align::Left, tr(if last_in { "Reply…" } else { "Write…" }));
        }
        let again = m.is_some_and(|m| matches!(m.state, State::Failed | State::Unsure));
        keys(root, "Options", if again { "Try again" } else if answers { "Reply" } else { "" }, "Back");
    }

    /// What became of a message, under its bubble.
    fn fate(&self, l: Obj, y: i32, state: State, selected: bool) {
        let (text, color, end) = match state {
            State::Failed if selected && !COMPACT => (tr("Not sent · OK - again"), bad(), WIDE - 8),
            State::Failed => (tr("Not sent"), bad(), WIDE - 8),
            State::Unsure => (tr("Not known if it arrived"), warn(), WIDE - 8),
            State::Leaving => (tr("Being sent…"), ink2(), WIDE - 90),
            _ => return,
        };
        let w = text_width(Font::Caption, text.as_bytes());
        if state == State::Leaving {
            l.label(end - w, y + 6, w + 1, Font::Caption, color, Align::Left, text);
            let t = l.rect(WIDE - 82, y + 11, 74, 4).fill(raised(), 2);
            t.rect(0, 0, 33, 4).fill(accent(), 2).gradient(accent2());
            return;
        }
        l.label(end - w, y + 4, w + 1, Font::Caption, color, Align::Left, text);
        l.icon(end - w - 14, y + 6, if state == State::Failed { &icons::REFRESH_10 } else { &icons::ALERT_10 }, color);
    }

    /// UP and DOWN in a conversation: through a message that is higher than the screen, then to the next one.
    fn talk_step<H: Host>(&mut self, ui: &mut Ui, host: &H, down: bool) -> Action {
        let Some(all) = host.messages() else { return Action::None };
        let n = if self.sms.from_lock { 1 } else { all.talk(self.sms.with.as_str(), &mut self.sms.ids) };
        let Some(at) = self.sms.ids[..n].iter().position(|id| *id == self.sms.open) else { return Action::None };
        let (top, high) = (self.sms.spans[at].0 as i32, self.sms.spans[at].1 as i32);
        let s = &mut self.sms;
        let more = if down { top + high + 6 - (s.scroll + TALK.1) } else { s.scroll - (top - 6) };
        if high > TALK.1 - 12 && more > 0 {
            s.scroll += if down { more.min(72) } else { -more.min(72) };
            // drawn at the new place at once: the selection stays
            self.show(ui, host, Screen::Message, 0);
            return Action::None;
        }
        let to = if down { (at + 1).min(n - 1) } else { at.saturating_sub(1) };
        if to == at {
            return Action::None;
        }
        s.open = s.ids[to];
        self.show(ui, host, Screen::Message, 0);
        Action::None
    }

    /// Open the conversation of message `id` at it.
    pub(crate) fn open_message<H: Host>(&mut self, ui: &mut Ui, host: &H, id: u16) {
        let who = host.messages().and_then(|a| a.first(id)).map_or("", |m| m.who);
        self.sms.with.set(who);
        (self.sms.open, self.sms.scroll, self.sms.laid) = (id, i32::MAX, 0);
        self.show(ui, host, Screen::Message, 0)
    }

    /// Open the conversation with `who` at its end.
    pub(crate) fn open_talk<H: Host>(&mut self, ui: &mut Ui, host: &H, who: &str) {
        let mut ids = [0; MAX];
        let n = host.messages().map_or(0, |a| a.talk(who, &mut ids));
        match n {
            0 => self.open_messages(ui, host),
            _ => self.open_message(ui, host, ids[n - 1]),
        }
    }

    /// The folders (49:2327).
    pub(crate) fn folders_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Folders");
        let Some(all) = host.messages() else { return };
        let mut ids = [0; MAX];
        let talks = all.talks(&mut ids);
        let received = all.only(&mut ids, |r| r.received());
        let sent = all.only(&mut ids, |r| r.state == State::Sent);
        let drafts = all.drafts(&mut ids);
        let failed = all.only(&mut ids, |r| matches!(r.state, State::Failed | State::Unsure));
        let waiting = all.only(&mut ids, |r| r.state == State::Leaving);
        let new = all.count_new();
        self.make_list(root, TOP, pick(224, PAGE_H), 32);
        let rows: [(&str, &sc_nui::Icon, (u32, u32), usize); FOLDERS] = [
            (tr("Conversations"), &icons::MESSAGE_13, (0x38db86, 0x108a51), talks),
            (folder_name(Folder::Received), &icons::DOWNLOAD_14, (0x00b6e7, 0x105d9e), received),
            (folder_name(Folder::Sent), &icons::SEND_14, (0x30c39e, 0x107561), sent),
            (tr("Drafts"), &icons::EDIT_SOLID_14, (0xffcb49, 0xbe7110), drafts),
            (folder_name(Folder::Unsent), &icons::ALERT_14, (0xff3c30, 0x9e1c1c), waiting + failed),
            (tr("Templates"), &icons::STAR_14, (0x5179ff, 0x283cae), self.templates.count()),
        ];
        let Some(l) = self.list else { return };
        for (i, (name, glyph, colors, n)) in rows.into_iter().enumerate() {
            let r = l.rect(4, i as i32 * 32 + 1, WIDE - 8, 30);
            tile(r, 4, 3, glyph, colors);
            r.label(36, 7, WIDE - pick(130, 66), Font::Body, ink(), Align::Left, name).ellipsis(17);
            let mut note = Text::new();
            note.say("{}", &[&n]);
            if i == 0 && new > 0 {
                let _ = note.write_str(" · ");
                let mut t = Text::new();
                t.say(plural(new, "{} new|one", "{} new|few", "{} new"), &[&new]);
                let _ = note.write_str(t.as_str());
            }
            if i == 4 && failed > 0 {
                note = Text::new();
                note.say("{} not sent", &[&failed]);
            }
            if COMPACT {
                // only what is new or went wrong is said in words
                if i == 4 && failed > 0 || i == 0 && new > 0 {
                    note = Text::new();
                    note.say("{}", &[&if i == 0 { new } else { failed }]);
                }
                let wide = text_width(Font::Caption, note.as_str().as_bytes());
                r.texts_until(WIDE - 36 - wide);
            }
            r.label(pick(113, 60), 8, WIDE - pick(140, 87), Font::Caption, if i == 5 { ink3() } else { ink2() }, Align::Right, note.as_str());
            r.icon(WIDE - 25, 9, &icons::CHEV_R_12, ink2());
            self.rows[i] = Some(r);
        }
        self.count = FOLDERS;
        if COMPACT {
            return keys(root, "", "Open", "Back");
        }
        root.label(10, 272, WIDE - 110, Font::Caption, ink2(), Align::Left, tr("Memory for messages"));
        let mut t = Text::new();
        let used = all.records();
        t.say("{} of {}", &[&used, &MAX]);
        root.label(WIDE - 109, 272, WIDE - 140, Font::Caption, ink(), Align::Right, t.as_str());
        let bar = root.rect(10, 290, WIDE - 20, 4).fill(raised(), 2);
        bar.rect(0, 0, (used * 220).div_ceil(MAX) as i32, 4).fill(accent(), 2).gradient(accent2());
        keys(root, "", "Open", "Back");
    }

    /// The drafts (51:863).
    pub(crate) fn drafts_screen<H: Host>(&mut self, root: Obj, host: &H) {
        folder_title(root, tr("Drafts"));
        let Some(all) = host.messages() else { return };
        self.count = all.drafts(&mut self.sms.ids).min(crate::MAX_ROWS);
        let mut note = Text::new();
        note.say("{}", &[&self.count]);
        title_note(root, note.as_str());
        if self.count == 0 {
            root.label(8, pick(150, 90), WIDE - 16, Font::Body, ink2(), Align::Center, tr("No drafts"));
            root.label(18, pick(172, 112), WIDE - 36, Font::Caption, ink3(), Align::Center, tr("A text that was not sent is kept here.")).ellipsis(28);
            keys(root, "", "", "Back");
            return;
        }
        self.sel = self.sel.min(self.count - 1);
        // a name and two lines of the text
        let high = 54 + row2_h() - ROW2 + (line_height(Font::RowSub) - 14).max(0);
        let l = self.make_list(root, LIST.0, LIST.1, high);
        l.resize(WIDE, LIST.1);
        l.rect(0, self.count as i32 * high - 1, 1, 1);
        // only what can be near the screen
        let first = self.sel.saturating_sub(5);
        for i in first..self.count.min(first + 11) {
            let Some(m) = all.first(self.sms.ids[i]) else { continue };
            let r = l.rect(4, i as i32 * high + 1, WIDE - 8, high - 4);
            let who = who_is(host.contacts(), m.who);
            avatar(r, 4, 5, 24, name_of(host.contacts(), m.who));
            r.label(36, 2, WIDE - pick(110, 86), Font::Row, ink(), Align::Left, if m.who.is_empty() { tr("No recipient") } else { who.as_str() }).ellipsis(17);
            r.label(WIDE - 74, 3, 60, Font::Caption, ink2(), Align::Right, short_when(m.time, self.now).as_str());
            let mut text = Line::<160>::new();
            m.text.chars().for_each(|c| text.push(if c < ' ' { ' ' } else { c }));
            r.label(36, sub_y() + 1, WIDE - 70, Font::RowSub, ink2(), Align::Left, text.as_str()).ellipsis(2 * line_height(Font::RowSub));
            r.icon(WIDE - 26, high - 23, &icons::EDIT_10, ink2());
            self.rows[i] = Some(r);
        }
        if self.count <= 3 {
            let y = LIST.0 + self.count as i32 * high + 12;
            root.label(8, y, WIDE - 16, Font::Caption, ink2(), Align::Center, tr("If you leave a message without sending it, its text is kept here.")).ellipsis(42);
        }
        keys(root, "Options", "Edit", "Back");
    }

    /// The particulars of a message (49:2012).
    pub(crate) fn message_info_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Details");
        let Some((all, m)) = host.messages().and_then(|a| Some((a, a.first(self.sms.open)?))) else { return };
        let text = whole(all, self.sms.open);
        // off a lying screen, which has room for the list alone
        let c = root.rect(8, fit(46, 40, 400), WIDE - 16, 44).fill(card(), 8).border(line(), 1);
        c.label(7, 3, WIDE - 32, Font::Body, ink(), Align::Left, preview(text.as_str(), 39).as_str()).ellipsis(17);
        let plan = sc_gsm::tpdu::plan(text.as_str());
        let wide = plan.is_none_or(|p| p.alphabet == sc_gsm::tpdu::Alphabet::Ucs2);
        let mut sub = Text::new();
        let _ = write!(sub, "{} · {}", tr(if m.received() { "Incoming message" } else { "Outgoing message" }), tr(if text.as_str().chars().any(|c| ('\u{400}'..'\u{530}').contains(&c)) { "Cyrillic" } else { "Latin" }));
        c.label(7, 21, WIDE - 32, Font::Caption, ink2(), Align::Left, sub.as_str()).ellipsis(14);
        heading(root, fit(100, 87, 400), "DETAILS");
        let state = match m.state {
            State::New | State::Read => tr("Received"),
            State::Leaving => tr("Being sent"),
            State::Sent => tr("Sent"),
            State::Unsure => tr("Not known if it arrived"),
            State::Failed => tr("Not sent"),
            State::Draft => tr("Draft"),
        };
        let mut size = Text::new();
        if let Some(p) = plan {
            let _ = write!(size, "{} · {} SMS", crate::write::used(&p).as_str(), p.parts.max(m.parts()));
        }
        let (name, number) = (name_of(host.contacts(), m.who).unwrap_or("-"), phone_number(m.who));
        let time = when(m.time);
        let rows = [
            (if m.received() { tr("From") } else { tr("To") }, name),
            (tr("Number"), if is_number(m.who) { number.as_str() } else { m.who }),
            ("SIM", "SIM 1"),
            (tr("Size"), size.as_str()),
            (tr("Encoding"), if wide { tr("Unicode (UCS-2)") } else { tr("GSM alphabet") }),
            (tr("Time"), time.as_str()),
            (tr("State"), state),
        ];
        // a small screen has room for five of them
        let skip = |i: &usize| COMPACT && matches!(i, 2 | 4);
        for (i, (label, value)) in rows.into_iter().enumerate().filter(|r| !skip(&r.0)).map(|r| r.1).enumerate() {
            let y = fit(119, 103, 42) + i as i32 * pick(20, 17);
            root.label(10, y, 80, Font::Caption, ink2(), Align::Left, label);
            root.label(pick(70, 56), y - 2, WIDE - pick(80, 66), Font::Body, ink(), Align::Right, value).ellipsis(17);
            root.rect(8, y + pick(16, 15), WIDE - 16, 1).fill(line(), 0);
        }
        keys(root, "Options", "", "Back");
    }

    /// What the options of `self.sms.under` offer.
    fn offered<H: Host>(&self, host: &H) -> &'static [Do] {
        use Do::*;
        let m = host.messages().and_then(|a| a.first(self.sms.open));
        match self.sms.under {
            Screen::Messages if self.sms.folder == Folder::Talks && host.messages().is_some_and(|a| a.records() > 0) => &[New, Folders, Mark, DeleteTalk],
            Screen::Messages if self.sms.folder == Folder::Talks => &[New, Folders],
            Screen::Messages | Screen::Drafts => &[New, Delete],
            Screen::Marks => &[DeleteMarked, ReadMarked, MarkAll],
            Screen::Templates if self.templates.count() > 0 => &[NewTemplate, EditTemplate, DeleteTemplate, StandardTemplates],
            Screen::Templates => &[NewTemplate, StandardTemplates],
            Screen::WriteMessage if self.sms.draft.template.is_some() => &[Symbol, Layout],
            Screen::WriteMessage => &[Template, Symbol, Layout, Keep],
            _ if !is_number(self.sms.with.as_str()) => &[Forward, Info, Delete, DeleteTalk],
            _ if m.is_some_and(|m| matches!(m.state, State::Failed | State::Unsure)) => &[Again, Call, Forward, Info, Delete, DeleteTalk],
            _ => &[Reply, Call, Forward, Info, Delete, DeleteTalk],
        }
    }

    /// Draw the screen the options or a question stand above.
    pub(crate) fn messages_behind<H: Host>(&mut self, root: Obj, host: &H) {
        let sel = core::mem::replace(&mut self.sel, self.sms.at.0);
        match self.sms.under {
            Screen::Messages => self.messages_screen(root, host),
            Screen::Marks => self.marks_screen(root, host),
            Screen::Drafts => self.drafts_screen(root, host),
            Screen::Templates => self.templates_screen(root),
            Screen::MessageInfo => self.message_info_screen(root, host),
            Screen::WriteMessage => self.write_screen(root, host),
            _ => {
                let animate = core::mem::replace(&mut self.animate, false);
                self.message_screen(root, host);
                self.animate = animate;
            }
        }
        self.behind(root);
        self.sel = sel;
    }

    /// The options (49:2075).
    pub(crate) fn message_menu_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.messages_behind(root, host);
        let offered = self.offered(host);
        let mut items = [("", ""); 6];
        for (item, what) in items.iter_mut().zip(offered) {
            item.0 = what.name();
        }
        let heading = match self.sms.under {
            Screen::Message | Screen::MessageInfo => tr("Message"),
            Screen::Marks => tr("Marked"),
            Screen::Templates => tr("Templates"),
            _ => "",
        };
        self.options(root, (210, 196), heading, &items[..offered.len()]);
    }

    /// The question before deleting (49:2166).
    pub(crate) fn delete_message_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.messages_behind(root, host);
        let Some(all) = host.messages() else { return };
        let mut t = Text::new();
        match self.sms.ask {
            Edit::DeleteTalk => {
                let mut ids = [0; MAX];
                let n = all.talk(self.sms.with.as_str(), &mut ids);
                let who = who_is(host.contacts(), self.sms.with.as_str());
                t.say(plural(n, "{} message with {} will be gone.", "{} messages with {} will be gone.|few", "{} messages with {} will be gone."), &[&n, &who.as_str()]);
                self.question(root, "Delete the conversation?", t.as_str());
            }
            Edit::DeleteMarked => {
                t.say(plural(self.sms.marks, "{} conversation will be gone.", "{} conversations will be gone.|few", "{} conversations will be gone."), &[&self.sms.marks]);
                self.question(root, "Delete the marked?", t.as_str());
            }
            Edit::DeleteTemplate => self.question(root, "Delete the template?", preview(self.templates.get(self.sms.at.0).unwrap_or(""), 60).as_str()),
            _ => {
                let text = all.first(self.sms.open).map_or(Text::new(), |m| preview(m.text, 39));
                self.question(root, "Delete the message?", text.as_str());
            }
        }
    }

    fn ask<H: Host>(&mut self, ui: &mut Ui, host: &H, what: Edit) {
        self.sms.ask = what;
        self.show(ui, host, Screen::DeleteMessage, 0);
    }

    /// Back to the screen under the options.
    pub(crate) fn under_again<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, self.sms.under, self.sms.at.0)
    }

    pub(crate) fn message_options<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.sms.under = self.screen;
        self.show(ui, host, Screen::MessageMenu, 0)
    }

    fn message_do<H: Host>(&mut self, ui: &mut Ui, host: &H, what: Do) -> Action {
        use Screen::*;
        let Some(all) = host.messages() else { return Action::None };
        match what {
            Do::Again => {
                self.show(ui, host, Message, 0);
                return Action::ResendMessage(self.sms.open);
            }
            Do::Reply => self.reply(ui, host),
            Do::Call => {
                let who = self.sms.with.buf;
                self.number_len = 0;
                for &b in who[..self.sms.with.len].iter().take(self.number.len()) {
                    self.number[self.number_len] = b;
                    self.number_len += 1;
                }
                return self.place_call(ui);
            }
            Do::Forward => {
                let mut text = Line::<LONG>::new();
                all.text(self.sms.open, &mut |t| t.chars().for_each(|c| text.push(c)));
                self.write_message(ui, host, "", text.as_str(), false)
            }
            Do::Info => self.show(ui, host, MessageInfo, 0),
            Do::Delete => {
                if matches!(self.sms.under, Messages | Drafts) {
                    self.sms.open = self.sms.ids[self.sms.at.0];
                }
                self.ask(ui, host, Edit::Delete)
            }
            Do::DeleteTalk => {
                if self.sms.under == Messages {
                    let who = all.first(self.sms.ids[self.sms.at.0]).map_or("", |m| m.who);
                    self.sms.with.set(who);
                }
                self.ask(ui, host, Edit::DeleteTalk)
            }
            Do::New => self.write_message(ui, host, "", "", false),
            Do::Folders => self.show(ui, host, Folders, 0),
            Do::Mark => {
                self.sms.marks = 0;
                self.sms.mark(self.sms.ids[self.sms.at.0]);
                self.show(ui, host, Marks, self.sms.at.0)
            }
            Do::MarkAll => {
                self.sms.marks = all.talks(&mut self.sms.marked);
                self.under_again(ui, host)
            }
            Do::ReadMarked => return Action::ChangeMessages(Edit::ReadMarked),
            Do::DeleteMarked if self.sms.marks == 0 => self.under_again(ui, host),
            Do::DeleteMarked => self.ask(ui, host, Edit::DeleteMarked),
            Do::Template => self.open_templates(ui, host, WriteMessage),
            Do::NewTemplate => self.edit_template(ui, host, None),
            Do::EditTemplate => self.edit_template(ui, host, Some(self.sms.at.0)),
            Do::DeleteTemplate => self.ask(ui, host, Edit::DeleteTemplate),
            Do::StandardTemplates => {
                self.templates = crate::write::Templates::new();
                self.sms.at = (0, 0);
                self.under_again(ui, host)
            }
            Do::Symbol => self.symbols(ui, host),
            Do::Layout => {
                let t = &mut self.sms.draft.text;
                host.type_key(key::LEFT, &mut t.buf, &mut t.len, self.now);
                self.under_again(ui, host)
            }
            Do::Keep => return Action::ChangeMessages(Edit::Keep),
        }
        Action::None
    }

    /// Do what an [`Action::ChangeMessages`] asks for.
    pub(crate) fn change_messages(&mut self, all: &mut Messages, what: Edit) {
        let s = &mut self.sms;
        match what {
            Edit::Read => {
                let mut ids = [0; MAX];
                let n = if s.from_lock { ids[0] = s.open; 1 } else { all.talk(s.with.as_str(), &mut ids) };
                for &id in &ids[..n] {
                    if all.is_new(id) {
                        all.set_state(id, State::Read);
                    }
                }
            }
            Edit::Delete => all.delete(s.open),
            Edit::DeleteTalk => all.delete_talk(s.with.as_str()),
            Edit::ReadMarked | Edit::DeleteMarked => {
                for id in &s.marked[..s.marks] {
                    // the marked message stands for its conversation
                    let mut who = Line::<WHO>::new();
                    who.set(all.first(*id).map_or("", |m| m.who));
                    if who.len > 0 && what == Edit::DeleteMarked {
                        all.delete_talk(who.as_str());
                    } else if who.len > 0 {
                        let mut ids = [0; MAX];
                        let n = all.talk(who.as_str(), &mut ids);
                        for &id in &ids[..n] {
                            if all.is_new(id) {
                                all.set_state(id, State::Read);
                            }
                        }
                    }
                }
                s.marks = 0;
            }
            Edit::DeleteTemplate => self.templates.remove(s.at.0),
            Edit::Keep => s.draft.keep(all, clock::get(self.now)),
        }
    }

    /// The messages were changed as asked: show what is left.
    pub(crate) fn messages_changed<H: Host>(&mut self, ui: &mut Ui, host: &H, what: Edit) {
        self.back = true;
        match what {
            Edit::Read => {}
            Edit::DeleteTemplate => self.show(ui, host, Screen::Templates, self.sms.at.0.min(self.templates.count().saturating_sub(1))),
            Edit::Delete if matches!(self.sms.under, Screen::Message | Screen::MessageInfo) => {
                let who = self.sms.with.buf;
                self.open_talk(ui, host, core::str::from_utf8(&who[..self.sms.with.len]).unwrap_or(""))
            }
            Edit::Delete => self.under_again(ui, host),
            Edit::Keep => self.leave_writing(ui, host),
            _ => {
                self.sms.at = (0, 0);
                self.show(ui, host, Screen::Messages, 0)
            }
        }
    }

    /// The keys of all these screens.
    pub(crate) fn messages_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        use Screen::*;
        let ok = matches!(k, key::OK | key::CALL);
        let back = k == key::SOFT_R;
        if matches!(self.screen, Messages | Marks | Drafts | Templates) {
            self.sms.at = (self.sel, self.scroll);
        }
        let id = self.sms.ids[self.sel.min(MAX - 1)];
        match self.screen {
            Messages => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                key::STAR => self.write_message(ui, host, "", "", false),
                key::LEFT | key::RIGHT => self.turn_folder(ui, host, if k == key::LEFT { -1 } else { 1 }),
                _ if back && self.sms.from_folders => self.show(ui, host, Folders, self.sms.folder as usize),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                key::SOFT_L if self.count > 0 || self.sms.folder == Folder::Talks => self.message_options(ui, host),
                _ if ok && self.count == 0 && self.sms.folder == Folder::Talks => self.write_message(ui, host, "", "", false),
                _ if ok && self.count > 0 => {
                    let Some(m) = host.messages().and_then(|a| a.first(id)) else { return Action::None };
                    if m.state == State::Draft {
                        self.write_draft(ui, host, id);
                        return Action::None;
                    }
                    self.open_message(ui, host, id);
                    return Action::ChangeMessages(Edit::Read);
                }
                _ => {}
            },
            Marks => match k {
                key::UP => self.step_redrawn(ui, host, -1),
                key::DOWN => self.step_redrawn(ui, host, 1),
                key::SOFT_L => self.message_options(ui, host),
                _ if back => self.show(ui, host, Messages, self.sel),
                key::OK if self.count > 0 => {
                    self.sms.mark(id);
                    self.show(ui, host, Marks, self.sel)
                }
                _ => {}
            },
            Folders => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.open_messages(ui, host),
                key::OK => {
                    self.sms.at = (0, 0);
                    self.sms.under = Folders;
                    self.sms.from_folders = true;
                    let folder = match self.sel {
                        0 => Folder::Talks,
                        1 => Folder::Received,
                        2 => Folder::Sent,
                        3 => {
                            self.show(ui, host, Drafts, 0);
                            return Action::None;
                        }
                        4 => Folder::Unsent,
                        _ => {
                            self.open_templates(ui, host, Folders);
                            return Action::None;
                        }
                    };
                    self.sms.from_folders = folder != Folder::Talks;
                    self.sms.folder = folder;
                    self.show(ui, host, Messages, 0)
                }
                _ => {}
            },
            Drafts => match k {
                key::UP => self.step_redrawn(ui, host, -1),
                key::DOWN => self.step_redrawn(ui, host, 1),
                key::LEFT | key::RIGHT => self.turn_folder(ui, host, if k == key::LEFT { -1 } else { 1 }),
                _ if back && self.sms.from_folders => self.show(ui, host, Folders, 3),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                key::SOFT_L if self.count > 0 => self.message_options(ui, host),
                key::OK if self.count > 0 => self.write_draft(ui, host, id),
                _ => {}
            },
            Message => match k {
                key::UP | key::DOWN => return self.talk_step(ui, host, k == key::DOWN),
                _ if back && self.sms.from_lock => self.show(ui, host, Lock, 0),
                _ if self.sms.from_lock => {}
                _ if back => self.list_again(ui, host),
                key::SOFT_L => self.message_options(ui, host),
                key::OK => {
                    let again = host.messages().and_then(|a| a.first(self.sms.open)).is_some_and(|m| matches!(m.state, State::Failed | State::Unsure));
                    if again {
                        return Action::ResendMessage(self.sms.open);
                    }
                    self.reply(ui, host)
                }
                key::CALL if is_number(self.sms.with.as_str()) => return self.message_do(ui, host, Do::Call),
                _ => {}
            },
            MessageInfo => match k {
                _ if back => self.show(ui, host, Message, 0),
                key::SOFT_L => self.message_options(ui, host),
                _ => {}
            },
            MessageMenu if back => self.under_again(ui, host),
            MessageMenu => {
                if let Some(what) = self.options_key(ui, host, k).and_then(|i| self.offered(host).get(i).copied()) {
                    return self.message_do(ui, host, what);
                }
            }
            DeleteMessage if back => self.under_again(ui, host),
            DeleteMessage if k == key::OK => return Action::ChangeMessages(self.sms.ask),
            _ => return self.write_key(ui, host, k),
        }
        Action::None
    }

    fn reply<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        if !is_number(self.sms.with.as_str()) {
            return self.toast(ui, "It has no number to answer");
        }
        self.write_reply(ui, host)
    }
}

const FOLDERS: usize = 6;

/// The title of a list that LEFT and RIGHT change, between their arrows.
fn folder_title(root: Obj, name: &str) {
    let w = text_width(Font::Title, name.as_bytes()).min(fit(116, 92, 130));
    root.icon(6, 27, &icons::TRI_L_7, accent());
    root.label(18, 21, w + 1, Font::Title, ink(), Align::Left, name).ellipsis(18);
    root.icon(24 + w, 27, &icons::TRI_R_7, accent());
}

fn folder_name(f: Folder) -> &'static str {
    match f {
        Folder::Talks => tr("Conversations"),
        Folder::Received => tr("Inbox"),
        Folder::Sent => tr("Sent messages"),
        Folder::Unsent => tr("Outbox"),
    }
}

/// The whole text of message `id`, as much as is shown.
pub(crate) fn whole(all: &Messages, id: u16) -> Line<SHOWN> {
    let mut text = Line::new();
    all.text(id, &mut |s| s.chars().for_each(|c| text.push(c)));
    text
}

/// The notice about unread messages.
pub(crate) fn new_messages(all: &Messages) -> Option<Text> {
    let n = all.count_new();
    let mut t = Text::new();
    t.say("New messages: {}", &[&n]);
    (n > 0).then_some(t)
}

/// The newest unread message.
pub(crate) fn newest(all: &Messages) -> Option<u16> {
    let mut ids = [0; MAX];
    let len = all.list(&mut ids);
    ids[..len].iter().copied().find(|&id| all.is_new(id))
}

/// What the card on Home says of the unread messages: how many, and the start of the newest.
pub(crate) fn new_card(all: &Messages, contacts: &Contacts, name: &mut Text, sub: &mut Text) {
    let n = all.count_new();
    name.say(plural(n, "{} message", "{} messages|few", "{} messages"), &[&n]);
    let Some(id) = newest(all) else { return };
    let Some(r) = all.first(id) else { return };
    let _ = write!(sub, "{}: ", name_of(contacts, r.who).unwrap_or(r.who));
    all.text(id, &mut |part| {
        for c in part.chars() {
            let _ = sub.write_char(if c == '\n' || c == '\r' { ' ' } else { c });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_contact_of_a_number() {
        let mut c = Contacts::new();
        c.add("Ann", "0501234567");
        c.add("Net", "123");
        assert_eq!(name_of(&c, "+380501234567"), Some("Ann"));
        assert_eq!((name_of(&c, "123"), name_of(&c, "0123"), name_of(&c, "lifecell")), (Some("Net"), None, None));
        assert!(is_number("+380") && !is_number("lifecell") && !is_number("+"));
    }
}
