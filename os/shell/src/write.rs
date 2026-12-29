//! Writing a message: the editor for a new message and an answer, its recipients, symbols and templates.
use crate::draw::*;
use crate::lang::plural;
use crate::messages::{Line, Messages, TEXT as LONG, WHO};
use crate::sms::{bubble, check_box, is_number, who_is, whole, PEOPLE};
use crate::{Action, Host, Screen, Shell, POOL};
use core::fmt::Write;
use sc_abi::key;
use sc_gsm::tpdu::{Alphabet, Plan};
use sc_kernel::input::{self, Used};
use sc_nui::{icons, text_width, Align, Font, Obj, Ui};

const TEMPLATES: [&str; 7] = [
    "I will call you back later",
    "On my way, I will be there soon",
    "I cannot talk, please write an SMS",
    "I am leaving now",
    "Thank you!",
    "Call me when you can",
    "I am 10 minutes late",
];

/// Bytes for the texts of all templates, and of one: 160 letters of two bytes.
const TEMPLATES_ROOM: usize = 1600;
const TEMPLATE: usize = 320;
/// More would not be found again.
const MOST: usize = 30;
/// Marks the entry of a text of `TEMPLATES`, which follows the language until it is edited.
const STANDARD: u16 = 0x8000;

/// The texts to insert: the standard ones and the user's. Each is its length and the text, or the number of a standard one.
pub(crate) struct Templates {
    data: [u8; TEMPLATES_ROOM],
    len: usize,
}

impl Templates {
    /// What the saved form takes at most.
    pub const SAVED: usize = 2 + TEMPLATES_ROOM;

    pub const fn new() -> Self {
        let mut t = Templates { data: [0; TEMPLATES_ROOM], len: 2 * TEMPLATES.len() };
        let mut i = 0;
        while i < TEMPLATES.len() {
            let v = (STANDARD | i as u16).to_le_bytes();
            (t.data[2 * i], t.data[2 * i + 1]) = (v[0], v[1]);
            i += 1;
        }
        t
    }

    /// Where the entries begin and end.
    fn spans(data: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
        let mut at = 0;
        core::iter::from_fn(move || {
            let head = u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]);
            let end = at + 2 + if head & STANDARD != 0 { 0 } else { head as usize };
            Some((core::mem::replace(&mut at, end), end))
        })
    }

    pub fn count(&self) -> usize {
        Self::spans(&self.data[..self.len]).count()
    }

    pub fn get(&self, i: usize) -> Option<&str> {
        let (at, end) = Self::spans(&self.data[..self.len]).nth(i)?;
        let head = u16::from_le_bytes([self.data[at], self.data[at + 1]]);
        if head & STANDARD != 0 {
            return TEMPLATES.get((head & !STANDARD) as usize).map(|t| tr(t));
        }
        core::str::from_utf8(&self.data[at + 2..end]).ok()
    }

    /// Put `text` in the place of template `i`, or at the end. False if there is no room.
    pub fn put(&mut self, i: Option<usize>, text: &str) -> bool {
        let text = crate::messages::cut(text, TEMPLATE).as_bytes();
        let (at, end) = match i {
            Some(i) => match Self::spans(&self.data[..self.len]).nth(i) {
                Some(s) => s,
                None => return false,
            },
            None if self.count() >= MOST => return false,
            None => (self.len, self.len),
        };
        let new = at + 2 + text.len();
        if self.len - end + new > TEMPLATES_ROOM {
            return false;
        }
        self.data.copy_within(end..self.len, new);
        self.len = self.len - end + new;
        self.data[at..at + 2].copy_from_slice(&(text.len() as u16).to_le_bytes());
        self.data[at + 2..new].copy_from_slice(text);
        true
    }

    pub fn remove(&mut self, i: usize) {
        let span = Self::spans(&self.data[..self.len]).nth(i);
        if let Some((at, end)) = span {
            self.data.copy_within(end..self.len, at);
            self.len -= end - at;
        }
    }

    /// Write the saved form, a length and the entries, to `out`. Returns how long it is.
    pub fn encode(&self, out: &mut [u8]) -> usize {
        out[..2].copy_from_slice(&(self.len as u16).to_le_bytes());
        out[2..2 + self.len].copy_from_slice(&self.data[..self.len]);
        2 + self.len
    }

    /// From the saved form, which is all of `b`. `None` if it is not one.
    pub fn decode(b: &[u8]) -> Option<Self> {
        let (head, data) = b.split_first_chunk::<2>()?;
        if u16::from_le_bytes(*head) as usize != data.len() || data.len() > TEMPLATES_ROOM {
            return None;
        }
        let mut end = 0;
        for (i, (at, e)) in Self::spans(data).enumerate() {
            let known = u16::from_le_bytes([data[at], data[at + 1]]) & STANDARD == 0 || (data[at] as usize) < TEMPLATES.len() && data[at + 1] == 0x80;
            if i >= MOST || !known || core::str::from_utf8(data.get(at + 2..e)?).is_err() {
                return None;
            }
            end = e;
        }
        let mut t = Templates { data: [0; TEMPLATES_ROOM], len: data.len() };
        t.data[..data.len()].copy_from_slice(data);
        (end == data.len()).then_some(t)
    }
}

