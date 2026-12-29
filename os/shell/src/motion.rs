//! How the shell moves: the way from one screen to another, the way into an app and back.

use crate::draw::{accent, bg};
use crate::{Host, Screen, Shell};
use crate::layout::{pick, HIGH, TOP, WIDE};
use sc_nui::{Obj, Ui};

const ENTER_MS: u32 = 220;
/// Between two rows, or two columns, of a screen that flies in.
const STEP_MS: i32 = 14;
pub(crate) const GLIDE_MS: u32 = 140;
const ZOOM_MS: u32 = 170;

/// (x, y, width, height)
type Place = (i32, i32, i32, i32);
const FULL: Place = (0, 0, WIDE, HIGH);

/// Where the content of `to` comes from, and the time between its rows.
fn way(from: Screen, to: Screen, back: bool) -> (i32, i32, i32) {
    use Screen::*;
    match (from, to) {
        // the control panel and the lock screen are above, and go back up
        (_, Control | Lock) => (0, -300, 0),
        (Control | Lock, _) => (0, 300, 0),
        // questions and calls come up from the soft keys
        #[cfg(feature = "store")]
        (_, CaviarRemove) if !back => (0, 300, STEP_MS),
        (_, Call | MenuOptions | DeleteApp | MessageMenu | Symbols | DeleteContact | DeleteMessage | CallMenu | AskCalls | ClearCalls | QuickSms | Reset) if !back => (0, 300, STEP_MS),
        // the tabs lie in a row
        (Contacts, Favourites) => (WIDE, 0, STEP_MS),
        (Favourites, Contacts) => (-WIDE, 0, STEP_MS),
        // Widgets, Home and Menu lie in a row
        (Home, Widgets) => (-WIDE, 0, STEP_MS),
        (Widgets, Home) => (WIDE, 0, STEP_MS),
        (_, Home) => (-WIDE, 0, STEP_MS),
        (Home, _) => (WIDE, 0, STEP_MS),
        _ => (if back { -WIDE } else { WIDE }, 0, STEP_MS),
    }
}

impl Shell {
    /// Let the first `n` widgets of the screen just built fly in, if it is another one than `from` or another page of it.
    pub(crate) fn enter(&mut self, root: Obj, n: usize, from: Screen) {
        let page = core::mem::take(&mut self.page_turn);
        if !self.animate {
            return;
        }
        if let Some(d) = self.dialog {
            if self.screen != from {
                d.spring_from(0, HIGH - d.geom().1, ENTER_MS, 0);
            }
            return;
        }
        // what was behind a menu or a question is still there
        if self.back && matches!(from, Screen::ContactMenu | Screen::DeleteContact) && matches!(self.screen, Screen::Contacts | Screen::Contact | Screen::Favourites) {
            return;
        }
        if self.back && matches!(from, Screen::CallMenu | Screen::AskCalls | Screen::ClearCalls | Screen::QuickSms) {
            return;
        }
        if self.back && matches!(from, Screen::MessageMenu | Screen::DeleteMessage | Screen::Symbols) && self.screen == self.sms.under {
            return;
        }
        let mut rows = i32::MIN..i32::MAX;
        let (dx, dy, step) = if self.screen != from {
            way(from, self.screen, self.back)
        } else if page != 0 {
            if self.screen == Screen::Menu {
                // only the tiles are other ones: the title bar and the number of the page stay
                rows = pick(42, TOP - 2)..HIGH - 40;
            }
            (WIDE * page, 0, STEP_MS)
        } else {
            return;
        };
        root.enter(n, rows, dx, dy, ENTER_MS, step);
    }

    /// Glide the mark of the focus to the row of the selection.
    pub(crate) fn move_mark(&mut self) {
        let (Some(mark), Some(row)) = (self.mark, self.row_obj(self.sel)) else { return };
        let ((ox, oy, _, _), (x, y, w, h)) = (mark.geom(), row.geom());
        mark.set_pos(x, y);
        mark.resize(w, h);
        // from one end of a long list to the other there is nothing to be seen between
        if self.animate && (oy - y).abs() < 260 {
            mark.slide_from(ox - x, oy - y, GLIDE_MS);
        }
    }

    /// Move the selection on a screen whose texts depend on it: draw it again, the mark still glides.
    pub(crate) fn step_redrawn<H: Host>(&mut self, ui: &mut Ui, host: &H, delta: i32) {
        if self.count == 0 {
            return;
        }
        let from = self.row_obj(self.sel).map(|r| r.geom());
        self.show(ui, host, self.screen, (self.sel as i32 + delta).rem_euclid(self.count as i32) as usize);
        if let (true, Some(mark), Some((x, y, _, _))) = (self.animate, self.mark, from) {
            let (nx, ny, _, _) = mark.geom();
            mark.slide_from(x - nx, y - ny, GLIDE_MS);
        }
    }

    /// How bar `i` of the screen changed since it was last drawn: 0 for the first time.
    pub(crate) fn level_change(&mut self, i: usize, level: usize) -> i32 {
        let was = self.levels[i].replace(level).unwrap_or(level);
        if self.animate { level as i32 - was as i32 } else { 0 }
    }

    /// Grow the selected tile or row into a full screen, with the icon of the app in its middle.
    pub fn zoom_in<H: Host>(&mut self, ui: &mut Ui, host: &H, app: usize) {
        if !self.animate {
            return;
        }
        let from = self.launch_place();
        let cover = ui.screen().rect(from.0, from.1, from.2, from.3).fill(bg(), 8).border(accent(), 1);
        cover.morph(from, FULL, ZOOM_MS);
        let side = sc_nui::units(crate::launcher::TILE);
        if let Some(icon) = self.cover_icon(host, cover, app) {
            icon.morph(((from.2 - side) / 2, (from.3 - side) / 2, side, side), ((WIDE - side) / 2, (HIGH - side) / 2, side, side), ZOOM_MS);
        }
    }

    /// The app is over: draw the screen it was started from, and let a full screen shrink into its tile and fade.
    pub fn zoom_out<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, self.screen, self.sel);
        if self.animate {
            let to = self.launch_place();
            let cover = ui.screen().rect(to.0, to.1, to.2, to.3).fill(bg(), 8);
            cover.morph(FULL, to, ZOOM_MS);
            cover.fade_fill(255, 0, ZOOM_MS);
        }
    }

    fn launch_place(&self) -> Place {
        let row = || {
            let (x, y, w, h) = self.row_obj(self.sel)?.geom();
            let top = if self.list.is_some() { TOP - self.scroll } else { 0 };
            Some((x, y + top, w, h))
        };
        match self.screen {
            Screen::Menu if self.menu_box.is_some() => crate::launcher::tile_place(self.sel),
            Screen::Menu | Screen::Recents => row().unwrap_or(((WIDE - 40) / 2, (HIGH - 40) / 2, 40, 40)),
            _ => ((WIDE - 40) / 2, (HIGH - 40) / 2, 40, 40),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_lie_where_the_keys_lead() {
        use Screen::*;
        let x = |a, b, back| way(a, b, back).0;
        assert!(x(Home, Widgets, false) < 0 && x(Widgets, Home, true) > 0);
        assert!(x(Home, Menu, false) > 0 && x(Menu, Home, true) < 0);
        // the right soft key opens the contacts from Home, and leads back from there
        assert!(x(Home, Contacts, true) > 0 && x(Contacts, Menu, true) < 0);
        assert!(way(Home, Control, false).1 < 0 && way(Control, Home, true).1 > 0);
        assert!(way(Menu, MenuOptions, false).1 > 0 && x(MenuOptions, Menu, true) < 0);
    }
}
