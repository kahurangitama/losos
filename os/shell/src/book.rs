//! The contact screens: the list with its letters, the favourites on their keys, the card and what can be done with it.
use crate::contacts::{self, Match, CYRILLIC, LATIN};
use crate::draw::*;
use crate::{dial_char, key, Action, Host, Screen, Shell, POOL};
use sc_nui::{icons, Align, Font, Obj, Ui};

/// How long the letters stay after the last key.
const JUMP_MS: u32 = 2500;
/// Height of the line with a letter.
const LETTER: i32 = 20;

/// State of the contact screens.
pub(crate) struct Book {
    /// Where the list was when another screen took its place: the selection and the scroll.
    at: (usize, i32),
    /// The row of the list begins a new letter, by slot.
    headed: [bool; POOL],
    /// The letter the list jumps to: a key (0 for key 2) and the letter on it; and until when it is asked for.
    jump: Option<(usize, usize)>,
    jump_until: u32,
    /// A contact is being chosen for this key.
    pick: Option<u8>,
    /// The screen the options were opened from.
    from: Screen,
}

impl Book {
    pub const fn new() -> Self {
        Book { at: (0, 0), headed: [false; POOL], jump: None, jump_until: 0, pick: None, from: Screen::Contacts }
    }
}

/// What can be done with a contact.
#[derive(Clone, Copy, PartialEq)]
enum Do {
    Call,
    Write,
    Favourite,
    New,
    Edit,
    Delete,
}

fn alphabet() -> contacts::Alphabet {
    // the first letters of keys 2 to 9
    if tr("ADGJMPTW").starts_with('А') { CYRILLIC } else { LATIN }
}

/// The key a letter is on, 0 for key 2, and its place there.
fn key_of(letter: char) -> Option<(usize, usize)> {
    [CYRILLIC, LATIN].iter().find_map(|a| (0..8).find_map(|k| Some((k, a[k].chars().position(|c| c == letter)?))))
}

