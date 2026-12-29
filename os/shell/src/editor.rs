//! Adding and editing a contact: two fields, the name with the text entry of the OS (`sc_kernel::input`).
use crate::contacts::{NAME, NUMBER};
use crate::draw::*;
use core::fmt::Write;
use crate::Shell;
use sc_abi::key;
use sc_kernel::input::{self, Case, Used};
use sc_nui::{Align, Font, Obj};

pub enum Outcome {
    Editing,
    Save,
    Cancel,
}

/// Most bytes of the first name and of the last name.
const PART: usize = NAME;

/// A new or changed contact. The name is one text in the contact list; here its first word has its own field.
pub struct Editor {
    contact: Option<usize>,
    /// The first name, the last name, the number.
    text: [[u8; PART]; 3],
    len: [usize; 3],
    /// The field that is typed in.
    on: usize,
    /// First and last name together, made by [`Editor::join`].
    name: [u8; NAME],
    name_len: usize,
    /// The last key was refused: the dictionary has no such word.
    no_word: bool,
}

const _: () = assert!(NUMBER <= PART);

impl Editor {
    pub const fn new() -> Self {
        Editor { contact: None, text: [[0; PART]; 3], len: [0; 3], on: 0, name: [0; NAME], name_len: 0, no_word: false }
    }

    pub fn open(&mut self, contact: Option<usize>, name: &str, number: &str) {
        *self = Editor::new();
        input::get().open(true);
        self.contact = contact;
        let (first, last) = name.split_once(' ').unwrap_or((name, ""));
        for (i, s) in [first, last, number].into_iter().enumerate() {
            let n = s.len().min(if i == 2 { NUMBER } else { PART });
            self.text[i][..n].copy_from_slice(&s.as_bytes()[..n]);
            self.len[i] = n;
        }
        self.join();
    }

    fn field(&self, i: usize) -> &str {
        core::str::from_utf8(&self.text[i][..self.len[i]]).unwrap_or("")
    }

    /// Put first and last name together; what does not fit is left out.
    fn join(&mut self) {
        self.name_len = 0;
        for i in 0..2 {
            let part = core::str::from_utf8(&self.text[i][..self.len[i]]).unwrap_or("").trim();
            let gap = if self.name_len > 0 && !part.is_empty() { " " } else { "" };
            for c in gap.chars().chain(part.chars()) {
                let n = c.len_utf8();
                if self.name_len + n > NAME {
                    return;
                }
                c.encode_utf8(&mut self.name[self.name_len..]);
                self.name_len += n;
            }
        }
    }

    pub fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..self.name_len]).unwrap_or("")
    }

    pub fn number(&self) -> &str {
        self.field(2)
    }

    /// `typed` gives a key to the text entry of the OS.
    pub fn key(&mut self, k: u16, typed: impl FnOnce(&mut [u8], &mut usize) -> Used) -> Outcome {
        self.no_word = false;
        let on = self.on;
        match k {
            key::OK | key::CALL => {
                input::get().accept();
                return Outcome::Save;
            }
            key::UP | key::DOWN => {
                input::get().accept();
                self.on = (on + if k == key::UP { 2 } else { 1 }) % 3;
            }
            _ if on < 2 => {
                match typed(&mut self.text[on], &mut self.len[on]) {
                    Used::No if k == key::SOFT_R => return Outcome::Cancel,
                    used => self.no_word = used == Used::NoWord,
                }
                self.join();
            }
            key::SOFT_R if self.len[2] > 0 => self.len[2] -= 1,
            key::SOFT_R => return Outcome::Cancel,
            // * and + share a key
            key::STAR if self.field(2) == "*" => self.text[2][0] = b'+',
            _ => {
                if let Some(c) = crate::dial_char(k).filter(|_| self.len[2] < NUMBER) {
                    self.text[2][self.len[2]] = c;
                    self.len[2] += 1;
                }
            }
        }
        Outcome::Editing
    }
}

/// The name of the text entry's state for its chip: "T9", "Abc", "123".
pub(crate) fn mode_name() -> Text {
    let i = input::get();
    let t9 = i.name(i.method()).is_some_and(|n| n.1);
    let mut t = Text::new();
    if i.case == Case::Digits {
        let _ = t.write_str("123");
        return t;
    }
    if t9 {
        let _ = t.write_str("T9");
        if i.case == Case::Auto {
            return t;
        }
        let _ = t.write_str(" ");
    }
    for (n, c) in i.letters(2).chars().take(3).enumerate() {
        let capital = i.case == Case::Upper || i.case == Case::Auto && n == 0;
        let _ = t.write_char(if capital { crate::contacts::upper(c) } else { c });
    }
    t
}

