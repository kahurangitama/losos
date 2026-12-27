//! The service menu: dial `#*56767*#`. Every test the OS has, with the values it measured under different conditions.
//!
//! The list (`Screen::Tests`) starts a test with `Action::RunTest(index)`; the host runs it (`testrun.rs`), fills [`Table`] and the
//! shell shows it (`Screen::Table`). Rows of the list that are switches show their state on the right (`Shell::set_test_value`).
use crate::draw::*;
use crate::{Action, Screen, Shell};
use core::fmt::Write;
use sc_abi::key;
use sc_nui::{Align, Font, Obj, Ui};

/// What a row of the list does. The order is the order on screen.
pub const TESTS: [(&str, Kind); 33 + 2 * cfg!(feature = "watchdog") as usize + cfg!(feature = "lzma-test") as usize + cfg!(feature = "sleep-test") as usize] = [
    ("SD card speed", Kind::Table),
    ("Flash speed", Kind::Table),
    ("Colour depth", Kind::Table),
    ("Display speed", Kind::Table),
    ("Idle and sleep", Kind::Table),
    ("Light sleep", Kind::Switch),
    #[cfg(feature = "watchdog")]
    ("Watchdog", Kind::Switch),
    #[cfg(feature = "watchdog")]
    ("Watchdog reset test", Kind::Run),
    ("SD bus mode", Kind::Switch),
    ("Audio test", Kind::Run),
    ("UI benchmark", Kind::Run),
    ("Display test", Kind::Run),
    ("Colour gradients", Kind::Run),
    ("Hardware readings", Kind::Screen),
    ("Idle hold (power meter)", Kind::Run),
    ("Loudspeaker", Kind::Switch),
    ("Torch", Kind::Switch),
    ("Vibrator", Kind::Run),
    ("Camera probe", Kind::Table),
    ("Camera frame", Kind::Table),
    ("SIM card 1", Kind::Table),
    ("SIM card 2", Kind::Table),
    ("Interrupts", Kind::Table),
    ("Keypad light", Kind::Switch),
    #[cfg(feature = "sleep-test")]
    ("Deep sleep", Kind::Table),
    #[cfg(feature = "lzma-test")]
    ("LZMA unpacker", Kind::Table),
    ("JPEG decoder", Kind::Table),
    ("Screen layers", Kind::Table),
    ("Internet", Kind::Table),
    ("Network", Kind::Table),
    ("Network off", Kind::Table),
    ("Own network", Kind::Table),
    ("Register", Kind::Table),
    ("Receive SMS", Kind::Table),
    ("Send SMS", Kind::Table),
    ("Channel request", Kind::Table),
    ("Modem DSP", Kind::Table),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Measures, then shows a table.
    Table,
    /// A setting with a value on the right; OK changes it.
    Switch,
    /// Hands the screen to the host.
    Run,
    /// Another screen of the shell.
    Screen,
}

/// Dialled, it opens the list. No other way leads there.
pub(crate) const CODE: &str = "#*56767*#";

pub const COLS: usize = 3;
pub const ROWS: usize = 9;

/// One finished measurement: a label per row and `COLS` values.
pub struct Table {
    pub title: &'static str,
    pub heads: [&'static str; COLS],
    pub rows: [(Text, [Text; COLS]); ROWS],
    pub len: usize,
    /// The test takes a PIN from the digit keys.
    pub pin: bool,
    /// The test takes a phone number from the digit keys.
    pub number: bool,
    /// two lines under the table: what was measured and how
    pub note: [Text; 2],
}

impl Table {
    pub fn new() -> Self {
        Table { title: "", heads: [""; COLS], rows: core::array::from_fn(|_| (Text::new(), core::array::from_fn(|_| Text::new()))), len: 0, pin: false, number: false, note: [Text::new(), Text::new()] }
    }
    pub fn reset(&mut self, title: &'static str, heads: [&'static str; COLS]) {
        *self = Table::new();
        self.title = title;
        self.heads = heads;
    }
    /// The values of the row added last.
    pub fn add_last(&mut self) -> &mut [Text; COLS] {
        let i = self.len.saturating_sub(1);
        &mut self.rows[i].1
    }
    /// Start the next row with `label`; fill its values with [`Table::row_mut`].
    pub fn add(&mut self, label: &str) -> &mut [Text; COLS] {
        let i = self.len.min(ROWS - 1);
        self.len = i + 1;
        self.rows[i].0 = Text::new();
        let _ = self.rows[i].0.write_str(label);
        for v in self.rows[i].1.iter_mut() {
            *v = Text::new();
        }
        &mut self.rows[i].1
    }
}

/// `value` with one decimal from tenths, e.g. 123 -> "12.3".
pub fn tenths(t: &mut Text, v: u32) {
    let _ = write!(t, "{}.{}", v / 10, v % 10);
}

