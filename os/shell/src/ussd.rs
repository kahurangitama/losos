//! The screen of a code sent to the network (USSD): what the network says, and the answer to its menu.
use crate::call::CodeKind;
use crate::draw::*;
use crate::messages::Line;
use crate::{dial_char, Action, Host, Screen, Shell};
use sc_abi::key;
use sc_hal::dsp::{Ussd, UssdState};
use sc_nui::{Align, Font, Obj, Ui};

pub(crate) struct Code {
    now: Ussd,
    text: Line<{ Ussd::TEXT }>,
    answer: Line<{ Ussd::ASK }>,
    /// How far the text is scrolled, and the most it can be.
    at: i32,
    end: i32,
    /// The user gave it up: what still comes of it opens no screen.
    left: bool,
    /// Where the screen leads back to.
    back: (Screen, usize),
}

impl Code {
    pub const NEW: Code =
        Code { now: Ussd { state: UssdState::None, turn: 0 }, text: Line::new(), answer: Line::new(), at: 0, end: 0, left: false, back: (Screen::Home, 0) };
}

/// Which codes may go to the network (3GPP TS 22.030, 6.5): the phone's own ones must not, and a changed PIN would be readable.
pub(crate) fn kind(s: &str) -> CodeKind {
    let framed = s.len() > 2 && s.starts_with(['*', '#']) && s.ends_with('#');
    if !s.contains(['*', '#']) {
        CodeKind::Number
    } else if !framed || s.contains('+') || s == "*#06#" || s.starts_with("**0") {
        CodeKind::Unknown
    } else {
        CodeKind::Network
    }
}

/// What the error of the network (GSM 04.80, 3.6.6) means to the user.
fn refused(error: u8) -> &'static str {
    match error {
        9 | 13 | 17 | 18 | 19 => "This service is not available",
        72 => "The network is busy",
        _ => "The network refused the code",
    }
}

impl Shell {
    /// The code to send or the answer that was typed.
    pub(crate) fn code_to_send(&self) -> &str {
        if self.code.now.state == UssdState::Menu { self.code.answer.as_str() } else { self.dialled() }
    }

    /// Take over the state of the dialogue. True if its screen is to be shown.
    pub(crate) fn follow_code(&mut self, now: Ussd, text: &[u8]) -> bool {
        if now == self.code.now {
            return false;
        }
        let c = &mut self.code;
        c.now = now;
        c.text.set(core::str::from_utf8(text).unwrap_or(""));
        (c.answer.len, c.at) = (0, 0);
        let left = c.left;
        c.left &= now.alive();
        if self.screen == Screen::Code {
            return true;
        }
        // the network may begin by itself
        let show = !left && !text.is_empty() && !self.call_alive();
        if show {
            self.code.back = (self.screen, self.sel);
        }
        show
    }

    /// The code is on its way.
    pub(crate) fn code_sent<H: Host>(&mut self, ui: &mut Ui, host: &H, now: Ussd) {
        if self.screen != Screen::Code {
            self.code.back = (self.screen, self.sel);
        }
        self.code.left = false;
        self.follow_code(now, &[]);
        self.show(ui, host, Screen::Code, 0);
    }

    pub(crate) fn code_screen(&mut self, root: Obj) {
        title(root, "Network service");
        let c = &mut self.code;
        let menu = c.now.state == UssdState::Menu;
        if c.text.len == 0 {
            let t = match c.now.state {
                UssdState::Asking => "Waiting for the network...",
                UssdState::Refused(e) => refused(e),
                UssdState::Silent => "The network does not answer",
                UssdState::Broken => "No connection",
                _ => "Done",
            };
            root.label(10, fit(140, 80, 70), WIDE - 20, Font::S16, ink(), Align::Center, tr(t)).wrap();
        } else {
            let high = if menu { fit(186, 100, 62) } else { fit(232, 148, 106) };
            let l = root.rect(8, pick(50, 40), WIDE - 16, high).fill(card(), 10).scrollable();
            let h = l.label(10, 8, WIDE - 36, Font::S14, ink(), Align::Left, c.text.as_str()).wrap();
            // gives the box its full scroll height
            l.rect(0, h + 15, 1, 1);
            c.end = (h + 16 - high).max(0);
            c.at = c.at.clamp(0, c.end);
            l.scroll_to(c.at, false);
            self.list = Some(l);
        }
        if menu {
            let mut t = Line::<{ Ussd::ASK + 1 }>::new();
            t.set(c.answer.as_str());
            t.push('|');
            root.rect(8, fit(244, 146, 107), WIDE - 16, 38).fill(card(), 10).border(accent(), 1).label(12, 11, WIDE - 40, Font::S14, ink(), Align::Left, t.as_str());
        }
        match c.now.state {
            UssdState::Menu => softkeys(root, "Send", if c.answer.len == 0 { "Cancel" } else { "Delete" }),
            UssdState::Asking => softkeys(root, "", "Cancel"),
            _ => softkeys(root, "", "Back"),
        }
    }

    pub(crate) fn code_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        let c = &mut self.code;
        let menu = c.now.state == UssdState::Menu;
        match k {
            key::UP | key::DOWN => {
                c.at = (c.at + if k == key::UP { -72 } else { 72 }).clamp(0, c.end);
                if let Some(l) = self.list {
                    l.scroll_to(c.at, self.animate);
                }
                return Action::None;
            }
            key::OK | key::SOFT_L | key::CALL if menu => return if c.answer.len > 0 { Action::SendCode } else { Action::None },
            key::SOFT_R if menu && c.answer.len > 0 => c.answer.len -= 1,
            key::SOFT_R | key::END | key::OK if !c.now.alive() || k != key::OK => {
                let stop = c.now.alive();
                c.left = stop;
                let (screen, sel) = c.back;
                self.show(ui, host, screen, sel);
                return if stop { Action::StopCode } else { Action::None };
            }
            _ => match dial_char(k) {
                // a line of the box
                Some(d) if menu && c.answer.len < 20 => c.answer.push(d as char),
                _ => return Action::None,
            },
        }
        self.show(ui, host, Screen::Code, 0);
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_codes_for_the_network_go_there() {
        for s in ["*111#", "*100*1#", "#100#", "*#21#", "##002#"] {
            assert!(kind(s) == CodeKind::Network, "{s}");
        }
        for s in ["*#06#", "**04*1111*2222*2222#", "**05*1*2*2#", "+38#", "*111", "#", "*#"] {
            assert!(kind(s) == CodeKind::Unknown, "{s}");
        }
        assert!(kind("+380") == CodeKind::Number);
    }
}
