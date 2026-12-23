//! The Messages screens: the list, one message, what can be done with it, and writing one.
use crate::contacts::Contacts;
use crate::draw::*;
use crate::messages::{Line, Messages, State, MAX, TEXT as LONG, WHO};
use crate::{Action, Host, Screen, Shell};
use core::fmt::Write;
use sc_abi::key;
use sc_kernel::input::{self, Used};
use sc_nui::{sym, Align, Font, Obj, Ui};

pub(crate) struct Sms {
    /// The messages in the order of the list.
    ids: [u16; MAX],
    /// The open one.
    open: u16,
    /// Row of the list to go back to.
    row: usize,
    /// How far the open one is scrolled, and can be.
    at: i32,
    end: i32,
    to: Line<WHO>,
    text: Line<LONG>,
    on_text: bool,
    no_word: bool,
    /// Where writing was begun.
    from_contact: bool,
}

impl Sms {
    pub const fn new() -> Self {
        Sms { ids: [0; MAX], open: 0, row: 0, at: 0, end: 0, to: Line::new(), text: Line::new(), on_text: false, no_word: false, from_contact: false }
    }
}

/// The contact with this number: the last nine digits decide, so that +380... and 0... are the same.
pub(crate) fn name_of<'a>(contacts: &'a Contacts, number: &str) -> Option<&'a str> {
    let tail = |s: &str| -> Option<[u8; 9]> {
        let mut d = [0; 9];
        let mut digits = s.bytes().rev().filter(u8::is_ascii_digit);
        d.iter_mut().try_for_each(|x| digits.next().map(|b| *x = b))?;
        Some(d)
    };
    (0..contacts.len()).find(|&i| contacts.number(i) == number || tail(number).is_some_and(|t| tail(contacts.number(i)) == Some(t))).map(|i| contacts.name(i))
}

fn is_number(who: &str) -> bool {
    who.bytes().any(|b| b.is_ascii_digit()) && who.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'*' | b'#'))
}

/// "22.12 20:05", or nothing if the time is not known.
fn when(t: [u8; 5]) -> Text {
    let mut s = Text::new();
    if t[1] != 0 {
        let _ = write!(s, "{:02}.{:02} {:02}:{:02}", t[2], t[1], t[3], t[4]);
    }
    s
}

