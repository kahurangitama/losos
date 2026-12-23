//! Adding and editing a contact: two fields, the name with the text entry of the OS (`sc_kernel::input`).
use crate::contacts::{NAME, NUMBER};
use crate::draw::*;
use core::fmt::Write;
use crate::{Host, Shell};
use sc_abi::key;
use sc_kernel::input::{self, Case, Used};
use sc_nui::{Align, Font, Obj};

pub enum Outcome {
    Editing,
    Save,
    Cancel,
}

pub struct Editor {
    contact: Option<usize>,
    name: [u8; NAME],
    name_len: usize,
    number: [u8; NUMBER],
    number_len: usize,
    on_number: bool,
    /// The last key was refused: the dictionary has no such word.
    no_word: bool,
}

impl Editor {
    pub const fn new() -> Self {
        Editor { contact: None, name: [0; NAME], name_len: 0, number: [0; NUMBER], number_len: 0, on_number: false, no_word: false }
    }

    pub fn open(&mut self, contact: Option<usize>, name: &str, number: &str) {
        *self = Editor::new();
        input::get().open(true);
        self.contact = contact;
        self.name_len = name.len().min(NAME);
        self.name[..self.name_len].copy_from_slice(&name.as_bytes()[..self.name_len]);
        self.number_len = number.len().min(NUMBER);
        self.number[..self.number_len].copy_from_slice(&number.as_bytes()[..self.number_len]);
    }

    /// The contact being edited; `None` for a new one.
    pub fn contact(&self) -> Option<usize> {
        self.contact
    }

    pub fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..self.name_len]).unwrap_or("")
    }

    pub fn number(&self) -> &str {
        core::str::from_utf8(&self.number[..self.number_len]).unwrap_or("")
    }

    /// `typed` gives a key to the text entry of the OS.
    pub fn key(&mut self, k: u16, typed: impl FnOnce(&mut [u8], &mut usize) -> Used) -> Outcome {
        self.no_word = false;
        match k {
            key::OK | key::SOFT_L | key::CALL => {
                input::get().accept();
                return Outcome::Save;
            }
            key::UP | key::DOWN => {
                input::get().accept();
                self.on_number = !self.on_number;
            }
            _ if !self.on_number => match typed(&mut self.name, &mut self.name_len) {
                Used::No if k == key::SOFT_R => return Outcome::Cancel,
                used => self.no_word = used == Used::NoWord,
            },
            key::SOFT_R if self.number_len > 0 => self.number_len -= 1,
            key::SOFT_R => return Outcome::Cancel,
            key::POUND => self.dial(b'#'),
            key::STAR => {
                // * and + share a key
                match self.number_len {
                    1 if self.number[0] == b'*' => self.number[0] = b'+',
                    _ => self.dial(b'*'),
                }
            }
            _ if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) => self.dial(b'0' + (k - key::DIGIT0) as u8),
            _ => {}
        }
        Outcome::Editing
    }

    fn dial(&mut self, c: u8) {
        if self.number_len < NUMBER {
            self.number[self.number_len] = c;
            self.number_len += 1;
        }
    }
}