impl Shell {
    pub(crate) fn tests_screen(&mut self, root: Obj) {
        title(root, "Tests");
        let l = self.make_list(root, 54, 234, 39);
        for (i, (name, kind)) in TESTS.into_iter().enumerate() {
            let r = l.rect(2, i as i32 * 39 + 1, 219, 36);
            r.label(10, 10, 120, Font::S14, ink(), Align::Left, tr(name));
            match kind {
                Kind::Switch => {
                    r.label(110, 11, 100, Font::S12, accent(), Align::Right, tr(self.test_values[i].as_str()));
                }
                _ => {
                    r.label(192, 11, 18, Font::S12, ink(), Align::Right, sc_nui::sym::RIGHT);
                }
            }
            if i + 1 < TESTS.len() {
                l.rect(14, i as i32 * 39 + 38, 196, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = TESTS.len();
        softkeys(root, "Run", "Back");
    }

    pub(crate) fn table_screen(&mut self, root: Obj) {
        let t = &self.table;
        title(root, t.title);
        // value columns end at x = 134, 184, 234 (50 px each); the label gets the 84 px before them
        // Camera diagnostics need the full result width for register values.
        let single = t.heads[1..].iter().all(|h| h.is_empty())
            && t.rows[..t.len].iter().all(|(_, vals)| vals[1..].iter().all(|v| v.as_str().is_empty()));
        let width = if single { 140 } else { 50 };
        let columns = if single { 1 } else { COLS };
        let col = |i: usize| if single { 230 } else { 84 + (i as i32 + 1) * 50 };
        for (i, h) in t.heads.iter().take(columns).enumerate() {
            root.label(col(i) - width, 52, width, Font::S12, ink2(), Align::Right, tr(h));
        }
        let (rh, off) = if t.len > 6 { (21, 4) } else { (26, 7) };
        let card = root.rect(4, 70, 232, rh * t.len.max(1) as i32).fill_opa(card(), 140, 8);
        for i in 0..t.len {
            let (label, vals) = &t.rows[i];
            let y = i as i32 * rh;
            card.label(6, y + off, 84, Font::S12, ink(), Align::Left, tr(label.as_str()));
            for (c, v) in vals.iter().take(columns).enumerate() {
                card.label(col(c) - width - 4, y + off, width, Font::S12, if c == COLS - 1 { accent() } else { ink() }, Align::Right, tr(v.as_str()));
            }
            if i + 1 < t.len {
                card.rect(6, y + rh - 1, 220, 1).fill(line(), 0);
            }
        }
        for (i, n) in t.note.iter().enumerate() {
            root.label(8, 74 + rh * t.len as i32 + i as i32 * 15, 224, Font::S12, ink2(), Align::Left, tr(n.as_str()));
        }
        softkeys(root, "Again", "Back");
    }

    /// Set the text shown on the right of a switch row of the list.
    pub fn set_test_value(&mut self, index: usize, text: &str) {
        if let Some(t) = self.test_values.get_mut(index) {
            *t = Text::new();
            let _ = t.write_str(text);
        }
    }

    /// The table the last test filled; the host writes into it before calling [`Shell::show_table`].
    pub fn table_mut(&mut self) -> &mut Table {
        &mut self.table
    }

    pub fn show_table<H: crate::Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, Screen::Table, 0);
    }

    /// The page that follows a connection to the internet.
    pub fn show_online<H: crate::Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, Screen::Online, 0);
    }

    /// Back to the list with the cursor on `index`.
    pub fn show_tests<H: crate::Host>(&mut self, ui: &mut Ui, host: &H, index: usize) {
        self.show(ui, host, Screen::Tests, index);
    }

    pub(crate) fn tests_key<H: crate::Host>(&mut self, ui: &mut Ui, host: &mut H, k: u16) -> Action {
        let ok = k == key::OK || k == key::SOFT_L || k == key::CALL;
        match (self.screen, k) {
            (Screen::Tests, key::UP) => self.step(host, -1),
            (Screen::Tests, key::DOWN) => self.step(host, 1),
            (Screen::Tests, key::SOFT_R) => self.show(ui, host, Screen::Home, 0),
            (Screen::Tests, _) if ok => {
                self.tests_sel = self.sel;
                let (_, kind) = TESTS[self.sel];
                if kind == Kind::Screen {
                    self.show(ui, host, Screen::Hardware, 0);
                } else {
                    self.last_test = self.sel;
                    return Action::RunTest(self.sel);
                }
            }
            (Screen::Table, _) if self.table.pin && (key::DIGIT0..key::DIGIT0 + 10).contains(&k) => {
                let (pin, len) = &mut self.pin;
                if let Some(to) = pin.get_mut(*len) {
                    *to = b'0' + (k - key::DIGIT0) as u8;
                    *len += 1;
                }
                let n = self.pin.1;
                let note = &mut self.table.note[1];
                *note = Text::new();
                let _ = write!(note, "PIN {}", &"********"[..n]);
                self.show_table(ui, host);
            }
            (Screen::Table, _) if self.table.number && (key::DIGIT0..key::DIGIT0 + 10).contains(&k) => {
                let (number, len) = &mut self.sms_to;
                if let Some(to) = number.get_mut(*len) {
                    *to = b'0' + (k - key::DIGIT0) as u8;
                    *len += 1;
                }
                // enough to notice a wrong key, but a picture of the screen does not give the number away
                let typed = &self.sms_to.0[..self.sms_to.1];
                let rest = typed.iter().fold(0, |r, d| (r * 10 + (d - b'0') as u32) % 97);
                let n = typed.len();
                let note = &mut self.table.note[1];
                *note = Text::new();
                let _ = write!(note, "+ {n}, check {rest}");
                self.show_table(ui, host);
            }
            (Screen::Table | Screen::Online, _) if ok => return Action::RunTest(self.last_test),
            (Screen::Table | Screen::Online, key::SOFT_R) => self.show(ui, host, Screen::Tests, self.tests_sel),
            _ => {}
        }
        Action::None
    }
}