/// Cells of a page of symbols: six in a row.
const CELLS: usize = 30;
const PAGES: [(usize, &[&str]); 4] = [
    (0, &[
        ".", ",", "?", "!", "’", "\"", "-", "(", ")", "@", "/", ":", ";", "+", "=", "%", "&", "#", "*", "_", "₴", "€", "$", "…", "<", ">", "№", "§", "[", "]",
    ]),
    (0, &[
        "–", "—", "«", "»", "„", "“", "”", "‘", "•", "·", "°", "±", "×", "÷", "~", "^", "|", "\\", "{", "}", "£", "¥", "©", "®", "½", "¼", "²", "³", "¿", "¡",
    ]),
    (1, &[
        ":)", ":(", ";)", ":D", ":P", ":*", "<3", ":o", ":/", ":|", ":'(", "8)", "xD", "^_^", "-_-", "o_O", ">:(", "\\o/", ":]", "=)", "=(", ";(", "*)", "))", "((", "+1", "-1", "!!!", "???", "?!",
    ]),
    (2, &[
        "ґ", "є", "і", "ї", "Ґ", "Є", "І", "Ї", "ё", "ъ", "ы", "э", "ä", "ö", "ü", "ß", "é", "è", "ê", "ç", "ñ", "á", "à", "â", "í", "ó", "ú", "å", "æ", "ø",
    ]),
];

/// The message being written.
pub(crate) struct Written {
    to: [Line<WHO>; PEOPLE],
    people: usize,
    pub(crate) text: Line<LONG>,
    reply: bool,
    on_text: bool,
    no_word: bool,
    /// The draft it was begun from.
    draft: Option<u16>,
    /// It is no message but a template: a new one, or this one.
    pub(crate) template: Option<Option<usize>>,
    /// Where to go back to.
    pub(crate) from: Screen,
    page: usize,
    cell: usize,
    /// How far the list of people was scrolled.
    scroll: i32,
}

impl Written {
    pub const fn new() -> Self {
        Written {
            to: [const { Line::new() }; PEOPLE],
            people: 0,
            text: Line::new(),
            reply: false,
            on_text: true,
            no_word: false,
            draft: None,
            template: None,
            from: Screen::Messages,
            page: 0,
            cell: 0,
            scroll: 0,
        }
    }

    pub(crate) fn to(&self) -> &[Line<WHO>] {
        &self.to[..self.people]
    }

    fn place(&self, number: &str) -> Option<usize> {
        self.to().iter().position(|p| crate::messages::same_number(p.as_str(), number))
    }

    /// Add this recipient, or take it away. False if there are too many.
    fn turn(&mut self, number: &str) -> bool {
        match self.place(number) {
            Some(i) => {
                self.to[i..self.people].rotate_left(1);
                self.people -= 1;
            }
            None if self.people < PEOPLE => {
                self.to[self.people].set(number);
                self.people += 1;
            }
            None => return false,
        }
        true
    }

    fn is_empty(&self) -> bool {
        self.text.as_str().trim().is_empty()
    }

    /// Keep the text as a draft for everyone it was meant for, in place of the draft it was begun from.
    pub(crate) fn keep(&mut self, all: &mut Messages, now: Option<crate::clock::DateTime>) {
        input::get().accept();
        self.forget(all);
        if !self.is_empty() {
            for who in self.to() {
                all.draft(who.as_str(), self.text.as_str(), now);
            }
            if self.people == 0 {
                all.draft("", self.text.as_str(), now);
            }
        }
        self.text.len = 0;
    }

    /// The draft it was begun from is not needed any more.
    pub(crate) fn forget(&mut self, all: &mut Messages) {
        if let Some(id) = self.draft.take() {
            all.delete(id);
        }
    }
}

/// Characters written, and how many the messages it takes have room for.
pub(crate) fn letters(p: &Plan) -> (usize, usize) {
    let one = match (p.alphabet, p.parts > 1) {
        (Alphabet::Gsm7, false) => 160,
        (Alphabet::Gsm7, true) => 153,
        (Alphabet::Data, _) => 140,
        (Alphabet::Ucs2, false) => 70,
        (Alphabet::Ucs2, true) => 67,
    };
    let room = one * (p.parts as usize).max(1);
    (room.saturating_sub(p.left as usize), room)
}

/// "27/70", with this between the numbers.
pub(crate) fn used(p: &Plan) -> Text {
    let (used, room) = letters(p);
    let mut t = Text::new();
    t.say("{} of {}", &[&used, &room]);
    t
}

/// Symbols in a row.
pub(crate) const COLS: usize = if FLAT { 10 } else { 6 };

/// Height of the field for the text that begins at `top`.
fn field_h(top: i32) -> i32 {
    if COMPACT { BAR - 19 - top } else { 140 }
}