impl Shell {
    pub(crate) fn open_contacts<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.query_len = 0;
        self.book = Book::new();
        self.show(ui, host, Screen::Contacts, 0);
    }

    fn back_to_list<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, Screen::Contacts, self.book.at.0)
    }

    /// The list, or what the typed digits find in it.
    pub(crate) fn contacts<H: Host>(&mut self, root: Obj, host: &H) {
        let all = host.contacts();
        self.count = 0;
        for i in 0..all.len() {
            if all.matches(i, &self.query[..self.query_len]) {
                self.found[self.count] = i as u16;
                self.count += 1;
            }
        }
        self.sel = self.sel.min(self.count.saturating_sub(1));
        let searching = self.query_len > 0;
        let mut note = Text::new();
        if searching {
            title(root, "Search contacts");
            note.say("found {}", &[&self.count]);
            self.search_field(root);
        } else if let Some(k) = self.book.pick {
            title(root, "Choose a contact");
            note.say("key {}", &[&k]);
        } else {
            title(root, "Contacts");
            note.say("{}", &[&all.len()]);
            tabs(root, &[tr("All"), tr("Favourites")], 0);
        }
        title_note(root, note.as_str());
        if self.count == 0 {
            root.label(8, pick(150, 90), WIDE - 16, Font::Body, ink2(), Align::Center, tr(if searching { "No matches" } else { "No contacts" }));
            if !searching {
                root.label(8, pick(172, 112), WIDE - 16, Font::Caption, ink3(), Align::Center, tr("Add one, or put .vcf files in the"));
                root.label(8, pick(186, 126), WIDE - 16, Font::Caption, ink3(), Align::Center, tr("vCard folder on the memory card"));
            }
        } else {
            let (y, w) = if searching { (UNDER_FIELD, WIDE) } else { (UNDER_TABS, WIDE - 16) };
            let l = self.make_list(root, y, BAR - y, row2_h());
            l.resize(w, BAR - y);
            if !searching {
                self.letter_index(root, host);
            }
            self.pool = POOL.min(self.count);
            // gives the list its full height
            let end = self.contact_top(host, self.count - 1) + row2_h();
            l.rect(0, end - 1, 1, 1);
            let first = self.sel.saturating_sub(self.pool / 2).min(self.count - self.pool);
            for i in first..first + self.pool {
                let slot = i % self.pool;
                self.shown[slot] = i;
                self.rows[slot] = Some(l.rect(4, 0, if searching { WIDE - 8 } else { WIDE - 31 }, row2_h() - 2));
                self.row_text[slot] = Some(l.rect(0, 0, WIDE - 20, LETTER));
                self.place_contact(host, i, slot);
            }
            self.scroll = self.book.at.1.min(end - (BAR - y)).max(0);
            l.scroll_to(self.scroll, false);
        }
        let open = if self.count == 0 { "" } else if self.book.pick.is_some() { "Select" } else { "Open" };
        keys(root, if self.book.pick.is_some() { "" } else { "Options" }, open, if searching { "Erase" } else { "Back" });
        if let Some(at) = self.book.jump {
            self.letter_box(root, at);
        }
    }

    fn search_field(&self, root: Obj) {
        let f = root.rect(8, FIELD, WIDE - 16, FIELD_H).fill(raised(), 6).border(sel_line(), 1);
        f.icon(7, 7, &icons::SEARCH_12, ink2());
        let digits = core::str::from_utf8(&self.query[..self.query_len]).unwrap_or("");
        f.label(25, 5, WIDE - 80, Font::Body, ink(), Align::Left, digits);
        f.rect(25 + sc_nui::text_width(Font::Body, digits.as_bytes()) + 2, 5, 1, 16).fill(accent2(), 0);
        mode_chip(f, WIDE - 23, 6, "T9");
    }

    /// The first letter of every key down the right side, with the key of the selected contact.
    fn letter_index<H: Host>(&self, root: Obj, host: &H) {
        let bar = root.rect(WIDE - 15, UNDER_TABS - pick(22, 14), 13, fit(248, 144, 106)).fill(card(), 4);
        let now = key_of(host.contacts().initial(self.found[self.sel] as usize)).map(|k| k.0);
        for (k, letters) in alphabet().iter().enumerate() {
            let y = k as i32 * fit(31, 18, 13);
            let first = &letters[..letters.chars().next().map_or(0, |c| c.len_utf8())];
            if now == Some(k) {
                let b = bar.rect(0, y, 13, fit(31, 18, 13)).fill(off(), 4);
                b.label(0, fit(3, 1, -1), 13, Font::Caption, ink(), Align::Center, first);
                let mut t = Text::new();
                t.say("{}", &[&(k + 2)]);
                if !COMPACT {
                    b.label(0, 17, 13, Font::Caption, accent2(), Align::Center, t.as_str());
                }
            } else {
                bar.label(0, y + fit(9, 1, -1), 13, Font::Caption, ink2(), Align::Center, first);
            }
        }
    }

    /// The letters of a key, one of them chosen.
    fn letter_box(&self, root: Obj, (k, n): (usize, usize)) {
        let letters = alphabet()[k];
        let mut buf = [0; 4];
        let b = root.rect(pick(28, 8), fit(104, 58, 40), WIDE - pick(64, 16), fit(124, 126, 98)).fill(card(), 12).border(sel_line(), 1);
        let big = letters.chars().nth(n).unwrap_or(' ').encode_utf8(&mut buf);
        b.label(0, 9, WIDE - pick(66, 18), Font::Clock, ink(), Align::Center, big);
        let count = letters.chars().count() as i32;
        // the digit, then a column for each letter
        let w = 24 + count * 14;
        let row = b.rect((WIDE - pick(66, 18) - w) / 2, 61, w, 25).fill(off(), 6).border(line(), 1);
        let mut t = Text::new();
        t.say("{}", &[&(k + 2)]);
        row.label(8, 5, 8, Font::Caption, ink2(), Align::Left, t.as_str());
        for (i, c) in letters.chars().enumerate() {
            let x = 17 + i as i32 * 14;
            let c = contacts::lower(c).encode_utf8(&mut buf);
            if i == n {
                row.rect(x, 3, 12, 17).fill(accent2(), 2);
            }
            row.label(x, 3, 12, Font::Body, if i == n { WHITE } else { ink() }, Align::Center, c);
        }
        let mut t = Text::new();
        t.say("{} again: the next letter", &[&(k + 2)]);
        if COMPACT {
            return; // the hint has no room
        }
        b.label(4, 97, WIDE - pick(74, 26), Font::Caption, ink2(), Align::Center, t.as_str());
    }

    fn headed<H: Host>(&self, host: &H, i: usize) -> bool {
        let all = host.contacts();
        self.query_len == 0 && (i == 0 || all.initial(i) != all.initial(i - 1))
    }

    /// Where the row of item `i` begins in the list, below its letter.
    fn contact_top<H: Host>(&self, host: &H, i: usize) -> i32 {
        i as i32 * row2_h() + LETTER * (0..=i).filter(|&i| self.headed(host, i)).count() as i32
    }

    /// Point a row of the list, and the letter above it, at item `i`.
    pub(crate) fn place_contact<H: Host>(&mut self, host: &H, i: usize, slot: usize) {
        let top = self.contact_top(host, i);
        let headed = self.headed(host, i);
        self.book.headed[slot] = headed;
        let (Some(r), Some(head)) = (self.rows[slot], self.row_text[slot]) else { return };
        r.set_y(top + 1);
        head.clear();
        head.set_y(top - LETTER);
        if headed {
            let mut buf = [0; 4];
            let letter = host.contacts().initial(i).encode_utf8(&mut buf);
            head.label(10, 3, 12, Font::Caption, info(), Align::Left, letter);
            head.rect(24, 10, WIDE - 49, 1).fill(line(), 0);
        }
        self.fill_contact(host, i);
    }

    /// The extent of the selected row of the list with the letter above it.
    pub(crate) fn contact_span(&self) -> Option<(i32, i32)> {
        let (_, y, _, _) = self.row_obj(self.sel)?.geom();
        let headed = self.book.headed.get(self.sel % self.pool) == Some(&true);
        Some((y - 1 - if headed { LETTER } else { 0 }, y - 1 + row2_h()))
    }

    /// Draw the row of item `i`: the selected one has other signs.
    pub(crate) fn fill_contact<H: Host>(&self, host: &H, i: usize) {
        let Some(r) = self.row_obj(i) else { return };
        r.clear();
        let all = host.contacts();
        let who = self.found[i] as usize;
        let (name, number) = (all.name(who), all.number(who));
        let searching = self.query_len > 0;
        let (in_name, in_number) = match all.find(who, &self.query[..self.query_len]).filter(|_| searching) {
            Some(Match::Name(a, n)) => (Some((a, n)), None),
            Some(Match::Number(a, n)) => (None, Some(part_in_groups(number, (a, n)))),
            None => (None, None),
        };
        avatar(r, 4, mid2(24), 24, Some(name));
        let mut w = if searching { WIDE - 50 } else { WIDE - 73 };
        if !searching && i == self.sel {
            w = WIDE - 92;
            r.icon(WIDE - 50, mid2(14) + 1, &icons::PHONE_13, good());
        } else if !searching && all.key(who) != 0 {
            w = WIDE - 89;
            r.icon(WIDE - 47, mid2(10), &icons::STAR_10, warn());
        }
        marked(r, 36, 1, w, Font::Row, ink(), name, in_name);
        let grouped = phone_number(number);
        marked(r, 36, sub_y(), w, Font::RowSub, ink2(), if number.is_empty() { tr("No number") } else { grouped.as_str() }, in_number);
    }

    /// The favourites on the keys that call them (42:1229).
    pub(crate) fn favourites_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let all = host.contacts();
        self.sel = self.sel.min(8);
        if COMPACT {
            // the pictures have no room for a name: that of the chosen one stands above
            title_text(root, all.favourite(self.sel as u8 + 1).map_or(tr(if self.sel == 0 { "Voicemail" } else { "Favourites" }), |c| all.name(c)));
        } else {
            title(root, "Contacts");
            let mut t = Text::new();
            t.say("{}", &[&all.len()]);
            title_note(root, t.as_str());
        }
        tabs(root, &[tr("All"), tr("Favourites")], 1);
        if !COMPACT {
            root.label(10, 68, WIDE - 18, Font::Caption, ink2(), Align::Left, tr("Hold the digit on the home screen")).ellipsis(14);
        }
        self.sel = self.sel.min(8);
        for i in 0..9 {
            let (n, on) = (i as i32, i == self.sel);
            let who = all.favourite(i as u8 + 1);
            let b = root.rect(8 + n % 3 * fit(76, 53, 67), fit(86, 58, 58) + n / 3 * fit(70, 44, 30), fit(72, 49, 63), fit(66, 42, 29));
            if on {
                b.fill(sel(), 8).border(sel_line(), 1);
            } else if who.is_some() || i == 0 {
                b.fill(card(), 8).border(line(), 1);
            } else {
                b.fill_opa(bg(), 0, 8).border(line(), 1).dashed();
            }
            let name = match who {
                Some(c) => {
                    avatar(b, fit(21, 16, 25), fit(9, 7, 1), fit(28, 28, 26), Some(all.name(c)));
                    all.name(c).split(' ').next().unwrap_or("")
                }
                None if i == 0 => {
                    b.rect(fit(21, 16, 25), fit(9, 7, 0), 28, 28).fill(off(), 14).icon(7, 7, &icons::PHONE_14, info());
                    tr("Voicemail")
                }
                None => {
                    b.icon(fit(28, 20, 31), fit(16, 14, 7), &icons::PLUS_14, ink2());
                    tr("Assign")
                }
            };
            let color = if on { ink() } else { ink2() };
            if !COMPACT {
                b.label(2, 45, 66, Font::Caption, color, Align::Center, name).ellipsis(14);
            }
            let chip = b.rect(pick(4, 2), fit(4, 2, 5), 16, 16).fill(off(), 4).border(ink3(), 1);
            let mut t = Text::new();
            t.say("{}", &[&(i + 1)]);
            chip.label(-1, 0, 16, Font::Caption, ink(), Align::Center, t.as_str());
            b.rect(pick(15, 13), fit(6, 4, 7), 3, 3).fill(accent2(), 1);
        }
        let who = all.favourite(self.sel as u8 + 1);
        keys(root, if who.is_some() { "Options" } else { "" }, if who.is_some() { "Dial" } else if self.sel == 0 { "" } else { "Assign" }, "Back");
    }

    /// The card of a contact (41:1155). Item 0 is the number, 1 to 4 are the tiles above it.
    pub(crate) fn contact_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let all = host.contacts();
        let i = self.contact;
        if i >= all.len() {
            return; // an empty book
        }
        let mut t = Text::new();
        t.say("{} of {}", &[&(i + 1), &all.len()]);
        let note = sc_nui::text_width(Font::Caption, t.as_str().as_bytes());
        root.label(8, 21, WIDE - 24 - note, Font::Title, ink(), Align::Left, all.name(i)).ellipsis(18);
        title_note(root, t.as_str());
        avatar(root, if FLAT { 8 } else { (WIDE - 40) / 2 }, pick(44, 41), 40, Some(all.name(i)));
        let favourite = all.key(i) != 0;
        if favourite && !COMPACT {
            let name = tr("favourite");
            let w = sc_nui::text_width(Font::Caption, name.as_bytes());
            let x = (WIDE - 14 - w) / 2;
            root.icon(x, 90, &icons::STAR_10, warn());
            root.label(x + 14, 88, w + 1, Font::Caption, ink2(), Align::Left, name);
        }
        self.sel = self.sel.min(4);
        let tiles = [
            (&icons::PHONE_14, good(), "Call it"),
            (&icons::MESSAGE_14, accent(), "SMS"),
            (&icons::EDIT_14, info(), "Edit"),
            (&icons::STAR_14, if favourite { warn() } else { ink3() }, "Favourite"),
        ];
        for (n, (ic, color, name)) in tiles.into_iter().enumerate() {
            let on = self.sel == n + 1;
            let b = root.rect(fit(8, 8, 56) + n as i32 * pick(57, 40), fit(104, 86, 48), pick(53, 35), pick(36, 26)).fill(if on { sel() } else { card() }, 8).border(if on { sel_line() } else { line() }, 1);
            b.icon(pick(19, 9), pick(4, 5), ic, color);
            if !COMPACT {
                b.label(0, 19, 51, Font::Caption, if on { ink() } else { ink2() }, Align::Center, tr(name));
            } else if on {
                // what the chosen sign does, once for all of them
                root.label(8, fit(0, 158, 126), WIDE - 16, Font::Caption, ink2(), Align::Center, tr(name));
            }
        }
        let r = root.rect(4, fit(145, 118, 87), WIDE - 8, pick(ROW2 - 2, 35));
        r.icon(6, 10, &icons::PHONE_14, if self.sel == 0 { WHITE } else { accent() });
        let number = phone_number(all.number(i));
        r.label(28, 1, WIDE - 44, Font::Body, ink(), Align::Left, if number.as_str().is_empty() { tr("No number") } else { number.as_str() });
        r.label(28, 18, WIDE - 44, Font::Caption, ink2(), Align::Left, tr("Mobile"));
        if self.sel == 0 {
            (self.rows[0], self.count) = (Some(r), 1);
        }
        keys(root, "Options", if self.sel == 0 { "Dial" } else { "Select" }, "Back");
    }

    /// What the options offer: everything for the contact they are about, and to add one.
    fn contact_ops<H: Host>(&self, host: &H) -> &'static [Do] {
        if self.contact < host.contacts().len() {
            &[Do::Call, Do::Write, Do::Favourite, Do::New, Do::Edit, Do::Delete]
        } else {
            &[Do::New]
        }
    }

    /// Draw the screen the options were opened from, as it was, for what stands above it.
    fn contact_behind<H: Host>(&mut self, root: Obj, host: &H) {
        let sel = self.sel;
        match self.book.from {
            Screen::Contact => {
                self.sel = 0;
                self.contact_screen(root, host)
            }
            Screen::Favourites => {
                self.sel = (host.contacts().key(self.contact) as usize).saturating_sub(1);
                self.favourites_screen(root, host)
            }
            _ => {
                self.sel = self.book.at.0;
                self.contacts(root, host)
            }
        }
        self.behind(root);
        self.sel = sel;
    }

    pub(crate) fn contact_menu_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.contact_behind(root, host);
        let all = host.contacts();
        let ops = self.contact_ops(host);
        let mut items = [("", ""); 6];
        for (item, op) in items.iter_mut().zip(ops) {
            *item = match op {
                Do::Call => (tr("Call"), tr("green")),
                Do::Write => (tr("Write an SMS"), ""),
                Do::Favourite if all.key(self.contact) != 0 => (tr("Remove from favourites"), ""),
                Do::Favourite => (tr("Add to favourites"), ""),
                Do::New => (tr("New contact"), ""),
                Do::Edit => (tr("Edit"), ""),
                Do::Delete => (tr("Delete"), ""),
            };
        }
        let name = if self.contact < all.len() { all.name(self.contact) } else { tr("Contacts") };
        self.options(root, (176, 164), name, &items[..ops.len()]);
    }

    pub(crate) fn delete_contact_screen<H: Host>(&mut self, root: Obj, host: &H) {
        self.contact_behind(root, host);
        let mut t = Text::new();
        if self.contact < host.contacts().len() {
            t.say("{} will be gone from the phone.", &[&host.contacts().name(self.contact)]);
        }
        self.question_at(root, 102, "Delete the contact?", t.as_str(), "Delete");
    }

    pub(crate) fn call_contact<H: Host>(&mut self, ui: &mut Ui, host: &H, i: usize) -> Action {
        self.number_len = 0;
        for b in host.contacts().number(i).bytes().take(self.number.len()) {
            self.number[self.number_len] = b;
            self.number_len += 1;
        }
        if self.number_len == 0 {
            self.toast(ui, "No number");
        }
        self.place_call(ui)
    }

    /// The favourite of digit `d` was asked for on Home.
    pub fn speed_dial<H: Host>(&mut self, ui: &mut Ui, host: &H, d: u8) -> Action {
        host.contacts().favourite(d).map_or(Action::None, |i| self.call_contact(ui, host, i))
    }

    /// Do something with contact `self.contact`.
    fn contact_do<H: Host>(&mut self, ui: &mut Ui, host: &H, what: Do) -> Action {
        let all = host.contacts();
        let i = self.contact;
        match what {
            Do::New => {
                self.editor.open(None, "", "");
                self.show(ui, host, Screen::EditContact, 0);
            }
            _ if i >= all.len() => {}
            Do::Call => return self.call_contact(ui, host, i),
            Do::Write if all.number(i).is_empty() => self.toast(ui, "No number"),
            Do::Write => self.write_message(ui, host, all.number(i), "", true),
            Do::Favourite if all.key(i) != 0 => return Action::Favourite(i, 0),
            Do::Favourite => match all.free_key() {
                Some(k) => return Action::Favourite(i, k),
                None => self.toast(ui, "All the keys are taken"),
            },
            Do::Edit => {
                self.editor.open(Some(i), all.name(i), all.number(i));
                self.show(ui, host, Screen::EditContact, 0)
            }
            Do::Delete => self.show(ui, host, Screen::DeleteContact, 0),
        }
        Action::None
    }

    /// Back to where the options were opened, or the card or the list was left.
    pub(crate) fn contact_back<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        if self.screen == Screen::EditContact && self.contact >= host.contacts().len() && core::mem::take(&mut self.journal.left) {
            return self.show(ui, host, Screen::CallCard, 2);
        }
        match self.book.from {
            Screen::Favourites => self.show(ui, host, Screen::Favourites, (host.contacts().key(self.contact) as usize).saturating_sub(1)),
            Screen::Contact if self.contact < host.contacts().len() => self.show(ui, host, Screen::Contact, 0),
            _ => self.back_to_list(ui, host),
        }
    }

    /// The favourites have changed and are saved: say so where it was asked for.
    pub(crate) fn favourite_set<H: Host>(&mut self, ui: &mut Ui, host: &H, i: usize, message: &str) {
        self.back = true;
        if let Some(k) = self.book.pick.take() {
            self.query_len = 0;
            self.show(ui, host, Screen::Favourites, k as usize - 1);
        } else if host.contacts().key(i) == 0 && self.book.from == Screen::Favourites {
            self.show(ui, host, Screen::Favourites, 0);
        } else {
            self.contact_back(ui, host);
        }
        self.toast(ui, message);
    }

    /// The book has changed: show it at contact `i`.
    pub(crate) fn contacts_changed<H: Host>(&mut self, ui: &mut Ui, host: &H, i: usize) {
        self.query_len = 0;
        self.back = true;
        self.book.at = (i, 0);
        self.back_to_list(ui, host);
    }

    /// The letters go away by themselves.
    pub(crate) fn jump_expires<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        if self.screen == Screen::Contacts && self.book.jump.is_some() && self.now.wrapping_sub(self.book.jump_until) < u32::MAX / 2 {
            self.end_jump(ui, host);
        }
    }

    fn end_jump<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.book.jump = None;
        self.book.at = (self.sel, self.scroll);
        self.back_to_list(ui, host);
    }

    fn jump_to<H: Host>(&mut self, ui: &mut Ui, host: &H, (k, n): (usize, usize)) {
        self.book.jump = Some((k, n));
        self.book.jump_until = self.now.wrapping_add(JUMP_MS);
        let sel = alphabet()[k].chars().nth(n).map_or(self.sel, |c| host.contacts().at_letter(c));
        // the letter goes to the top of the list
        self.book.at = (sel, self.contact_top(host, sel) - LETTER);
        self.back_to_list(ui, host);
    }

    fn jump_key<H: Host>(&mut self, ui: &mut Ui, host: &H, (k, n): (usize, usize), pressed: u16) {
        match dial_char(pressed) {
            Some(d @ b'2'..=b'9') => {
                let d = (d - b'2') as usize;
                let n = if d == k { (n + 1) % alphabet()[k].chars().count() } else { 0 };
                self.jump_to(ui, host, (d, n))
            }
            _ => self.end_jump(ui, host),
        }
    }

    /// The keys of all these screens.
    pub(crate) fn book_key<H: Host>(&mut self, ui: &mut Ui, host: &mut H, k: u16) -> Action {
        use Screen::*;
        let back = k == key::SOFT_R;
        match self.screen {
            Contacts => {
                if let Some(at) = self.book.jump {
                    self.jump_key(ui, host, at, k);
                    return Action::None;
                }
                self.book.at = (self.sel, self.scroll);
                let who = (self.count > 0).then(|| self.found[self.sel] as usize);
                self.contact = who.unwrap_or(usize::MAX);
                match (k, who) {
                    (key::UP, _) => self.step(host, -1),
                    (key::DOWN, _) => self.step(host, 1),
                    _ if back && self.query_len > 0 => {
                        self.query_len -= 1;
                        self.book.at = (0, 0);
                        self.show(ui, host, Contacts, 0)
                    }
                    _ if back => match self.book.pick.take() {
                        Some(key) => self.show(ui, host, Favourites, key as usize - 1),
                        None => self.show(ui, host, Menu, self.menu_sel),
                    },
                    (key::OK, Some(i)) => match self.book.pick {
                        Some(key) => return Action::Favourite(i, key),
                        None => self.show(ui, host, Contact, 0),
                    },
                    (key::CALL, Some(i)) => return self.call_contact(ui, host, i),
                    (key::SOFT_L, _) if self.book.pick.is_none() => {
                        self.book.from = Contacts;
                        self.show(ui, host, ContactMenu, 0)
                    }
                    (key::LEFT, _) if self.query_len == 0 && self.book.pick.is_none() => self.show(ui, host, Favourites, 1),
                    (key::RIGHT, Some(i)) if self.query_len == 0 => {
                        let at = key_of(host.contacts().initial(i)).unwrap_or((0, 0));
                        self.jump_to(ui, host, at)
                    }
                    _ => {
                        if let Some(c @ b'0'..=b'9') = dial_char(k).filter(|_| self.query_len < self.query.len()) {
                            self.query[self.query_len] = c;
                            self.query_len += 1;
                            self.book.at = (0, 0);
                            self.show(ui, host, Contacts, 0)
                        }
                    }
                }
            }
            Favourites => {
                let sel = self.sel;
                let who = host.contacts().favourite(sel as u8 + 1);
                let to = match k {
                    key::UP => (sel + 6) % 9,
                    key::DOWN => (sel + 3) % 9,
                    key::LEFT if sel % 3 > 0 => sel - 1,
                    key::RIGHT if sel % 3 < 2 => sel + 1,
                    _ if back => {
                        self.show(ui, host, Menu, self.menu_sel);
                        return Action::None;
                    }
                    key::LEFT | key::RIGHT => {
                        self.back = k == key::LEFT;
                        self.back_to_list(ui, host);
                        return Action::None;
                    }
                    key::OK | key::CALL => {
                        match who {
                            Some(i) => return self.call_contact(ui, host, i),
                            None if sel == 0 => self.toast(ui, "No voicemail number is set"),
                            None if host.contacts().is_empty() => self.toast(ui, "No contacts"),
                            None => {
                                self.query_len = 0;
                                (self.book.pick, self.book.at) = (Some(sel as u8 + 1), (0, 0));
                                self.back_to_list(ui, host)
                            }
                        }
                        return Action::None;
                    }
                    key::SOFT_L => {
                        if let Some(i) = who {
                            (self.contact, self.book.from) = (i, Favourites);
                            self.show(ui, host, ContactMenu, 0);
                        }
                        return Action::None;
                    }
                    _ => match dial_char(k) {
                        Some(d @ b'1'..=b'9') => (d - b'1') as usize,
                        _ => return Action::None,
                    },
                };
                self.show(ui, host, Favourites, to)
            }
            Contact => match (k, self.sel) {
                _ if back && core::mem::take(&mut self.journal.left) => self.show(ui, host, CallCard, 2),
                _ if back => self.back_to_list(ui, host),
                (key::SOFT_L, _) => {
                    self.book.from = Contact;
                    self.show(ui, host, ContactMenu, 0)
                }
                (key::UP, 0) => self.show(ui, host, Contact, 1),
                (key::DOWN | key::UP, 1..) => self.show(ui, host, Contact, 0),
                (key::LEFT, 1..) => self.show(ui, host, Contact, (self.sel + 2) % 4 + 1),
                (key::RIGHT, 1..) => self.show(ui, host, Contact, self.sel % 4 + 1),
                (key::CALL, _) | (key::OK, 0 | 1) => return self.contact_do(ui, host, Do::Call),
                (key::OK, n) => {
                    self.book.from = Contact;
                    return self.contact_do(ui, host, [Do::Write, Do::Edit, Do::Favourite][n.min(4) - 2]);
                }
                _ => {}
            },
            ContactMenu => {
                if back {
                    self.contact_back(ui, host);
                } else if k == key::CALL {
                    return self.contact_do(ui, host, Do::Call);
                } else if let Some(i) = self.options_key(ui, host, k) {
                    return self.contact_do(ui, host, self.contact_ops(host)[i]);
                }
            }
            DeleteContact => {
                if back {
                    self.contact_back(ui, host)
                } else if k == key::OK {
                    return Action::DeleteContact(self.contact);
                }
            }
            _ => {}
        }
        Action::None
    }
}
