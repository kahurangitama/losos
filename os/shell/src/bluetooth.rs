//! Settings > Bluetooth: switch the radio on, become visible, search, pair.
use crate::draw::*;
use crate::{Action, Host, Screen, Shell};
use core::fmt::Write;
use sc_abi::key;
use sc_hal::{BtDevice, BtPair};
use sc_nui::{sym, Align, Font, Obj, Ui};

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

/// What the user asked for, separate from what the controller does right now (pairing failures turn it off).
#[derive(Clone, Copy, Default)]
pub struct BtUi {
    /// Bluetooth switched on in Settings.
    pub want: bool,
    /// Power-on or search in progress: the page is drawn once before the blocking call.
    pub busy: Option<&'static str>,
    /// The device being paired from the phone, or the one that is paired.
    pub peer: Option<[u8; 6]>,
    pub peer_name: [u8; 24],
    pub peer_len: u8,
    /// A file offered by the other device, and the page to return to once it is answered.
    pub offer_name: [u8; 32],
    pub offer_len: u8,
    pub offer_size: Option<u32>,
    pub back: Option<(Screen, usize)>,
    /// A picture is on its way to the paired device.
    pub sending: bool,
    /// How the last send ended: 0 sent, else the failure code (1 no link, 2 no service, 3 RFCOMM, 4 OBEX, 5 refused, 6 other).
    pub last: Option<u8>,
}

impl Shell {
    pub(crate) fn bt_on(&self) -> bool {
        self.hardware.bt_status.is_some_and(|s| s.error == 0 && s.stage >= 12 && s.controller.is_some_and(|c| c.address_ok))
    }

    fn bt_devices(&self) -> &[BtDevice] {
        match &self.hardware.bt_status {
            Some(sc_hal::BtStatus { scan: Some(s), .. }) => &s.devices[..s.device_count as usize],
            _ => &[],
        }
    }

    fn bt_list(&self) -> ([Row; 10], usize) {
        let mut rows = [Row::Power; 10];
        let mut n = 1;
        if !self.bt_on() || self.bt.busy.is_some() {
            return (rows, n);
        }
        let paired = self.hardware.bt_pair == Some(BtPair::Paired);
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
        match self.hardware.bt_visible {
            Some(Ok(at)) if self.bt.peer.is_none() => Some(VISIBLE_MS.saturating_sub(self.now.wrapping_sub(at)) / 1000),
            _ => None,
        }
    }

