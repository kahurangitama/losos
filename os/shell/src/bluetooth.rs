//! Settings > Bluetooth: switch the radio on, become visible, search, pair.
use crate::draw::*;
use crate::{Action, Host, Screen, Shell};
use core::fmt::Write;
use sc_abi::key;
use sc_hal::{BtDevice, BtPair};
use sc_kernel::bluetooth::{Incoming, NotReceived, Stage, State};
use sc_nui::{icons, sym, window, Align, Font, Obj, Ui};

/// How long the platform keeps the phone visible (`Platform::bt_visible`).
pub(crate) const VISIBLE_MS: u32 = 60_000;

#[derive(Clone, Copy, PartialEq)]
enum Row {
    Power,
    Visible,
    Paired,
    Send,
    Unpair,
    Search,
    Device(usize),
}

#[derive(Clone, Copy)]
pub struct BtUi {
    /// The session as last seen (`System::bt`), for drawing.
    pub state: State,
    /// Power-on or search in progress: the page is drawn once before the blocking call.
    pub busy: Option<&'static str>,
}

impl Default for BtUi {
    fn default() -> Self {
        Self { state: State::OFF, busy: None }
    }
}

impl Shell {
    fn bt_devices(&self) -> &[BtDevice] {
        match &self.bt.state.status {
            Some(sc_hal::BtStatus { scan: Some(s), .. }) => &s.devices[..s.device_count as usize],
            _ => &[],
        }
    }

    fn bt_list(&self) -> ([Row; 10], usize) {
        let mut rows = [Row::Power; 10];
        let mut n = 1;
        if !self.bt.state.ready() || self.bt.busy.is_some() {
            return (rows, n);
        }
        let paired = self.bt.state.paired();
        for r in [Row::Visible, if paired { Row::Paired } else { Row::Search }].into_iter().chain(paired.then_some(Row::Send)).chain(paired.then_some(Row::Unpair)) {
            rows[n] = r;
            n += 1;
        }
        if !paired {
            for i in 0..self.bt_devices().len().min(rows.len() - n) {
                rows[n] = Row::Device(i);
                n += 1;
            }
        }
        (rows, n)
    }

    fn bt_visible_left(&self) -> Option<u32> {
        match self.bt.state.visible {
            Some(Ok(at)) if self.bt.state.peer.is_none() => Some(VISIBLE_MS.saturating_sub(self.now.wrapping_sub(at)) / 1000),
            _ => None,
        }
    }