/// The state of the text entry, 44 px high: layout and case, then the words to choose from or what the keys do.
pub(crate) fn input_line(root: Obj, y: i32, no_word: bool) {
    let i = input::get();
    let (name, t9) = i.name(i.method()).unwrap_or(("", false));
    let case = match i.case {
        Case::Auto => tr("Abc"),
        Case::Lower => tr("abc"),
        Case::Upper => tr("ABC"),
        Case::Digits => "123",
    };
    let mut t = Text::new();
    let _ = write!(t, "{name}{}  {case}", if t9 { " T9" } else { "" });
    root.label(0, y, 240, Font::S12, accent(), Align::Center, t.as_str());
    let y = y + 22;
    let Some((choice, count)) = i.choice() else {
        root.label(0, y, 240, Font::S12, ink2(), Align::Center, tr(if no_word { "No such word" } else { "Left: layout   #: case" }));
        return;
    };
    if no_word {
        root.label(0, y, 240, Font::S12, accent(), Align::Center, tr("No such word"));
        return;
    }
    // as many words as fit, always with the chosen one
    let mut words = [([0u8; 48], 0usize, 0i32); 8];
    for (n, w) in words.iter_mut().enumerate().take(count) {
        w.1 = i.word(n, &mut w.0);
        w.2 = sc_nui::text_width(Font::S14, &w.0[..w.1]) + 12;
    }
    let mut from = 0;
    while from < choice && words[from..=choice].iter().map(|w| w.2).sum::<i32>() > 220 {
        from += 1;
    }
    let mut x = 10;
    for (n, w) in words.iter().enumerate().take(count).skip(from) {
        if x + w.2 > 232 && n != choice {
            break;
        }
        let color = if n == choice { ink() } else { ink2() };
        root.label(x + 6, y, w.2, Font::S14, color, Align::Left, core::str::from_utf8(&w.0[..w.1]).unwrap_or(""));
        if n == choice {
            root.rect(x + 6, y + 20, w.2 - 12, 2).fill(accent(), 0);
        }
        x += w.2;
    }
}

impl Shell {
    /// What the editor holds: the contact it replaces (`None` for a new one), name and number.
    pub(crate) fn edited_contact(&self) -> (Option<usize>, &str, &str) {
        (self.editor.contact, self.editor.name(), self.editor.number())
    }

    pub(crate) fn edit_contact_screen(&mut self, root: Obj) {
        let e = &self.editor;
        title(root, if e.contact.is_some() { "Edit contact" } else { "New contact" });
        for (i, (label, value)) in [("Name", e.name()), ("Number", e.number())].into_iter().enumerate() {
            let y = 62 + i as i32 * 78;
            let on = e.on_number == (i == 1);
            root.label(16, y, 200, Font::S12, if on { accent() } else { ink2() }, Align::Left, tr(label));
            let b = root.rect(10, y + 19, 220, 40).fill(card(), 10).border(accent(), on as i32);
            let mut t = [0u8; NAME + 1];
            // show the end of a value that does not fit
            let mut from = value.len().saturating_sub(21);
            while !value.is_char_boundary(from) {
                from += 1;
            }
            let shown = &value.as_bytes()[from..];
            t[..shown.len()].copy_from_slice(shown);
            let mut n = shown.len();
            if on {
                t[n] = b'|';
                n += 1;
            }
            b.label(12, 12, 200, Font::S14, ink(), Align::Left, core::str::from_utf8(&t[..n]).unwrap_or(""));
        }
        if e.on_number {
            root.label(0, 236, 240, Font::S12, ink2(), Align::Center, tr("Press * twice for +"));
        } else {
            input_line(root, 208, e.no_word);
        }
        root.label(0, 256, 240, Font::S12, ink2(), Align::Center, tr("Up and Down change field"));
        let empty = if e.on_number { e.number_len == 0 } else { e.name_len == 0 };
        softkeys(root, "Save", if empty { "Cancel" } else { "Delete" });
    }

    pub(crate) fn delete_contact_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Delete contact");
        let name = host.contacts().name(self.found[self.contact] as usize);
        root.label(10, 120, 220, Font::S14, ink(), Align::Center, tr("Delete this contact?"));
        root.label(10, 150, 220, Font::S16, accent(), Align::Center, name).ellipsis(20);
        softkeys(root, "Delete", "Back");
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
        press(&mut e, &[key::DOWN, key::STAR, key::STAR, d(3), d(8), d(0)]);
        assert_eq!((e.name(), e.number()), ("Boba A", "+380"));
        e.open(Some(1), "Ré", "");
        press(&mut e, &[key::SOFT_R]);
        assert_eq!(e.name(), "R");
        press(&mut e, &[key::SOFT_R]);
        assert!(matches!(press(&mut e, &[key::SOFT_R]), Outcome::Cancel));
    }
}