impl Shell {
    /// A message is being written: its text would be lost.
    pub(crate) fn is_writing(&self) -> bool {
        let there = match self.screen {
            Screen::WriteMessage | Screen::Whom | Screen::Symbols => true,
            Screen::Templates => self.templates_for == Screen::WriteMessage,
            Screen::MessageMenu => self.sms.under == Screen::WriteMessage,
            _ => false,
        };
        there && self.sms.draft.template.is_none() && !self.sms.draft.is_empty()
    }

    pub(crate) fn begin(&mut self, to: &str, text: &str) {
        input::get().open(true);
        let from = match self.screen {
            Screen::MessageMenu => self.sms.under,
            Screen::Templates => Screen::Folders,
            s @ (Screen::Messages | Screen::Drafts | Screen::Message | Screen::MessageInfo) => s,
            _ => Screen::Messages,
        };
        let w = &mut self.sms.draft;
        w.people = 0;
        if !to.is_empty() {
            w.turn(to);
        }
        w.text.set(text);
        (w.reply, w.on_text, w.no_word, w.draft, w.template, w.from) = (false, !to.is_empty(), false, None, None, from);
    }

    /// Begin a message to `to`, which may be empty.
    pub(crate) fn write_message<H: Host>(&mut self, ui: &mut Ui, host: &H, to: &str, text: &str, from_contact: bool) {
        self.begin(to, text);
        if from_contact {
            self.sms.draft.from = Screen::Contact;
        }
        self.show(ui, host, Screen::WriteMessage, 0)
    }