/// The end of a line of text that fits in `w` px, with the cursor after it. The last `tapped` bytes are a letter still
/// being chosen, on a pink block. Returns where the cursor is.
pub(crate) fn typed_line(p: Obj, (x, y, w): (i32, i32, i32), text: &str, tapped: usize) -> i32 {
    let wide = |s: &str| sc_nui::text_width(Font::Body, s.as_bytes());
    let mut from = 0;
    while wide(&text[from..]) > w - 3 {
        from += text[from..].chars().next().map_or(1, |c| c.len_utf8());
    }
    let (before, letter) = text[from..].split_at(text.len().saturating_sub(tapped).max(from) - from);
    let at = x + wide(before);
    if !before.is_empty() {
        p.label(x, y, at - x + 1, Font::Body, ink(), Align::Left, before);
    }
    let end = at + wide(letter);
    if !letter.is_empty() {
        p.rect(at, y, end - at, 17).fill(accent2(), 2).label(0, 0, end - at + 1, Font::Body, WHITE, Align::Left, letter);
    }
    p.rect(end + 1, y, 1, 16).fill(accent2(), 0);
    end + 1
}

/// The letters of the key being pressed, or the words of the dictionary, in a box under the field whose lower edge is
/// at `y`; it points at `at`. Without a place to point at the box is in the middle, `y` its upper edge.
pub(crate) fn choices(root: Obj, y: i32, at: Option<i32>, now: u32, no_word: bool) {
    let i = input::get();
    // the box hangs 6 px under the field, with a point at its upper edge
    let hang = |w: i32| {
        let Some(at) = at else {
            return root.rect((WIDE - w) / 2, y, w, 25).fill(off(), 6).border(line(), 1);
        };
        let left = (at - 30).clamp(10, (WIDE - 10 - w).max(10));
        for n in 0..6 {
            root.rect(at - n, y + n, 2 * n + 1, 1).fill(off(), 0);
        }
        root.rect(left, y + 6, w.min(WIDE - 20), 25).fill(off(), 6).border(line(), 1)
    };
    if no_word {
        let text = tr("No such word");
        let w = sc_nui::text_width(Font::Body, text.as_bytes());
        hang(w + 18).label(8, 3, w + 1, Font::Body, warn(), Align::Left, text);
        return;
    }
    // what there is to choose from: the first one shown, how many, and the gap between them
    let mut widths = [0; 12];
    let mut buf = [0; 48];
    let tapping = i.tapping(now);
    let letters = tapping.map_or("", |t| i.letters(t.0));
    let (choice, count) = match (tapping, i.choice()) {
        (Some(t), _) => (t.1, letters.chars().count().min(widths.len())),
        (_, Some(c)) => (c.0, c.1.min(widths.len())),
        _ => return,
    };
    let get = |n: usize, buf: &mut [u8; 48]| match tapping {
        Some(_) => letters.chars().nth(n).map_or(0, |c| c.encode_utf8(buf).len()),
        None => i.word(n, buf),
    };
    for (n, w) in widths.iter_mut().enumerate().take(count) {
        let len = get(n, &mut buf);
        *w = sc_nui::text_width(Font::Body, &buf[..len]);
    }
    let gap = if tapping.is_some() { 5 } else { 9 };
    let start = if tapping.is_some() { 20 } else { 8 };
    // as many as fit, always with the chosen one
    let wide = |from: usize, to: usize| widths[from..to].iter().map(|w| w + gap).sum::<i32>() + start + 9;
    let mut from = 0;
    while from < choice && wide(from, choice + 1) > WIDE - 20 {
        from += 1;
    }
    let mut to = choice + 1;
    while to < count && wide(from, to + 1) <= WIDE - 20 {
        to += 1;
    }
    let b = hang(wide(from, to));
    if let Some((d, _, _)) = tapping {
        let mut t = Text::new();
        let _ = write!(t, "{d}");
        b.label(7, 5, 8, Font::Caption, ink2(), Align::Left, t.as_str());
    }
    let mut x = start - 1;
    for (n, &w) in widths.iter().enumerate().take(to).skip(from) {
        let len = get(n, &mut buf);
        let s = core::str::from_utf8(&buf[..len]).unwrap_or("");
        if n == choice {
            b.rect(x, 3, w + 6, 17).fill(accent2(), 2).label(3, 0, w + 1, Font::Body, WHITE, Align::Left, s);
            x += w + 5 + gap;
        } else {
            b.label(x, 3, w + 1, Font::Body, ink(), Align::Left, s);
            x += w + gap;
        }
    }
}

