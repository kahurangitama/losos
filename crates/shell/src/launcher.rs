//! Launcher extras: the options sheet opened by holding OK (Move, Info) and the app info page.
use crate::draw::*;
use crate::{Host, Shell, MENU};
use sc_lvgl::{Align, Font, Obj};

impl Shell {
    /// Hold OK on a launcher entry (Menu) or an app (Tools).
    pub fn open_options<H: Host>(&mut self, ui: &mut sc_lvgl::Ui, host: &H) {
        match self.screen {
            crate::Screen::Menu => {
                self.menu_sel = self.sel;
                self.info_entry = Some(self.menu_order[self.sel] as usize);
                self.info_app = None;
            }
            crate::Screen::Tools if self.count > 0 => {
                self.info_app = Some(self.sel);
                self.info_entry = None;
                self.show(ui, host, crate::Screen::AppInfo, 0);
                return;
            }
            _ => return,
        }
        self.show(ui, host, crate::Screen::MenuOptions, 0);
    }

    /// One big tile per screen; the arrow keys page through the entries.
    pub(crate) fn menu_big(&mut self, root: Obj) {
        let e = self.menu_order[self.sel.min(8)] as usize;
        title(root, "Menu");
        let (top, bottom, ic) = self.menu_tiles()[self.sel.min(8)];
        let tile = root.rect(50, 64, 140, 140).fill(top, 30).gradient(bottom);
        match ic {
            Icon::Sym(s) => {
                tile.label(0, 40, 140, Font::S48, TEXT, Align::Center, s);
            }
            other => icon(tile, other, 58, 58, TEXT),
        }
        root.label(0, 218, 240, Font::S28, TEXT, Align::Center, MENU[e]);
        for i in 0..9 {
            let on = i == self.sel;
            root.rect(66 + i as i32 * 12, 262, 8, 8).fill(if on { accent() } else { line() }, 4);
        }
        self.count = 9;
        softkeys(root, "Select", "Back");
    }

    pub fn set_usb_line(&mut self, line: &'static str) {
        self.usb_line = line;
    }

    pub(crate) fn usb_screen(&mut self, root: Obj) {
        title(root, "USB storage");
        let card = root.rect(8, 60, 224, 150).fill_opa(card(), 140, 10);
        card.label(10, 16, 204, Font::S16, TEXT, Align::Center, "SD card");
        card.label(10, 52, 204, Font::S14, accent(), Align::Center, self.usb_line).ellipsis(40);
        card.label(10, 100, 204, Font::S12, SUB, Align::Center, "Plug in the USB cable.");
        card.label(10, 118, 204, Font::S12, SUB, Align::Center, "The phone leaves the card alone.");
        softkeys(root, "", "Stop");
    }

    /// Rows of the Audio test page: (name, largest value, value).
    pub fn set_tune_rows(&mut self, rows: &[(&'static str, u8, u8)]) {
        self.tune_len = rows.len().min(self.tune_rows.len());
        self.tune_rows[..self.tune_len].copy_from_slice(&rows[..self.tune_len]);
    }

    pub(crate) fn tune_screen(&mut self, root: Obj) {
        title(root, "Audio test");
        for i in 0..self.tune_len {
            let (name, max, v) = self.tune_rows[i];
            let y = 52 + i as i32 * 25;
            let on = i == self.sel;
            let r = root.rect(6, y, 228, 23).fill_opa(sel(), if on { 255 } else { 0 }, 8);
            r.label(8, 4, 110, Font::S12, TEXT, Align::Left, name);
            let mut t = crate::draw::Text::new();
            let _ = core::fmt::Write::write_fmt(&mut t, format_args!("< {v} / {max} >"));
            r.label(110, 4, 110, Font::S12, if on { TEXT } else { SUB }, Align::Right, t.as_str());
        }
        softkeys(root, "", "Stop");
    }

    pub fn is_moving(&self) -> bool {
        self.moving
    }

    pub(crate) fn menu_options_screen(&mut self, root: Obj) {
        title(root, "Options");
        for (i, t) in ["Move", "Info"].into_iter().enumerate() {
            let r = root.rect(8, 54 + i as i32 * 39, 224, 36);
            r.label(14, 10, 190, Font::S14, TEXT, Align::Left, t);
            self.rows[i] = Some(r);
        }
        self.count = 2;
        softkeys(root, "Select", "Back");
    }

    pub(crate) fn app_info_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let (name, kind, detail) = match (self.info_entry, self.info_app) {
            (_, Some(i)) => (host.app_name(i), "App on the SD card", host.app_id(i)),
            (Some(e), _) => (MENU[e], if matches!(MENU[e], "Music" | "Gallery" | "Files") { "App on the SD card" } else { "Built into the OS" }, ""),
            _ => ("", "", ""),
        };
        title(root, "Info");
        let card = root.rect(8, 60, 224, 130).fill_opa(card(), 140, 10);
        card.label(10, 14, 204, Font::S18, TEXT, Align::Center, name).ellipsis(24);
        card.label(10, 48, 204, Font::S12, SUB, Align::Center, kind);
        if !detail.is_empty() {
            card.label(10, 72, 204, Font::S12, accent(), Align::Center, detail).ellipsis(30);
        }
        card.label(10, 104, 204, Font::S12, SUB, Align::Center, "Hold OK in the menu for options");
        softkeys(root, "", "Back");
    }
}
