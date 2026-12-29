//! What stands above a screen: a menu of options and a question. The screen behind it is darkened.
use crate::draw::*;
use crate::{key, Host, Shell, MAX_ROWS};
use sc_nui::{icons, Align, Font, Obj};

/// Height of an option.
const OPTION: i32 = pick(26, 21);

impl Shell {
    /// Finish the screen that was just built as the background of a menu or a question: its selection, the status bar
    /// and the darkening. The list state is then free for what comes above.
    pub(crate) fn behind(&mut self, root: Obj) {
        if let Some(r) = self.row_obj(self.sel).filter(|_| self.count > 0) {
            r.under().fill(sel(), 6).border(sel_line(), 1);
        }
        self.style_row(self.sel);
        self.reveal(false);
        status_bar(root);
        dim(root);
        self.rows = [None; MAX_ROWS];
        (self.count, self.pool, self.scroll, self.list) = (0, MAX_ROWS, 0, None);
        self.shown = core::array::from_fn(|i| i);
        self.row_text = [None; crate::POOL];
    }

    /// The menu of options (30:203), `w` px wide with rows of `row`: numbered, each with an optional note at its end.
    /// Its lower edge is above the soft keys.
    pub(crate) fn options(&mut self, root: Obj, (w, row): (i32, i32), heading: &str, items: &[(&str, &str)]) {
        self.options_box(root, (w, row), heading, items);
        keys(root, "", "Select", "Close");
    }

    /// The menu without its keys.
    pub(crate) fn options_box(&mut self, root: Obj, (w, row): (i32, i32), heading: &str, items: &[(&str, &str)]) {
        let row = row.min(WIDE - 30);
        let w = w.min(WIDE - 16);
        // on a small screen all of the options come before the heading
        let heading = if COMPACT && items.len() > 5 || FLAT { "" } else { heading };
        // and on a lying one only so many of them can be seen at a time
        let seen = if FLAT { items.len().min(5) } else { items.len() };
        let top = if heading.is_empty() { 7 } else { pick(29, 25) };
        let h = top + OPTION * seen as i32 + 7;
        // a border moves what is inside by its width
        let b = root.rect(8, BAR - 4 - h, w, h).fill(card(), 12).border(sel_line(), 1);
        if !heading.is_empty() {
            b.label(12, pick(10, 7), w - 26, Font::Caption, ink2(), Align::Left, heading).ellipsis(14);
        }
        self.sel = self.sel.min(items.len().saturating_sub(1));
        self.count = items.len();
        let first = (self.sel + 1).saturating_sub(seen);
        for (i, (name, note)) in items.iter().enumerate().skip(first).take(seen) {
            let r = b.rect(6, top - 1 + (i - first) as i32 * OPTION, row, OPTION);
            let mut n = Text::new();
            n.say("{}", &[&(i + 1)]);
            r.label(4, pick(6, 3), 14, Font::Caption, if i == self.sel { ink() } else { ink3() }, Align::Center, n.as_str());
            r.label(22, pick(4, 1), row - 30, Font::Body, ink(), Align::Left, name).ellipsis(17);
            if !note.is_empty() && !COMPACT {
                r.label(row - 68, 6, 60, Font::Caption, if i == self.sel { ink2() } else { ink3() }, Align::Right, note);
            }
            self.rows[i] = Some(r);
        }
        self.dialog = Some(b);
    }

    /// The keys of a menu of options: the option that was chosen, if one was.
    pub(crate) fn options_key<H: Host>(&mut self, ui: &mut sc_nui::Ui, host: &H, k: u16) -> Option<usize> {
        match k {
            key::UP => self.step_redrawn(ui, host, -1),
            key::DOWN => self.step_redrawn(ui, host, 1),
            key::OK => return Some(self.sel).filter(|_| self.count > 0),
            _ => return crate::dial_char(k).and_then(|c| (c as usize).checked_sub(b'1' as usize)).filter(|&i| i < self.count),
        }
        None
    }

    /// The question before something that cannot be undone (30:170). `text` has two lines at most.
    pub(crate) fn question(&mut self, root: Obj, title: &str, text: &str) {
        self.question_at(root, pick(110, 58), title, text, "Delete")
    }

    /// The same at `y`, with the name of what OK does.
    pub(crate) fn question_at(&mut self, root: Obj, y: i32, title: &str, text: &str, does: &str) {
        let y = if COMPACT { fit(0, 58, 25) } else { y };
        let b = root.rect(pick(14, 8), y, WIDE - pick(28, 16), pick(116, 118)).fill(card(), 12).border(bad(), 1);
        b.rect((WIDE - pick(28, 16) - 26) / 2, 12, 24, 24).fill(off(), 12).icon(5, 5, &icons::TRASH_14, bad());
        b.label(pick(7, 2), 42, WIDE - pick(44, 22), if COMPACT { Font::Body } else { Font::Headline }, ink(), Align::Center, tr(title)).ellipsis(20);
        b.label(pick(9, 4), pick(68, 64), WIDE - pick(48, 26), Font::Body, ink2(), Align::Center, text).ellipsis(pick(34, 36));
        keys_danger(root, "", does, "Cancel");
        self.dialog = Some(b);
    }
}