impl Shell {
    /// What the editor holds: the contact it replaces (`None` for a new one), name and number.
    pub(crate) fn edited_contact(&self) -> (Option<usize>, &str, &str) {
        (self.editor.contact, self.editor.name(), self.editor.number())
    }

    /// 42:1102, with the picture the contact will have in place of a photo.
    pub(crate) fn edit_contact_screen(&mut self, root: Obj) {
        // where the fields begin: on a lying screen their names are beside them
        const X: i32 = fit(8, 8, 68);
        let e = &self.editor;
        title(root, if e.contact.is_some() { "Edit contact" } else { "New contact" });
        let typing = e.on < 2;
        if typing {
            mode_chip(root, WIDE - 8, 23, mode_name().as_str());
        }
        if COMPACT && typing {
            root.texts_until(WIDE - 44);
        }
        let (name, color) = if e.name().is_empty() { (tr("No name"), ink2()) } else { (e.name(), ink()) };
        if !COMPACT {
            avatar(root, 8, 46, 28, Some(e.name()).filter(|n| !n.is_empty()));
            root.label(44, 51, WIDE - 52, Font::Body, color, Align::Left, name).ellipsis(17);
        }
        let tapped = input::get().tapping(self.now).filter(|_| typing).map_or(0, |t| t.2);
        let mut at = 0;
        for (i, (label, y)) in [("First name", fit(80, 38, 39)), ("Last name", fit(124, 81, 68)), ("Mobile", fit(180, 132, 97))].into_iter().enumerate() {
            let on = e.on == i;
            root.label(10, y + fit(0, 0, 5), fit(WIDE - 40, WIDE - 40, 56), Font::Caption, ink2(), Align::Left, tr(label)).ellipsis(14);
            let (under, edge) = if on { (raised(), sel_line()) } else { (card(), line()) };
            let f = root.rect(X, y + fit(15, 14, 0), WIDE - 8 - X, FIELD_H).fill(under, 6).border(edge, 1);
            let number = phone_number(e.number());
            let text = if i == 2 { number.as_str() } else { e.field(i) };
            if on {
                at = 1 + X + typed_line(f, (7, pick(5, 4), WIDE - 24 - X), text, tapped);
            } else {
                f.label(7, pick(5, 4), WIDE - 24 - X, Font::Body, ink(), Align::Left, text).ellipsis(17);
            }
        }
        if typing {
            choices(root, [fit(123, 78, 65), fit(167, 121, 94)][e.on], Some(at), self.now, e.no_word);
        } else {
            root.label(10, fit(228, 174, 130), WIDE - 20, Font::Caption, ink2(), Align::Left, tr("Press * twice for +"));
        }
        self.tapping = tapped > 0;
        let left = if typing { "Layout" } else { "" };
        keys_action(root, left, "Save", if e.len[e.on] == 0 { "Cancel" } else { "Erase" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_kernel::input::NoCard;

    // one test: the text entry is shared by the whole OS
    #[test]
    fn name_and_number() {
        let mut e = Editor::new();
        let mut now = 0;
        let mut press = |e: &mut Editor, keys: &[u16]| {
            let mut last = Outcome::Editing;
            for &k in keys {
                now += 200;
                last = e.key(k, |t, n| input::get().key(&mut NoCard, k, t, n, now));
            }
            last
        };
        let d = |n: u16| key::DIGIT0 + n;
        e.open(None, "", "");
        press(&mut e, &[d(2), d(2), d(6), d(6), d(6), d(2), d(2), key::RIGHT, d(2), d(0), d(2)]);
        assert_eq!(e.name(), "Boba A");
        press(&mut e, &[key::DOWN]);
        press(&mut e, &[key::DOWN, key::STAR, key::STAR, d(3), d(8), d(0)]);
        assert_eq!((e.name(), e.number()), ("Boba A", "+380"));
        e.open(Some(1), "Ré", "");
        press(&mut e, &[key::SOFT_R]);
        assert_eq!(e.name(), "R");
        press(&mut e, &[key::SOFT_R]);
        assert!(matches!(press(&mut e, &[key::SOFT_R]), Outcome::Cancel));
    }
}