    pub(crate) fn bt_settings_screen(&mut self, root: Obj) {
        title(root, "Bluetooth");
        let Some(_) = self.bt.state.status else {
            root.label(12, pick(120, 80), WIDE - 24, Font::S14, ink(), Align::Center, tr("Bluetooth is not available"));
            root.label(12, pick(142, 102), WIDE - 24, Font::S12, ink2(), Align::Center, tr("in this firmware build."));
            return softkeys(root, "", "Back");
        };
        if let Some(BtPair::Confirm(code)) = self.bt.state.pair {
            return self.bt_confirm(root, code);
        }
        let (rows, n) = self.bt_list();
        let l = self.make_list(root, pick(54, 41), fit(236, 149, BAR - 42), 40);
        for (i, row) in rows[..n].iter().enumerate() {
            let r = l.rect(2, i as i32 * 40 + 1, WIDE - 21, 38);
            let mut right = Text::new();
            let mut right_color = ink2();
            let (ic, name): (&str, &str) = match *row {
                Row::Power => {
                    let _ = right.write_str(tr(match self.bt.busy {
                        Some(_) if !self.bt.state.ready() => "Turning on...",
                        _ if self.bt.state.ready() => "On",
                        _ => "Off",
                    }));
                    if self.bt.state.ready() {
                        right_color = accent();
                    }
                    (sym::BLUETOOTH, tr("Bluetooth"))
                }
                Row::Visible => {
                    match (self.bt_visible_left(), self.bt.state.pair) {
                        (Some(_), Some(BtPair::Connecting)) => {
                            let _ = right.write_str(tr("Connecting..."));
                        }
                        (Some(s), _) => {
                            right.say("On, {} s", &[&s]);
                            right_color = accent();
                        }
                        _ => {
                            let _ = right.write_str(tr("Off"));
                        }
                    }
                    (sym::EYE, tr("Visible"))
                }
                Row::Paired => {
                    let _ = right.write_str(tr("Paired"));
                    right_color = accent();
                    (sym::OK, self.bt_peer_name())
                }
                Row::Send => (sym::IMAGE, tr("Send picture")),
                Row::Unpair => (sym::CLOSE, tr("Unpair")),
                Row::Search => {
                    match self.bt.busy {
                        Some(b) => {
                            let _ = right.write_str(tr(b));
                            right_color = accent();
                        }
                        None if self.bt.state.status.is_some_and(|s| s.scan.is_some()) && self.bt_devices().is_empty() => {
                            let _ = right.write_str(tr("None found"));
                        }
                        None => {}
                    }
                    (sym::LOOP, tr("Search for devices"))
                }
                Row::Device(d) => {
                    let dev = self.bt_devices()[d];
                    let connecting = self.bt.state.peer == Some(dev.addr) && self.bt.state.pair == Some(BtPair::Connecting);
                    let _ = right.write_str(tr(if connecting { "Pairing..." } else { kind(dev.class) }));
                    if connecting {
                        right_color = accent();
                    }
                    (kind_icon(dev.class), "")
                }
            };
            r.label(10, 10, 24, Font::S14, ink(), Align::Center, ic);
            let mut label = Text::new();
            let name = match *row {
                Row::Device(d) => {
                    device_name(&self.bt_devices()[d], &mut label);
                    label.as_str()
                }
                _ => name,
            };
            r.label(pick(42, 34), 11, WIDE - pick(128, 63), Font::S14, ink(), Align::Left, name).ellipsis(14);
            if COMPACT {
                r.texts_until(WIDE - 37 - sc_nui::text_width(Font::S12, right.as_str().as_bytes()));
            }
            r.label(WIDE - 116, 12, 88, Font::S12, right_color, Align::Right, right.as_str());
            if i + 1 < n {
                l.rect(14, i as i32 * 40 + 39, WIDE - 44, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = n;
        self.sel = self.sel.min(n - 1);
        let mut note = Text::new();
        if let Some(c) = self.bt.state.last {
            if c == 0 { note.say("Last send: done", &[]) } else { note.say("Last send failed, code {}", &[&c]) };
        }
        let hint = match rows[self.sel] {
            _ if self.bt.state.last.is_some() => note.as_str(),
            _ if self.bt.busy.is_some() => "Please wait...",
            _ if !self.bt.state.ready() => "Turn on to find and pair devices",
            Row::Device(_) => "Select a device to pair with it",
            Row::Visible if self.bt_visible_left().is_some() => "Pick this phone on the other device",
            Row::Visible => "Let other devices find this phone",
            Row::Paired => "Reconnects by itself, no code",
            Row::Send => "Send a picture to the paired device",
            Row::Unpair => "Forget this device and turn off",
            _ if self.bt_devices().is_empty() => "Searching takes about 10 seconds",
            _ => "Select a device to pair with it",
        };
        if n < 6 {
            root.label(12, pick(64, 50) + n as i32 * 40, WIDE - 24, Font::S12, ink2(), Align::Center, tr(hint));
        }
        let left = match rows[self.sel] {
            _ if self.bt.busy.is_some() => "",
            Row::Power => if self.bt.state.ready() { "Turn off" } else { "Turn on" },
            Row::Visible => if self.bt_visible_left().is_some() { "Hide" } else { "Show" },
            Row::Paired => "",
            Row::Send => "Choose",
            Row::Unpair => "Unpair",
            Row::Search => "Search",
            Row::Device(_) => "Pair",
        };
        softkeys(root, left, "Back");
    }

    fn bt_confirm(&mut self, root: Obj, code: u32) {
        let c = root.rect(pick(12, 8), fit(70, 26, 22), WIDE - pick(24, 16), fit(190, 162, 125)).fill(card(), 14).border(accent(), 1);
        c.icon((WIDE - pick(24, 16) - 32) / 2, fit(10, 6, -60), &icons::BLUETOOTH_32, accent());
        c.label(0, fit(48, 40, 4), WIDE - pick(24, 16), Font::S16, ink(), Align::Center, tr("Pairing request"));
        let mut name = Text::new();
        let _ = write!(name, "{}", self.bt_peer_name());
        c.label(10, fit(74, 60, 26), WIDE - 44, Font::S14, ink2(), Align::Center, name.as_str()).ellipsis(24);
        let mut digits = Text::new();
        let _ = write!(digits, "{:03} {:03}", code / 1000 % 1000, code % 1000);
        c.label(0, fit(102, 82, 48), WIDE - pick(24, 16), Font::S28, ink(), Align::Center, digits.as_str());
        c.label(pick(10, 2), fit(142, 118, 88), WIDE - pick(44, 22), Font::S12, ink2(), Align::Center, tr("Pair only if the same code"));
        c.label(pick(10, 2), fit(158, 134, 104), WIDE - pick(44, 22), Font::S12, ink2(), Align::Center, tr("is shown on the other device."));
        softkeys(root, "Pair", "Cancel");
    }

    pub(crate) fn bt_send_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Send picture");
        let n = host.picture_count().min(crate::MAX_ROWS);
        if n == 0 {
            root.label(12, pick(120, 80), WIDE - 24, Font::S14, ink(), Align::Center, tr("No pictures on the card"));
            return softkeys(root, "", "Back");
        }
        softkeys(root, "Send", "Back");
        let l = self.make_list(root, pick(54, 41), fit(234, 149, BAR - 42), 39);
        self.count = n;
        for i in 0..n {
            let r = l.rect(2, i as i32 * 39 + 1, WIDE - 21, 36);
            r.label(10, 10, 24, Font::S14, accent(), Align::Center, sym::IMAGE);
            r.label(44, 10, WIDE - 72, Font::S14, ink(), Align::Left, host.picture_name(i)).ellipsis(17);
            self.rows[i] = Some(r);
        }
    }

    pub(crate) fn bt_peer_name(&self) -> &str {
        self.bt.state.peer_name.get().unwrap_or(tr("Unknown device"))
    }

    /// What to call a device of the last search.
    pub(crate) fn bt_found_name(&self, addr: [u8; 6]) -> Text {
        let mut t = Text::new();
        if let Some(d) = self.bt_devices().iter().find(|d| d.addr == addr) {
            device_name(d, &mut t);
        }
        t
    }

    pub(crate) fn bt_settings_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let back = k == key::SOFT_R || k == key::END;
        if matches!(self.bt.state.pair, Some(BtPair::Confirm(_))) {
            return match k {
                key::OK | key::SOFT_L => Action::BtConfirm(true),
                _ if back => Action::BtConfirm(false),
                _ => Action::None,
            };
        }
        if self.bt.busy.is_some() {
            return Action::None;
        }
        match k {
            // the hint and the key name belong to the row
            key::UP => self.step_redrawn(ui, host, -1),
            key::DOWN => self.step_redrawn(ui, host, 1),
            _ if back => {
                self.show(ui, host, Screen::Settings, crate::menus::CONNECTIONS + 1)
            }
            key::OK | key::SOFT_L if self.bt.state.status.is_some() => {
                let (rows, _) = self.bt_list();
                return match rows[self.sel] {
                    Row::Power => Action::BtPower(!self.bt.state.ready()),
                    Row::Visible => Action::BtVisible,
                    Row::Paired => Action::None,
                    Row::Unpair => Action::BtUnpair,
                    Row::Send => {
                        self.show(ui, host, Screen::BtSend, 0);
                        return Action::None;
                    }
                    Row::Search => Action::BtSearch,
                    Row::Device(d) => Action::BtPairLaptop(self.bt_devices()[d].addr),
                };
            }
            _ => {}
        }
        Action::None
    }
}

/// The device's name as it sent it, or its kind when it sent none.
fn device_name(d: &BtDevice, out: &mut Text) {
    let len = (d.name_len as usize).min(d.name.len());
    let name = core::str::from_utf8(&d.name[..len]).ok().filter(|s| !s.trim().is_empty());
    let _ = match name {
        Some(s) => out.write_str(s),
        None => write!(out, "{} {:02X}{:02X}", tr(capital(kind(d.class))), d.addr[1], d.addr[0]),
    };
}

fn capital(s: &str) -> &str {
    match s {
        "headphones" => "Headphones",
        "headset" => "Headset",
        "speaker" => "Speaker",
        "computer" => "Computer",
        "phone" => "Phone",
        "car kit" => "Car kit",
        "keyboard" => "Keyboard",
        "watch" => "Watch",
        _ => "Device",
    }
}

/// Class of Device as a word for the list.
fn kind(cod: u32) -> &'static str {
    match (cod >> 8 & 0x1f, cod >> 2 & 0x3f) {
        (4, 1 | 2) => "headset",
        (4, 5 | 7) => "speaker",
        (4, 6) => "headphones",
        (4, 8) => "car kit",
        (4, _) => "audio",
        (1, _) => "computer",
        (2, _) => "phone",
        (5, _) => "keyboard",
        (7, _) => "watch",
        _ => "device",
    }
}