    /// Answer in the open conversation; what was begun there goes on.
    pub(crate) fn write_reply<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        let who = Line { ..self.sms.with };
        let mut ids = [0; crate::messages::MAX];
        let begun = host.messages().and_then(|all| {
            let n = all.drafts(&mut ids);
            ids[..n].iter().filter_map(|id| Some((*id, all.first(*id)?))).find(|(_, m)| crate::messages::same_number(m.who, who.as_str()))
        });
        self.begin(who.as_str(), begun.map_or("", |b| b.1.text));
        self.sms.draft.draft = begun.map(|b| b.0);
        self.sms.draft.reply = true;
        self.show(ui, host, Screen::WriteMessage, 0)
    }

    /// Go on with a draft.
    pub(crate) fn write_draft<H: Host>(&mut self, ui: &mut Ui, host: &H, id: u16) {
        let Some(m) = host.messages().and_then(|a| a.first(id)) else { return };
        self.begin(m.who, m.text);
        self.sms.draft.draft = Some(id);
        self.show(ui, host, Screen::WriteMessage, 0)
    }

    /// The templates, to insert one into what is `under` them.
    pub(crate) fn open_templates<H: Host>(&mut self, ui: &mut Ui, host: &H, under: Screen) {
        self.templates_for = under;
        self.show(ui, host, Screen::Templates, 0)
    }

    /// Write a new template, or change template `i`.
    pub(crate) fn edit_template<H: Host>(&mut self, ui: &mut Ui, host: &H, i: Option<usize>) {
        self.begin("", i.and_then(|i| self.templates.get(i)).map(|t| { let mut l = Line::<TEMPLATE>::new(); l.set(t); l }).as_ref().map_or("", |l| l.as_str()));
        (self.sms.draft.template, self.sms.draft.on_text) = (Some(i), true);
        self.show(ui, host, Screen::WriteMessage, 0)
    }

    /// Keep the template that was written. An empty one changes nothing.
    fn keep_template<H: Host>(&mut self, ui: &mut Ui, host: &H, i: Option<usize>) {
        input::get().accept();
        let w = &self.sms.draft;
        let kept = w.is_empty() || self.templates.put(i, w.text.as_str().trim());
        if !kept {
            self.show(ui, host, Screen::WriteMessage, 0);
            return self.toast(ui, "No room for more templates");
        }
        self.show(ui, host, Screen::Templates, i.unwrap_or(self.templates.count().saturating_sub(1)))
    }

    /// Back to where the message was begun.
    pub(crate) fn leave_writing<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        let sel = match self.sms.draft.from {
            Screen::Contact | Screen::CallCard => 1,
            Screen::Folders => 5,
            Screen::Messages | Screen::Drafts => self.sms.at.0,
            _ => 0,
        };
        self.show(ui, host, self.sms.draft.from, sel)
    }

    /// What was written, and for whom.
    pub(crate) fn written(&mut self) -> &mut Written {
        &mut self.sms.draft
    }

    /// The message that did not leave goes once more.
    pub(crate) fn message_sent_again<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        let who = Line { ..self.sms.with };
        self.open_talk(ui, host, who.as_str())
    }

    /// The message was handed over: show it on its way.
    pub(crate) fn message_leaves<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.sms.draft.text.len = 0;
        if self.sms.draft.people == 1 {
            let who = Line { ..self.sms.draft.to[0] };
            self.open_talk(ui, host, who.as_str())
        } else {
            self.open_messages(ui, host);
            self.toast(ui, "Sending...")
        }
    }

    /// An answer (48:863) or a new message (48:919).
    pub(crate) fn write_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let w = &self.sms.draft;
        if w.on_text {
            mode_chip(root, WIDE - 8, 23, crate::editor::mode_name().as_str());
        }
        let top = if let Some(i) = w.template {
            title(root, if i.is_some() { "Edit template" } else { "New template" });
            if !COMPACT {
                root.label(10, 44, WIDE - 40, Font::Caption, ink2(), Align::Left, tr("Text"));
            }
            pick(59, 40)
        } else if w.reply {
            title_text(root, who_is(host.contacts(), w.to[0].as_str()).as_str()).resize(WIDE - 44, 18);
            let mut ids = [0; crate::messages::MAX];
            let last = host.messages().and_then(|all| {
                let n = all.talk(w.to[0].as_str(), &mut ids);
                ids[..n].iter().rev().filter_map(|id| Some((all, all.first(*id)?))).find(|(_, m)| m.received())
            });
            if let Some((all, m)) = last.filter(|_| !FLAT) {
                let text = whole(all, m.id());
                let (lines, wide) = crate::sms::measure(text.as_str());
                // what fits above the field
                let most = 30 / sc_nui::line_height(Font::Row).min(30) + (sc_nui::line_height(Font::Row) <= 17) as i32;
                let most = if COMPACT { 1 } else { most };
                bubble(root, pick(46, 40), &m, crate::messages::cut(text.as_str(), 200), (lines.min(most), wide), false);
            }
            if !COMPACT {
                root.label(10, 100, WIDE - 40, Font::Caption, ink2(), Align::Left, tr("Your answer"));
            }
            fit(116, 86, 40)
        } else {
            title(root, "New message");
            if !COMPACT {
                root.label(10, 44, WIDE - 40, Font::Caption, ink2(), Align::Left, tr("To"));
            }
            let (under, edge) = if w.on_text { (card(), line()) } else { (raised(), sel_line()) };
            let f = root.rect(8, pick(59, 40), WIDE - 16, FIELD_H).fill(under, 6).border(edge, 1);
            f.icon(7, 7, &icons::PERSON_12, ink2());
            let mut names = Line::<120>::new();
            for (i, p) in w.to().iter().enumerate() {
                if i > 0 {
                    ", ".chars().for_each(|c| names.push(c));
                }
                who_is(host.contacts(), p.as_str()).as_str().chars().for_each(|c| names.push(c));
            }
            let (text, color) = if w.people == 0 { (tr("Choose who to write to"), ink3()) } else { (names.as_str(), ink()) };
            f.label(25, 4, WIDE - 50, Font::Body, color, Align::Left, text).ellipsis(17);
            if !COMPACT {
                root.label(10, 92, WIDE - 40, Font::Caption, ink2(), Align::Left, tr("Text"));
            }
            pick(107, 69)
        };
        if COMPACT && w.on_text {
            root.texts_until(WIDE - 44); // the state of the text entry
        }
        self.text_field(root, top);
        let mut count = Text::new();
        match sc_gsm::tpdu::plan(w.text.as_str()) {
            Some(p) => {
                let (used, room) = letters(&p);
                let _ = write!(count, "{used}/{room} · {} SMS", p.parts.max(1));
            }
            None => {
                let _ = count.write_str(tr("Too long"));
            }
        }
        root.label(pick(110, 60), top + field_h(top) + pick(4, 2), WIDE - pick(120, 70), Font::Caption, ink2(), Align::Right, count.as_str());
        self.tapping = w.on_text && input::get().tapping(self.now).is_some();
        let right = if w.on_text && w.text.len > 0 { "Erase" } else { "Cancel" };
        keys_action(root, "Options", if w.template.is_some() { "Save" } else if w.on_text { "Send" } else { "Choose" }, right);
    }

    /// The field for the text, with the words or letters to choose from in it.
    fn text_field(&self, root: Obj, top: i32) {
        let w = &self.sms.draft;
        let i = input::get();
        let (under, edge) = if w.on_text { (raised(), sel_line()) } else { (card(), line()) };
        root.rect(8, top, WIDE - 16, field_h(top)).fill(under, 6).border(edge, 1);
        let text = w.text.as_str();
        let tapped = i.tapping(self.now).filter(|_| w.on_text).map_or(0, |t| t.2);
        let composing = if w.on_text { i.composing() } else { 0 };
        let words = w.on_text && (w.no_word || i.choice().is_some());
        // the choice of words or letters is under the text
        let line = sc_nui::line_height(Font::Row);
        let room = (match () {
            _ if COMPACT => field_h(top) - 9 - if words { fit(0, 44, 26) } else if tapped > 0 { 32 } else { 0 },
            _ if words => 3 * 17,
            _ if tapped > 0 => 5 * 17,
            _ => 7 * 17,
        } / line).max(1) as usize;
        let mut lines = 0usize;
        sc_nui::wrap_lines(Font::Row, text.as_bytes(), WIDE - 34, &mut |_, _| lines += 1);
        let first = lines.saturating_sub(room);
        // the letters still being chosen begin here
        let open = text.len() - tapped.max(composing).min(text.len());
        let (mut x, mut y) = (16, top + 6);
        sc_nui::wrap_lines(Font::Row, text.as_bytes(), WIDE - 34, &mut |n, part| {
            if n < first {
                return;
            }
            y = top + 6 + (n - first) as i32 * line;
            let from = part.as_ptr() as usize - text.as_ptr() as usize;
            let (before, new) = part.split_at(open.saturating_sub(from).min(part.len()));
            let [before, new] = [before, new].map(|s| core::str::from_utf8(s).unwrap_or(""));
            x = 16 + text_width(Font::Row, before.as_bytes());
            if !before.is_empty() {
                root.label(16, y, x - 15, Font::Row, ink(), Align::Left, before);
            }
            if new.is_empty() {
                return;
            }
            let wide = text_width(Font::Row, new.as_bytes());
            if tapped > 0 {
                root.rect(x, y, wide, line).fill(accent2(), 2).label(0, 0, wide + 1, Font::Row, WHITE, Align::Left, new);
            } else {
                root.label(x, y, wide + 1, Font::Row, accent2(), Align::Left, new);
                root.rect(x, y + line - 2, wide, 1).fill(accent2(), 0);
            }
            x += wide;
        });
        if !w.on_text {
            return;
        }
        root.rect(x + 1, y, 1, line - 1).fill(accent2(), 0);
        if tapped > 0 {
            crate::editor::choices(root, top + field_h(top) - pick(34, 29), None, self.now, false);
        } else if words {
            self.words(root, top);
        }
        if !COMPACT && (words || text.is_empty()) {
            root.label(10, top + 114, WIDE - 20, Font::Caption, ink2(), Align::Center, tr("0 space · * symbols · # mode"));
        }
    }

    /// The words of the dictionary for the keys pressed.
    fn words(&self, root: Obj, top: i32) {
        let i = input::get();
        let top = top + field_h(top) - fit(76, 42, 45);
        let mut t = Text::new();
        let mut digits = Text::new();
        for d in i.typed() {
            let _ = write!(digits, "{d}");
        }
        t.say("Words for {}", &[&digits.as_str()]);
if !FLAT {
            root.label(16, top, WIDE - 90, Font::Caption, ink2(), Align::Left, t.as_str()).ellipsis(14);
        }
        let Some((choice, count)) = i.choice().filter(|_| !self.sms.draft.no_word) else {
            root.label(16, top + 20, WIDE - 40, Font::Body, warn(), Align::Left, tr("No such word"));
            return;
        };
        if count > 1 && !FLAT {
            root.icon(WIDE - 65, top + 2, &icons::CHEV_U_10, ink2());
            root.icon(WIDE - 52, top + 2, &icons::CHEV_D_10, ink2());
            root.label(WIDE - 39, top, 30, Font::Caption, ink2(), Align::Left, tr("other"));
        }
        let mut buf = [0; 48];
        let mut widths = [0; 12];
        let count = count.min(widths.len());
        for (n, w) in widths.iter_mut().enumerate().take(count) {
            let len = i.word(n, &mut buf);
            *w = text_width(Font::Caption, &buf[..len]) + 14;
        }
        let mut from = 0;
        while from < choice && widths[from..=choice].iter().map(|w| w + 6).sum::<i32>() > WIDE - 26 {
            from += 1;
        }
        let mut x = 16;
        for (n, &wide) in widths.iter().enumerate().take(count).skip(from) {
            if x + wide > WIDE - 14 && n != choice {
                break;
            }
            let len = i.word(n, &mut buf);
            let word = core::str::from_utf8(&buf[..len]).unwrap_or("");
            let chip = root.rect(x, top + 20, wide.min(WIDE - 32), 16);
            if n == choice {
                chip.fill(fill(), 8);
            }
            chip.label(7, 1, wide - 13, Font::Caption, if n == choice { WHITE } else { ink2() }, Align::Left, word);
            x += wide + 6;
        }
    }

    /// Choosing the recipients (48:973): the digits look for a name or a number, or are the number.
    pub(crate) fn whom_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let all = host.contacts();
        title(root, "To");
        let w = &self.sms.draft;
        let mut t = Text::new();
        t.say("{} chosen", &[&w.people]);
        title_note(root, t.as_str());
        let (query, len) = (self.query, self.query_len);
        let typed = &query[..len];
        let look = typed.strip_prefix(b"+").unwrap_or(typed);
        let mut n = 0;
        for i in (0..all.len()).filter(|&i| is_number(all.number(i)) && all.matches(i, look)) {
            if n < self.found.len() {
                self.found[n] = i as u16;
                n += 1;
            }
        }
        let f = root.rect(8, FIELD, WIDE - 16, FIELD_H).fill(raised(), 6).border(sel_line(), 1);
        f.icon(7, 7, &icons::SEARCH_12, ink2());
        let digits = core::str::from_utf8(typed).unwrap_or("");
        f.label(25, 5, WIDE - 110, Font::Body, ink(), Align::Left, digits);
        f.rect(25 + text_width(Font::Body, typed) + 2, 5, 1, 16).fill(accent2(), 0);
        if !typed.is_empty() {
            let mut t = Text::new();
            t.say(plural(n, "{} match", "{} matches|few", "{} matches"), &[&n]);
            f.label(WIDE - 115, 6, 90, Font::Caption, ink2(), Align::Right, t.as_str());
        }
        let mut x = 8;
        for (i, p) in w.to().iter().enumerate() {
            let name = who_is(all, p.as_str());
            let mut text = Text::new();
            let _ = text.write_str(name.as_str());
            let mut wide = text_width(Font::Caption, text.as_str().as_bytes()) + 14;
            let last = i + 1 == w.people;
            let over = x + wide > if last { WIDE - 8 } else { WIDE - 40 };
            if over {
                text = Text::new();
                let _ = write!(text, "+{}", w.people - i);
                wide = text_width(Font::Caption, text.as_str().as_bytes()) + 14;
            }
            root.rect(x, UNDER_FIELD, wide, 16).fill(fill(), 8).label(7, 1, wide - 13, Font::Caption, WHITE, Align::Left, text.as_str());
            x += wide + 6;
            if over {
                break;
            }
        }
        self.count = n + 1;
        self.sel = self.sel.min(n);
        let l = self.make_list(root, UNDER_FIELD + 20, BAR - UNDER_FIELD - 20, row2_h());
        self.pool = POOL.min(self.count);
        let end = self.count as i32 * row2_h();
        l.rect(0, end - 1, 1, 1);
        let first = self.sel.saturating_sub(self.pool / 2).min(self.count - self.pool);
        for i in first..first + self.pool {
            let slot = i % self.pool;
            self.shown[slot] = i;
            self.rows[slot] = Some(l.rect(4, i as i32 * row2_h() + 1, WIDE - 8, row2_h() - 2));
            self.fill_person(host, i);
        }
        self.scroll = self.sms.draft.scroll.min(end - (BAR - UNDER_FIELD - 20)).max(0);
        l.scroll_to(self.scroll, false);
        let chosen = self.sel > 0 && self.sms.draft.place(all.number(self.found[self.sel - 1] as usize)).is_some();
        let middle = match () {
            _ if chosen => "Unmark",
            _ if self.sel == 0 && typed.is_empty() => "",
            _ => "Add",
        };
        keys(root, "", middle, if typed.is_empty() { "Done" } else { "Erase" });
    }

    /// Draw row `i` of the people: first the number typed by hand, then the contacts.
    pub(crate) fn fill_person<H: Host>(&self, host: &H, i: usize) {
        let Some(r) = self.row_obj(i) else { return };
        r.clear();
        if i == 0 {
            let typed = core::str::from_utf8(&self.query[..self.query_len]).unwrap_or("");
            let number = phone_number(typed);
            let (name, sub) = if typed.is_empty() { (tr("Enter a number by hand"), tr("0-9 on the keypad")) } else { (number.as_str(), tr("Add this number")) };
            r.icon(6, mid2(14), &icons::KEYPAD_14, accent());
            r.label(28, 1, WIDE - 56, Font::Row, ink(), Align::Left, name).ellipsis(17);
            r.label(28, sub_y(), WIDE - 56, Font::RowSub, ink2(), Align::Left, sub).ellipsis(14);
            r.icon(WIDE - 25, mid2(12), &icons::CHEV_R_12, ink2());
            return;
        }
        let all = host.contacts();
        let who = self.found[i - 1] as usize;
        avatar(r, 4, mid2(24), 24, Some(all.name(who)));
        r.label(36, 1, WIDE - 70, Font::Row, ink(), Align::Left, all.name(who)).ellipsis(17);
        r.label(36, sub_y(), WIDE - 70, Font::RowSub, ink2(), Align::Left, phone_number(all.number(who)).as_str()).ellipsis(14);
        check_box(r, WIDE - 28, mid2(14), self.sms.draft.place(all.number(who)).is_some());
    }

    pub(crate) fn symbols<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        input::get().accept();
        self.sms.under = Screen::WriteMessage;
        (self.sms.draft.page, self.sms.draft.cell) = (0, 0);
        self.show(ui, host, Screen::Symbols, 0)
    }

    /// Symbols, smileys and letters to insert (48:1060).
    pub(crate) fn symbols_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.messages_behind(root, host);
        // the letters of the behind screen are not being chosen any more
        self.tapping = false;
        let (page, cell) = (self.sms.draft.page, self.sms.draft.cell);
        let (tab, cells) = PAGES[page];
        let b = root.rect(8, fit(60, 42, 40), WIDE - 16, fit(228, 145, 105)).fill(card(), 12).border(sel_line(), 1);
        let mut x = 9;
        for (i, name) in [tr("Symbols"), tr("Smileys"), tr("Letters")].into_iter().enumerate() {
            let w = text_width(Font::Caption, name.as_bytes()) + 14;
            if COMPACT && i != tab {
                continue; // * leads to them
            }
            let (under, color) = if i == tab { (fill(), WHITE) } else { (raised(), ink2()) };
            b.rect(x, pick(9, 6), w, 16).fill(under, 8).label(7, 1, w - 13, Font::Caption, color, Align::Left, name);
            x += w + 6;
        }
        let of = PAGES.iter().filter(|p| p.0 == tab).count();
        let at = PAGES[..page].iter().filter(|p| p.0 == tab).count() + 1;
        let mut t = Text::new();
        let _ = write!(t, "{at}/{of}");
        b.label(WIDE - 67, pick(10, 7), 40, Font::Caption, ink2(), Align::Right, t.as_str());
        for (i, s) in cells.iter().enumerate() {
            let c = b.rect(pick(9, 5) + (i % COLS) as i32 * fit(34, 24, 18), pick(33, 27) + (i / COLS) as i32 * fit(32, 23, 25), fit(32, 22, 17), pick(30, 21)).fill(raised(), 6);
            let edge = (i == cell) as i32;
            if i == cell {
                c.fill(sel(), 6).border(sel_line(), 1);
            }
            c.label(-edge, pick(6, 1) - edge, fit(32, 22, 17), Font::Body, ink(), Align::Center, s);
            if i < 9 && !COMPACT {
                let mut n = Text::new();
                let _ = write!(n, "{}", i + 1);
                c.label(23 - edge, -edge, 9, Font::Caption, ink2(), Align::Left, n.as_str());
            }
        }
        if !COMPACT {
            b.label(1, 197, WIDE - 20, Font::Caption, ink2(), Align::Center, tr("1-9 insert at once · * next"));
        }
        keys(root, "", "Insert", "Close");
        self.dialog = Some(b);
    }

    /// Texts that are often sent (48:1194).
    pub(crate) fn templates_screen(&mut self, root: Obj) {
        title(root, "Templates");
        let mut n = Text::new();
        let _ = write!(n, "{}", self.templates.count());
        title_note(root, n.as_str());
        let l = self.make_list(root, TOP, PAGE_H, row_h());
        self.count = self.templates.count();
        self.sel = self.sel.min(self.count.saturating_sub(1));
        for i in 0..self.count {
            let text = self.templates.get(i).unwrap_or("");
            let r = l.rect(4, i as i32 * row_h() + 1, WIDE - 8, row_h() - 2);
            let mut n = Text::new();
            let _ = write!(n, "{}", i + 1);
            r.label(6, pick(6, 5), 16, Font::Caption, if i == self.sel { ink() } else { ink3() }, Align::Left, n.as_str());
            r.label(24, pick(5, 4), WIDE - 38, Font::Row, ink(), Align::Left, text).ellipsis(17);
            self.rows[i] = Some(r);
        }
        if self.count == 0 {
            root.label(8, pick(150, 90), WIDE - 16, Font::Body, ink2(), Align::Center, tr("No templates"));
        }
        // while a message is being written its text must not give way to that of a template
        let change = self.templates_for != Screen::WriteMessage;
        keys(root, if change { "Options" } else { "" }, if self.count > 0 { "Insert" } else { "" }, "Back");
    }

    /// Put `s` at the end of the text and go back to it.
    fn insert<H: Host>(&mut self, ui: &mut Ui, host: &H, s: &str) {
        input::get().accept();
        let w = &mut self.sms.draft;
        s.chars().for_each(|c| w.text.push(c));
        (w.on_text, w.no_word) = (true, false);
        self.show(ui, host, Screen::WriteMessage, 0)
    }

    pub(crate) fn write_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        use Screen::*;
        let back = k == key::SOFT_R;
        match self.screen {
            Templates => match k {
                key::UP => self.step_redrawn(ui, host, -1),
                key::DOWN => self.step_redrawn(ui, host, 1),
                _ if back => self.show(ui, host, self.templates_for, 5),
                key::SOFT_L if self.templates_for != WriteMessage => self.message_options(ui, host),
                _ => {
                    let digit = crate::dial_char(k).and_then(|c| (c as usize).checked_sub(b'1' as usize));
                    let chosen = if k == key::OK { Some(self.sel) } else { digit }.and_then(|i| self.templates.get(i));
                    let mut text = Line::<TEMPLATE>::new();
                    match chosen {
                        Some(t) => text.set(t),
                        None => return Action::None,
                    }
                    let text = text.as_str();
                    if self.templates_for != WriteMessage {
                        self.write_message(ui, host, "", text, false)
                    } else {
                        let before = self.sms.draft.text.as_str();
                        if !before.is_empty() && !before.ends_with(' ') {
                            self.sms.draft.text.push(' ');
                        }
                        self.insert(ui, host, text)
                    }
                }
            },
            Symbols => {
                let w = &mut self.sms.draft;
                let cells = PAGES[w.page].1;
                match k {
                    key::LEFT => w.cell = (w.cell + CELLS - 1) % CELLS,
                    key::RIGHT => w.cell = (w.cell + 1) % CELLS,
                    key::UP => w.cell = (w.cell + CELLS - COLS) % CELLS,
                    key::DOWN => w.cell = (w.cell + COLS) % CELLS,
                    key::STAR => (w.page, w.cell) = ((w.page + 1) % PAGES.len(), 0),
                    key::OK => {
                        let s = cells[w.cell];
                        self.insert(ui, host, s);
                        return Action::None;
                    }
                    _ if back => {
                        self.show(ui, host, WriteMessage, 0);
                        return Action::None;
                    }
                    _ => {
                        if let Some(c @ b'1'..=b'9') = crate::dial_char(k) {
                            self.insert(ui, host, cells[(c - b'1') as usize]);
                        }
                        return Action::None;
                    }
                }
                self.show(ui, host, Symbols, 0)
            }
            Whom => {
                self.sms.draft.scroll = self.scroll;
                self.whom_key(ui, host, k)
            }
            WriteMessage => return self.editor_key(ui, host, k),
            _ => {}
        }
        Action::None
    }

    fn whom_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) {
        let mut sel = self.sel;
        match k {
            key::UP => return self.step_redrawn(ui, host, -1),
            key::DOWN => return self.step_redrawn(ui, host, 1),
            key::SOFT_R if self.query_len > 0 => {
                self.query_len -= 1;
                (sel, self.sms.draft.scroll) = (0, 0);
            }
            key::SOFT_R => {
                self.sms.draft.on_text = self.sms.draft.people > 0;
                return self.show(ui, host, Screen::WriteMessage, 0);
            }
            key::OK | key::CALL => {
                let mut number = Line::<WHO>::new();
                match sel {
                    0 => number.set(core::str::from_utf8(&self.query[..self.query_len]).unwrap_or("")),
                    _ => number.set(host.contacts().number(self.found[sel - 1] as usize)),
                }
                if !is_number(number.as_str()) {
                    return;
                }
                if !self.sms.draft.turn(number.as_str()) {
                    return self.toast(ui, "No more people for one message");
                }
                if self.query_len > 0 {
                    self.query_len = 0;
                    (sel, self.sms.draft.scroll) = (0, 0);
                }
            }
            _ => {
                let Some(c) = crate::dial_char(k) else { return };
                if self.query_len == 1 && self.query[0] == b'*' && c == b'*' {
                    self.query[0] = b'+';
                } else if self.query_len < self.query.len().min(WHO) {
                    self.query[self.query_len] = c;
                    self.query_len += 1;
                }
                (sel, self.sms.draft.scroll) = (0, 0);
            }
        }
        self.show(ui, host, Screen::Whom, sel)
    }

    fn choose_people<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) {
        input::get().accept();
        self.query_len = 0;
        self.sms.draft.scroll = 0;
        if let Some(c) = crate::dial_char(k) {
            self.query[0] = c;
            self.query_len = 1;
        }
        self.show(ui, host, Screen::Whom, 0)
    }

    fn editor_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let now = self.now;
        let w = &mut self.sms.draft;
        w.no_word = false;
        match k {
            key::SOFT_L => {
                input::get().accept();
                self.message_options(ui, host);
                return Action::None;
            }
            key::OK if !w.on_text => {
                self.choose_people(ui, host, k);
                return Action::None;
            }
            key::OK | key::CALL if w.template.is_some() => {
                let at = w.template.flatten();
                self.keep_template(ui, host, at);
                return Action::None;
            }
            key::OK | key::CALL => {
                input::get().accept();
                let wrong = match () {
                    _ if w.is_empty() => "The message is empty",
                    _ if sc_gsm::tpdu::plan(w.text.as_str()).is_none() => "Too long",
                    _ if w.people == 0 => {
                        self.choose_people(ui, host, k);
                        return Action::None;
                    }
                    _ => return Action::SendMessage,
                };
                self.show(ui, host, Screen::WriteMessage, 0);
                self.toast(ui, wrong);
                return Action::None;
            }
            // the words of the dictionary: the key * takes the next one
            key::UP | key::DOWN if w.on_text && input::get().choice().is_some() => {
                let count = input::get().choice().map_or(1, |c| c.1);
                for _ in 0..if k == key::DOWN { 1 } else { count - 1 } {
                    host.type_key(key::STAR, &mut w.text.buf, &mut w.text.len, now);
                }
            }
            key::UP | key::DOWN => {
                input::get().accept();
                w.on_text = w.reply || w.template.is_some() || k == key::DOWN;
            }
            key::SOFT_R if w.text.len == 0 && w.template.is_some() => {
                self.show(ui, host, Screen::Templates, self.sms.at.0);
                return Action::None;
            }
            key::SOFT_R if w.text.len == 0 || !w.on_text => {
                if w.text.len == 0 && w.draft.is_none() {
                    self.leave_writing(ui, host);
                    return Action::None;
                }
                return Action::ChangeMessages(crate::sms::Edit::Keep);
            }
            _ if !w.on_text => {
                if crate::dial_char(k).is_some() {
                    self.choose_people(ui, host, k);
                }
                return Action::None;
            }
            key::STAR if input::get().choice().is_none() => {
                self.symbols(ui, host);
                return Action::None;
            }
            _ => w.no_word = host.type_key(k, &mut w.text.buf, &mut w.text.len, now) == Used::NoWord,
        }
        self.show(ui, host, Screen::WriteMessage, 0);
        Action::None
    }
}