    pub(crate) fn bt_settings_screen(&mut self, root: Obj) {
        title(root, "Bluetooth");
        let Some(_) = self.hardware.bt_status else {
            root.label(12, 120, 216, Font::S14, TEXT, Align::Center, tr("Bluetooth is not available"));
            root.label(12, 142, 216, Font::S12, SUB, Align::Center, tr("in this firmware build."));
            return softkeys(root, "", "Back");
        };
        if let Some(BtPair::Confirm(code)) = self.hardware.bt_pair {
            return self.bt_confirm(root, code);
        }
        let (rows, n) = self.bt_list();
        let l = self.make_list(root, 54, 236, 40);
        for (i, row) in rows[..n].iter().enumerate() {
            let r = l.rect(2, i as i32 * 40 + 1, 219, 38);
            let mut right = Text::new();
            let mut right_color = SUB;
            let (ic, name): (&str, &str) = match *row {
                Row::Power => {
                    let _ = right.write_str(tr(match self.bt.busy {
                        Some(_) if !self.bt_on() => "Turning on...",
                        _ if self.bt_on() => "On",
                        _ => "Off",
                    }));
                    if self.bt_on() {
                        right_color = accent();
                    }
                    (sym::BLUETOOTH, tr("Bluetooth"))
                }
                Row::Visible => {
                    match (self.bt_visible_left(), self.hardware.bt_pair) {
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
                        None if self.hardware.bt_status.is_some_and(|s| s.scan.is_some()) && self.bt_devices().is_empty() => {
                            let _ = right.write_str(tr("None found"));
                        }
                        None => {}
                    }
                    (sym::LOOP, tr("Search for devices"))
                }
                Row::Device(d) => {
                    let dev = self.bt_devices()[d];
                    let connecting = self.bt.peer == Some(dev.addr) && self.hardware.bt_pair == Some(BtPair::Connecting);
                    let _ = right.write_str(tr(if connecting { "Pairing..." } else { kind(dev.class) }));
                    if connecting {
                        right_color = accent();
                    }
                    (kind_icon(dev.class), "")
                }
            };
            r.label(10, 10, 24, Font::S14, TEXT, Align::Center, ic);
            let mut label = Text::new();
            let name = match *row {
                Row::Device(d) => {
                    device_name(&self.bt_devices()[d], &mut label);
                    label.as_str()
                }
                _ => name,
            };
            r.label(42, 11, 112, Font::S14, TEXT, Align::Left, name).ellipsis(14);
            r.label(124, 12, 88, Font::S12, right_color, Align::Right, right.as_str());
            if i + 1 < n {
                l.rect(14, i as i32 * 40 + 39, 196, 1).fill(line(), 0);
            }
            self.rows[i] = Some(r);
        }
        self.count = n;
        self.sel = self.sel.min(n - 1);
        let mut note = Text::new();
        if let Some(c) = self.bt.last {
            if c == 0 { note.say("Last send: done", &[]) } else { note.say("Last send failed, code {}", &[&c]) };
        }
        let hint = match rows[self.sel] {
            _ if self.bt.last.is_some() => note.as_str(),
            _ if self.bt.busy.is_some() => "Please wait...",
            _ if !self.bt_on() => "Turn on to find and pair devices",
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
            root.label(12, 64 + n as i32 * 40, 216, Font::S12, SUB, Align::Center, tr(hint));
        }
        let left = match rows[self.sel] {
            _ if self.bt.busy.is_some() => "",
            Row::Power => if self.bt_on() { "Turn off" } else { "Turn on" },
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
        let c = root.rect(12, 70, 216, 190).fill(card(), 14).border(accent(), 1);
        c.label(0, 14, 216, Font::S28, accent(), Align::Center, sym::BLUETOOTH);
        c.label(0, 48, 216, Font::S16, TEXT, Align::Center, tr("Pairing request"));
        let mut name = Text::new();
        let _ = write!(name, "{}", self.bt_peer_name());
        c.label(10, 74, 196, Font::S14, SUB, Align::Center, name.as_str()).ellipsis(24);
        let mut digits = Text::new();
        let _ = write!(digits, "{:03} {:03}", code / 1000 % 1000, code % 1000);
        c.label(0, 102, 216, Font::S28, TEXT, Align::Center, digits.as_str());
        c.label(10, 142, 196, Font::S12, SUB, Align::Center, tr("Pair only if the same code"));
        c.label(10, 158, 196, Font::S12, SUB, Align::Center, tr("is shown on the other device."));
        softkeys(root, "Pair", "Cancel");
    }

    /// Ask whether to take the file `name` the paired device wants to send.
    pub(crate) fn bt_set_offer(&mut self, name: &[u8], size: Option<u32>) {
        let n = name.len().min(self.bt.offer_name.len());
        self.bt.offer_name[..n].copy_from_slice(&name[..n]);
        self.bt.offer_len = n as u8;
        self.bt.offer_size = size;
    }

    pub(crate) fn bt_offer_screen(&mut self, root: Obj) {
        let c = root.rect(12, 70, 216, 190).fill(card(), 14).border(accent(), 1);
        c.label(0, 14, 216, Font::S28, accent(), Align::Center, sym::BLUETOOTH);
        c.label(0, 48, 216, Font::S16, TEXT, Align::Center, tr("Receive file?"));
        let name = core::str::from_utf8(&self.bt.offer_name[..self.bt.offer_len as usize]).unwrap_or("file");
        c.label(10, 80, 196, Font::S14, TEXT, Align::Center, name).ellipsis(24);
        let mut size = Text::new();
        match self.bt.offer_size {
            Some(b) if b >= 1024 => {
                size.say("{} KB", &[&b.div_ceil(1024)]);
            }
            Some(b) => {
                size.say("{} bytes", &[&b]);
            }
            None => {}
        }
        c.label(10, 108, 196, Font::S12, SUB, Align::Center, size.as_str());
        c.label(10, 142, 196, Font::S12, SUB, Align::Center, tr("From the paired device"));
        softkeys(root, "Accept", "Decline");
    }

    pub(crate) fn bt_send_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Send picture");
        let n = host.picture_count().min(crate::MAX_ROWS);
        if n == 0 {
            root.label(12, 120, 216, Font::S14, TEXT, Align::Center, tr("No pictures on the card"));
            return softkeys(root, "", "Back");
        }
        softkeys(root, "Send", "Back");
        let l = self.make_list(root, 54, 234, 39);
        self.count = n;
        for i in 0..n {
            let r = l.rect(2, i as i32 * 39 + 1, 219, 36);
            r.label(10, 10, 24, Font::S14, accent(), Align::Center, sym::IMAGE);
            r.label(44, 10, 168, Font::S14, TEXT, Align::Left, host.picture_name(i)).ellipsis(17);
            self.rows[i] = Some(r);
        }
    }

    fn bt_peer_name(&self) -> &str {
        match self.bt.peer_len {
            0 => tr("Unknown device"),
            n => core::str::from_utf8(&self.bt.peer_name[..n as usize]).unwrap_or(tr("Unknown device")),
        }
    }

    /// Remember the device being paired; the name comes from the last search, if it was in it.
    pub(crate) fn bt_set_peer(&mut self, addr: Option<[u8; 6]>) {
        self.bt.peer = addr;
        self.bt.peer_len = 0;
        let Some(addr) = addr else { return };
        if let Some(d) = self.bt_devices().iter().find(|d| d.addr == addr).copied() {
            let mut t = Text::new();
            device_name(&d, &mut t);
            let s = t.as_str().as_bytes();
            let n = s.len().min(self.bt.peer_name.len());
            self.bt.peer_name[..n].copy_from_slice(&s[..n]);
            self.bt.peer_len = n as u8;
        }
    }

    pub(crate) fn bt_settings_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let back = k == key::SOFT_R || k == key::END;
        if matches!(self.hardware.bt_pair, Some(BtPair::Confirm(_))) {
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
            key::UP => self.step(host, -1),
            key::DOWN => self.step(host, 1),
            _ if back => {
                self.slide = -crate::SLIDE_PX;
                self.enter_group(crate::menus::CONNECTIONS, 0);
                self.show_group(ui, host)
            }
            key::OK | key::SOFT_L if self.hardware.bt_status.is_some() => {
                let (rows, _) = self.bt_list();
                return match rows[self.sel] {
                    Row::Power => Action::BtPower(!self.bt_on()),
                    Row::Visible => Action::BtVisible,
                    Row::Paired => Action::None,
                    Row::Unpair => Action::BtUnpair,
                    Row::Send => {
                        self.slide = crate::SLIDE_PX;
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