fn kind_icon(cod: u32) -> &'static str {
    match cod >> 8 & 0x1f {
        4 => sym::AUDIO,
        2 => sym::CALL,
        _ => sym::BLUETOOTH,
    }
}

/// `UiProvider::incoming`: the offered file over the shell or an app.
pub(crate) fn incoming_window(d: &mut dyn sc_hal::Display, now: u32, app: bool, file: Option<&Incoming>) {
    let first = !window::is_open();
    let Some(file) = file else {
        let kept = app && crate::runner::kept_screen().is_some();
        window::close(!kept);
        if kept {
            crate::runner::put_screen_back(d);
        } else {
            sc_nui::app::pump_now(d, now);
        }
        return;
    };
    if first && app {
        if sc_nui::app::active() {
            sc_nui::app::pump_now(d, now);
        }
        crate::runner::keep_screen(d);
    }
    let root = window::open();
    if let Some(px) = crate::runner::kept_screen().filter(|_| app) {
        root.fill(bg(), 0);
        root.image(sc_nui::W, sc_nui::H, px);
    }
    root.rect(0, 0, WIDE, HIGH).fill_opa(0, 120, 0);
    let c = root.rect(pick(12, 8), fit(70, 26, 22), WIDE - pick(24, 16), fit(190, 162, 125)).fill(card(), 14).border(accent(), 1);
    c.icon((WIDE - pick(24, 16) - 32) / 2, fit(10, 6, -60), &icons::BLUETOOTH_32, accent());
    let (title, right) = match file.stage {
        Stage::Asked => (tr("Receive file?"), "Decline"),
        Stage::Moving(_) => (tr("Receiving..."), "Cancel"),
        Stage::Received => (tr("File received"), "Close"),
        Stage::NotReceived(NotReceived::Interrupted) => (tr("Transfer interrupted"), "Close"),
        Stage::NotReceived(NotReceived::NotStored) => (tr("Could not save file"), "Close"),
    };
    c.label(8, fit(48, 40, 4), WIDE - 40, Font::S16, ink(), Align::Center, title);
    c.label(10, fit(80, 64, 30), WIDE - 44, Font::S14, ink(), Align::Center, file.offer.name.get().unwrap_or("file")).ellipsis(24);
    let mut size = Text::new();
    match (file.stage, file.offer.size) {
        (Stage::Moving(n), Some(all)) => size.say("{} of {} KB", &[&(n / 1024), &all.div_ceil(1024)]),
        (Stage::Moving(n), None) => size.say("{} KB", &[&(n / 1024)]),
        (_, Some(b)) if b >= 1024 => size.say("{} KB", &[&b.div_ceil(1024)]),
        (_, Some(b)) => size.say("{} bytes", &[&b]),
        _ => {}
    }
    c.label(10, fit(108, 90, 56), WIDE - 44, Font::S12, ink2(), Align::Center, size.as_str());
    match (file.stage, file.offer.size) {
        (Stage::Moving(n), Some(all)) if all > 0 => {
            let bar = c.rect(20, fit(146, 120, 92), WIDE - 64, 6).fill(line(), 3);
            bar.rect(0, 0, ((WIDE - 64) as u64 * n.min(all) as u64 / all as u64) as i32, 6).fill(accent(), 3);
        }
        _ => {
            c.label(10, fit(142, 118, 88), WIDE - 44, Font::S12, ink2(), Align::Center, tr("From the paired device"));
        }
    }
    softkeys(root, if file.stage == Stage::Asked { "Accept" } else { "" }, right);
    if first {
        c.slide_in_y(250, 200);
    }
}