impl Shell {
    pub(crate) fn messages_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Messages");
        let Some(all) = host.messages() else { return };
        let n = all.list(&mut self.sms.ids);
        self.count = n + 1;
        self.sel = self.sel.min(n);
        let l = self.make_list(root, 54, 234, 46);
        for i in 0..=n {
            let r = l.rect(2, i as i32 * 46 + 1, 219, 43);
            self.rows[i] = Some(r);
            if i == 0 {
                r.label(12, 13, 200, Font::S14, TEXT, Align::Left, tr("+  New message"));
                continue;
            }
            let id = self.sms.ids[i - 1];
            let Some(m) = all.first(id) else { continue };
            let new = all.is_new(id);
            let mut who = Text::new();
            let _ = write!(who, "{}{}", if m.received() { "" } else { "> " }, name_of(host.contacts(), m.who).unwrap_or(m.who));
            r.label(12, 4, 128, Font::S14, if new { accent() } else { TEXT }, Align::Left, who.as_str()).ellipsis(17);
            r.label(136, 6, 76, Font::S12, SUB, Align::Right, when(m.time).as_str());
            let mut line = Text::new();
            for c in m.text.chars().take(40) {
                let _ = line.write_char(if c < ' ' { ' ' } else { c });
            }
            r.label(12, 24, 200, Font::S12, if new { TEXT } else { SUB }, Align::Left, line.as_str()).ellipsis(15);
        }
        if n == 0 {
            root.label(0, 160, 240, Font::S14, SUB, Align::Center, tr("No messages"));
        }
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn message_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let Some((all, m)) = host.messages().and_then(|a| Some((a, a.first(self.sms.open)?))) else { return };
        title_text(root, name_of(host.contacts(), m.who).unwrap_or(m.who));
        let mut t = Text::new();
        let state = match m.state {
            State::New | State::Read => "",
            State::Leaving => "Being sent",
            State::Sent => "Sent",
            State::Unsure => "Not known if it arrived",
            State::Failed => "Not sent",
        };
        let _ = write!(t, "{}  {}", when(m.time).as_str(), if state.is_empty() { "" } else { tr(state) });
        root.label(0, 50, 240, Font::S12, SUB, Align::Center, t.as_str());
        let l = root.rect(8, 70, 224, 216).fill(card(), 10).scrollable();
        // the text of a message can have 255 parts; what is longer than this is cut on the screen only
        let mut text = Line::<4000>::new();
        all.text(self.sms.open, &mut |s| s.chars().for_each(|c| text.push(c)));
        let h = l.label(10, 8, 204, Font::S14, TEXT, Align::Left, text.as_str()).wrap();
        // gives the box its full scroll height
        l.rect(0, h + 15, 1, 1);
        self.sms.end = (h + 16 - 216).max(0);
        self.sms.at = self.sms.at.clamp(0, self.sms.end);
        l.scroll_to(self.sms.at, false);
        self.list = Some(l);
        softkeys(root, "Options", "Back");
    }

    pub(crate) fn message_menu_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Options");
        let failed = host.messages().and_then(|a| a.first(self.sms.open)).is_some_and(|m| !m.received());
        for (i, (ic, t)) in [(sym::EDIT, if failed { "Write again" } else { "Reply" }), (sym::TRASH, "Delete")].into_iter().enumerate() {
            let r = root.rect(8, 60 + i as i32 * 39, 224, 36);
            icon(r, Icon::Sym(ic), 14, 7, TEXT);
            r.label(50, 10, 170, Font::S14, TEXT, Align::Left, tr(t));
            self.rows[i] = Some(r);
        }
        self.count = 2;
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn delete_message_screen(&mut self, root: Obj) {
        title(root, "Messages");
        root.label(10, 130, 220, Font::S14, TEXT, Align::Center, tr("Delete this message?"));
        softkeys(root, "Delete", "Back");
    }

    pub(crate) fn write_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "New message");
        let s = &self.sms;
        let label = |y, on, t| root.label(16, y, 120, Font::S12, if on { accent() } else { SUB }, Align::Left, tr(t));
        label(50, !s.on_text, "To");
        if let Some(name) = name_of(host.contacts(), s.to.as_str()) {
            root.label(100, 50, 124, Font::S12, SUB, Align::Right, name).ellipsis(15);
        }
        let mut t = Text::new();
        let _ = write!(t, "{}{}", s.to.as_str(), if s.on_text { "" } else { "|" });
        root.rect(10, 67, 220, 34).fill(card(), 10).border(accent(), !s.on_text as i32).label(12, 9, 200, Font::S14, TEXT, Align::Left, t.as_str());
        label(107, s.on_text, "Text");
        let mut left = Text::new();
        let _ = match sc_gsm::tpdu::plan(s.text.as_str()) {
            Some(p) if p.parts == 1 => write!(left, "{}", p.left),
            _ => left.write_str(tr("Too long")),
        };
        root.label(120, 107, 104, Font::S12, SUB, Align::Right, left.as_str());
        let b = root.rect(10, 124, 220, 112).fill(card(), 10).border(accent(), s.on_text as i32).scrollable();
        let mut text = Line::<{ LONG + 1 }>::new();
        text.set(s.text.as_str());
        if s.on_text {
            text.push('|');
        }
        let h = b.label(10, 8, 198, Font::S14, TEXT, Align::Left, text.as_str()).wrap();
        b.rect(0, h + 15, 1, 1);
        b.scroll_to((h + 16 - 110).max(0), false);
        if s.on_text {
            crate::editor::input_line(root, 243, s.no_word);
        } else {
            root.label(0, 246, 240, Font::S12, SUB, Align::Center, tr("Press * twice for +"));
            root.label(0, 266, 240, Font::S12, SUB, Align::Center, tr("Up and Down change field"));
        }
        let empty = if s.on_text { s.text.len == 0 } else { s.to.len == 0 };
        softkeys(root, "Send", if empty { "Cancel" } else { "Delete" });
    }

    /// Begin a message to `to`, which may be empty.
    pub(crate) fn write_message<H: Host>(&mut self, ui: &mut Ui, host: &H, to: &str, text: &str, from_contact: bool) {
        input::get().open(true);
        self.sms.to.set(to);
        self.sms.text.set(text);
        (self.sms.on_text, self.sms.no_word, self.sms.from_contact) = (!to.is_empty(), false, from_contact);
        self.show(ui, host, Screen::WriteMessage, 0)
    }

    /// What was written: for whom, and the text.
    pub(crate) fn written(&self) -> (&str, &str) {
        (self.sms.to.as_str(), self.sms.text.as_str())
    }

    pub(crate) fn open_message<H: Host>(&mut self, ui: &mut Ui, host: &H, id: u16) {
        (self.sms.open, self.sms.at) = (id, 0);
        self.show(ui, host, Screen::Message, 0)
    }

    /// The keys of all these screens.
    pub(crate) fn messages_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        use Screen::*;
        let ok = matches!(k, key::OK | key::SOFT_L | key::CALL);
        let back = k == key::SOFT_R;
        match self.screen() {
            Messages => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok && self.sel == 0 => self.write_message(ui, host, "", "", false),
                _ if ok => {
                    self.sms.row = self.sel;
                    let id = self.sms.ids[self.sel - 1];
                    self.open_message(ui, host, id);
                    return Action::ReadMessage(id);
                }
                _ => {}
            },
            Message => match k {
                key::UP | key::DOWN => {
                    let by = if k == key::UP { -72 } else { 72 };
                    self.sms.at = (self.sms.at + by).clamp(0, self.sms.end);
                    if let Some(l) = self.list {
                        l.scroll_to(self.sms.at, self.animate);
                    }
                }
                _ if back => self.show(ui, host, Messages, self.sms.row),
                _ if ok => self.show(ui, host, MessageMenu, 0),
                _ => {}
            },
            MessageMenu => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Message, 0),
                _ if ok && self.sel == 1 => self.show(ui, host, DeleteMessage, 0),
                _ if ok => {
                    let Some(m) = host.messages().and_then(|a| a.first(self.sms.open)) else { return Action::None };
                    if is_number(m.who) {
                        self.write_message(ui, host, m.who, if m.received() { "" } else { m.text }, false)
                    } else {
                        self.toast(ui, "It has no number to answer")
                    }
                }
                _ => {}
            },
            DeleteMessage if back => self.show(ui, host, MessageMenu, 1),
            DeleteMessage if ok => return Action::DeleteMessage(self.sms.open),
            WriteMessage => return self.write_key(ui, host, k),
            _ => {}
        }
        Action::None
    }

    fn write_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let now = self.now;
        let s = &mut self.sms;
        s.no_word = false;
        let mut cancel = false;
        match k {
            key::SOFT_L | key::CALL => {
                input::get().accept();
                let one = sc_gsm::tpdu::plan(s.text.as_str()).is_some_and(|p| p.parts == 1);
                let wrong = match () {
                    _ if !is_number(s.to.as_str()) => Some("Enter the number"),
                    _ if s.text.len == 0 => Some("The message is empty"),
                    _ if !one => Some("Too long for one message"),
                    _ => None,
                };
                let Some(wrong) = wrong else { return Action::SendMessage };
                self.show(ui, host, Screen::WriteMessage, 0);
                self.toast(ui, wrong);
                return Action::None;
            }
            key::UP | key::DOWN | key::OK => {
                input::get().accept();
                s.on_text = !s.on_text;
            }
            _ if s.on_text => match host.type_key(k, &mut s.text.buf, &mut s.text.len, now) {
                Used::No => cancel = k == key::SOFT_R,
                used => s.no_word = used == Used::NoWord,
            },
            key::SOFT_R if s.to.len > 0 => s.to.len -= 1,
            key::SOFT_R => cancel = true,
            key::STAR if s.to.as_str() == "*" => s.to.set("+"),
            _ => {
                if let Some(c) = crate::dial_char(k) {
                    s.to.push(c as char);
                }
            }
        }
        match cancel {
            true if self.sms.from_contact => self.show(ui, host, Screen::Contact, 1),
            true => self.show(ui, host, Screen::Messages, 0),
            false => self.show(ui, host, Screen::WriteMessage, 0),
        }
        Action::None
    }
}

/// The notice about unread messages.
pub(crate) fn new_messages(all: &Messages) -> Option<Text> {
    let n = all.count_new();
    let mut t = Text::new();
    t.say("New messages: {}", &[&n]);
    (n > 0).then_some(t)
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
