//! Adding and editing a contact: two fields, with multi-tap text entry for the name.
use crate::contacts::{NAME, NUMBER};
use crate::draw::*;
use crate::{Host, Shell};
use sc_abi::key;
use sc_nui::{Align, Font, Obj};

/// How long a letter stays open for another press of the same key.
const TAP_MS: u32 = 1000;

/// What each digit key types, in order of presses.
const LETTERS: [&[u8]; 10] = [b" 0", b".,-'1", b"abc2", b"def3", b"ghi4", b"jkl5", b"mno6", b"pqrs7", b"tuv8", b"wxyz9"];

#[derive(Clone, Copy, PartialEq)]
enum Case {
    /// Capital at the start of each word.
    Words,
    Lower,
    Upper,
    Digits,
}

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
    case: Case,
    /// The letter still open for cycling: key digit, presses so far, deadline.
    tap: Option<(usize, usize, u32)>,
}

impl Editor {
    pub const fn new() -> Self {
        Editor { contact: None, name: [0; NAME], name_len: 0, number: [0; NUMBER], number_len: 0, on_number: false, case: Case::Words, tap: None }
    }

    pub fn open(&mut self, contact: Option<usize>, name: &str, number: &str) {
        *self = Editor::new();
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

    pub fn tick(&mut self, now: u32) {
        if self.tap.is_some_and(|t| now.wrapping_sub(t.2) < u32::MAX / 2) {
            self.tap = None;
        }
    }

    pub fn key(&mut self, k: u16, now: u32) -> Outcome {
        self.tick(now);
        let digit = (key::DIGIT0..key::DIGIT0 + 10).contains(&k).then(|| (k - key::DIGIT0) as usize);
        match k {
            key::OK | key::SOFT_L | key::CALL => return Outcome::Save,
            key::UP | key::DOWN => {
                self.on_number = !self.on_number;
                self.tap = None;
            }
            key::RIGHT => self.tap = None,
            key::SOFT_R if self.on_number && self.number_len > 0 => self.number_len -= 1,
            key::SOFT_R if !self.on_number && self.name_len > 0 => {
                self.tap = None;
                // a whole character, which may be several bytes
                self.name_len = self.name().char_indices().next_back().map_or(0, |c| c.0);
            }
            key::SOFT_R => return Outcome::Cancel,
            key::POUND if self.on_number => self.dial(b'#'),
            key::STAR if self.on_number => {
                // * and + share a key
                let last = self.number_len.checked_sub(1);
                match last.map(|i| self.number[i]) {
                    Some(b'*') if self.number_len == 1 => self.number[0] = b'+',
                    _ => self.dial(b'*'),
                }
            }
            key::POUND => {
                self.tap = None;
                self.case = match self.case {
                    Case::Words => Case::Lower,
                    Case::Lower => Case::Upper,
                    Case::Upper => Case::Digits,
                    Case::Digits => Case::Words,
                };
            }
            _ => match digit {
                Some(d) if self.on_number => self.dial(b'0' + d as u8),
                Some(d) if self.case == Case::Digits => {
                    self.letter(b'0' + d as u8);
                }
                Some(d) => {
                    let presses = match self.tap {
                        Some((key, n, _)) if key == d => {
                            self.name_len -= 1;
                            n + 1
                        }
                        _ => 0,
                    };
                    if self.letter(LETTERS[d][presses % LETTERS[d].len()]) {
                        self.tap = Some((d, presses, now.wrapping_add(TAP_MS)));
                    }
                }
                None => {}
            },
        }
        Outcome::Editing
    }

    fn dial(&mut self, c: u8) {
        if self.number_len < NUMBER {
            self.number[self.number_len] = c;
            self.number_len += 1;
        }
    }

    fn letter(&mut self, c: u8) -> bool {
        if self.name_len == NAME {
            return false;
        }
        let word_start = self.name_len == 0 || self.name[self.name_len - 1] == b' ';
        let upper = self.case == Case::Upper || (self.case == Case::Words && word_start);
        self.name[self.name_len] = if upper { c.to_ascii_uppercase() } else { c };
        self.name_len += 1;
        true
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
            root.label(16, y, 200, Font::S12, if on { accent() } else { SUB }, Align::Left, tr(label));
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
            b.label(12, 12, 200, Font::S14, TEXT, Align::Left, core::str::from_utf8(&t[..n]).unwrap_or(""));
        }
        let hint = match (e.on_number, e.case) {
            (true, _) => "Press * twice for +",
            (_, Case::Words) => "Abc   # changes case",
            (_, Case::Lower) => "abc   # changes case",
            (_, Case::Upper) => "ABC   # changes case",
            (_, Case::Digits) => "123   # changes case",
        };
        root.label(0, 236, 240, Font::S12, SUB, Align::Center, tr(hint));
        root.label(0, 254, 240, Font::S12, SUB, Align::Center, tr("Up and Down change field"));
        let empty = if e.on_number { e.number_len == 0 } else { e.name_len == 0 };
        softkeys(root, "Save", if empty { "Cancel" } else { "Delete" });
    }

    pub(crate) fn delete_contact_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Delete contact");
        let name = host.contacts().name(self.found[self.contact] as usize);
        root.label(10, 120, 220, Font::S14, TEXT, Align::Center, tr("Delete this contact?"));
        root.label(10, 150, 220, Font::S16, accent(), Align::Center, name).ellipsis(20);
        softkeys(root, "Delete", "Back");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: u16) -> u16 {
        key::DIGIT0 + n
    }

    fn press(e: &mut Editor, now: &mut u32, keys: &[u16]) {
        for &k in keys {
            *now += 200;
            e.key(k, *now);
        }
    }

    #[test]
    fn multi_tap() {
        let (mut e, mut t) = (Editor::new(), 0);
        // "Bob": b b, wait, o o o, b b
        press(&mut e, &mut t, &[d(2), d(2), d(6), d(6), d(6), d(2), d(2)]);
        assert_eq!(e.name(), "Bob");
        t += 2000;
        press(&mut e, &mut t, &[d(2), d(0), d(2)]);
        assert_eq!(e.name(), "Boba A");
    }

    #[test]
    fn same_key_twice_needs_a_pause_or_right() {
        let (mut e, mut t) = (Editor::new(), 0);
        press(&mut e, &mut t, &[d(2), key::RIGHT, d(2)]);
        assert_eq!(e.name(), "Aa");
        t += TAP_MS;
        press(&mut e, &mut t, &[d(2)]);
        assert_eq!(e.name(), "Aaa");
    }

    #[test]
    fn number_field_and_plus() {
        let (mut e, mut t) = (Editor::new(), 0);
        press(&mut e, &mut t, &[key::DOWN, key::STAR, key::STAR, d(3), d(8), d(0)]);
        assert_eq!(e.number(), "+380");
    }

    #[test]
    fn deletes_whole_characters_then_cancels() {
        let mut e = Editor::new();
        e.open(Some(1), "Ré", "");
        e.key(key::SOFT_R, 0);
        assert_eq!(e.name(), "R");
        e.key(key::SOFT_R, 0);
        assert!(matches!(e.key(key::SOFT_R, 0), Outcome::Cancel));
    }
}
