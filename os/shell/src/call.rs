//! The screen of a phone call.
use crate::calls::Kind;
use crate::contacts::Match;
use crate::draw::*;
use crate::sms::name_of;
use crate::{dial_char, Action, Host, Screen, Shell};
use core::fmt::Write;
use sc_abi::key;
use sc_hal::dsp::{CallState, Order, PhoneCall};
use sc_nui::{icons, Align, Font, Obj, Ui};

/// What was typed on the Phone page.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum CodeKind {
    Number,
    /// A code the network answers.
    Network,
    Unknown,
}

impl Shell {
    /// The number to call: what was typed, or that of the contact.
    pub fn dialled(&self) -> &str {
        core::str::from_utf8(&self.number[..self.number_len]).unwrap_or("")
    }

    pub(crate) fn call_alive(&self) -> bool {
        self.call.alive()
    }

    pub(crate) fn call_state(&self) -> CallState {
        self.call.state
    }

    /// Take over the state of the call. True if there is something new to draw; a call that begins opens its screen.
    pub fn follow_call(&mut self, now: PhoneCall) -> bool {
        let was = core::mem::replace(&mut self.call, now);
        // made louder or quieter at the ear: the mixer keeps it for the next call
        if now.alive() && was.alive() && !now.speaker && !was.speaker && now.volume != was.volume && now.volume > 0 {
            self.mixer[crate::VOICE] = Self::call_level(now.volume);
        }
        if now.alive() && !was.alive() && self.screen != Screen::Call {
            self.call_back = (self.screen, self.sel);
        }
        if now.alive() && !was.alive() {
            (self.talked, self.declined) = (false, false);
            self.tones = Text::new();
        }
        self.talked |= now.state == CallState::Active;
        // one that came and went while an app ran is only seen as over
        let unseen = now.state == CallState::Over && (was.number, was.incoming, was.seconds) != (now.number, now.incoming, now.seconds);
        if !now.alive() && (was.alive() || unseen) {
            if !was.alive() {
                (self.talked, self.declined) = (now.seconds > 0, false);
            }
            let call = if now.state == CallState::Over { now } else { was };
            let kind = match call.incoming {
                false => Kind::Ours,
                true if self.talked => Kind::Answered,
                true if self.declined => Kind::Declined,
                true => Kind::New,
            };
            self.ended = Some((kind, call));
            self.journal.call_added();
        }
        was != now
    }

    /// End the call, or refuse it.
    pub(crate) fn hang_up(&mut self) -> Order {
        self.declined = self.call.state == CallState::Incoming;
        Order::HangUp
    }

    /// Ask for the call to `dialled()`, if it can be one.
    pub(crate) fn place_call(&mut self, ui: &Ui) -> Action {
        let n = self.dialled();
        if n.is_empty() {
            return Action::None;
        }
        match crate::ussd::kind(n) {
            CodeKind::Number => Action::Dial,
            CodeKind::Network => Action::SendCode,
            CodeKind::Unknown => {
                self.toast(ui, "This code is not supported");
                Action::None
            }
        }
    }

    /// The contacts the typed number may belong to, three at most.
    pub(crate) fn dial_matches<H: Host>(&self, host: &H) -> ([usize; 3], usize) {
        let (all, typed) = (host.contacts(), self.dialled().as_bytes());
        let mut found = ([0; 3], 0);
        if typed.len() > 1 {
            for i in (0..all.len()).filter(|&i| all.find(i, typed).is_some()).take(if FLAT { 2 } else { 3 }) {
                found.0[found.1] = i;
                found.1 += 1;
            }
        }
        found
    }

    pub(crate) fn call_match<H: Host>(&mut self, ui: &mut Ui, host: &H) -> Action {
        let (found, n) = self.dial_matches(host);
        if self.sel > n {
            return Action::None;
        }
        self.call_contact(ui, host, found[self.sel - 1])
    }

    /// Type a number (102:4142).
    pub(crate) fn dial<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Dialling");
        title_note(root, "SIM 1");
        let c = root.rect(8, FIELD, WIDE - 16, fit(62, 50, 34)).fill(raised(), 10).border(sel_line(), 1);
        let n = self.number_len;
        let number = phone_number(self.dialled());
        let (font, top, h) = match sc_nui::text_width(Font::DisplayTitle, number.as_str().as_bytes()) {
            w if w <= WIDE - 36 => (Font::DisplayTitle, 5, 20),
            _ if sc_nui::text_width(Font::Headline, number.as_str().as_bytes()) <= WIDE - 36 => (Font::Headline, 9, 18),
            _ => (Font::Caption, 11, 14),
        };
        if n == 0 {
            c.label(0, fit(21, 15, 7), WIDE - 18, Font::Body, ink2(), Align::Center, tr("Enter a number"));
        } else {
            let w = sc_nui::text_width(font, number.as_str().as_bytes());
            let x = (WIDE - 18 - w - 4) / 2;
            let l = c.label(x, top, w + 2, font, ink(), Align::Left, number.as_str());
            c.rect(x + w + 2, top + 3, 2, h).fill(accent2(), 0);
            // the number makes room for the new digit, or closes up
            if self.animate && self.dial_shown != n {
                let half = w / n as i32 / 2;
                match self.dial_shown {
                    0 => l.spring_from(0, 18, 220, 0),
                    was => l.slide_from(if was < n { half } else { -half }, 0, 100),
                }
            }
            // a Ukrainian number has a length that is known
            let full = match self.number[0] {
                b'0' if self.number[1] != b'0' || n < 2 => 10,
                b'+' if self.dialled().starts_with("+380") => 13,
                _ => 0,
            };
            if full > n && !FLAT {
                let mut t = Text::new();
                t.say(crate::lang::plural(full - n, "{} more digit", "{} more digits|few", "{} more digits"), &[&(full - n)]);
                c.label(0, pick(33, 30), WIDE - 18, Font::Caption, ink2(), Align::Center, t.as_str());
            }
        }
        self.dial_shown = n;
        let all = host.contacts();
        let (found, count) = self.dial_matches(host);
        self.sel = self.sel.min(count);
        if count > 0 && !COMPACT {
            root.label(10, 116, WIDE - 40, Font::Caption, info(), Align::Left, tr("MATCHES"));
        }
        for (row, &i) in found[..count].iter().enumerate() {
            let r = root.rect(4, fit(135, 92, 77) + row as i32 * pick(ROW2, 33), WIDE - 8, ROW2 - 2);
            let on = self.sel == row + 1;
            avatar(r, 4, 5, 24, Some(all.name(i)));
            let part = all.find(i, self.dialled().as_bytes());
            let (name, digits) = match part {
                Some(Match::Name(a, n)) => (Some((a, n)), None),
                Some(Match::Number(a, n)) => (None, Some(part_in_groups(all.number(i), (a, n)))),
                None => (None, None),
            };
            marked(r, 36, 1, WIDE - 54, Font::Body, ink(), all.name(i), name);
            marked(r, 36, 18, WIDE - 54, Font::Caption, if on { sel_sub() } else { ink2() }, phone_number(all.number(i)).as_str(), digits);
            self.rows[row + 1] = Some(r);
        }
        self.count = count + 1;
        if !COMPACT {
            key_chip(root, 53, 272, false).icon(2, 2, &icons::PHONE_10, good());
            root.label(72, 273, 62, Font::Caption, ink2(), Align::Left, tr("dials ·"));
            key_chip(root, WIDE - 106, 272, false).label(0, 0, 14, Font::Caption, ink(), Align::Center, "*");
            root.label(WIDE - 87, 273, 86, Font::Caption, ink2(), Align::Left, tr("twice: +"));
        }
        if n == 0 {
            keys(root, "Options", "Calls", "Back");
        } else {
            keys(root, "Options", "Dial", "Erase");
        }
    }

    /// 53:1184
    pub(crate) fn call_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let c = &self.call;
        let active = c.state == CallState::Active;
        title(root, if active { "Conversation" } else if c.incoming { "Incoming call" } else { "Call" });
        title_note(root, "SIM 1");
        let number = c.number();
        let name = name_of(host.contacts(), number);
        let (x, y) = if FLAT { (10, 50) } else { ((WIDE - 76) / 2, pick(50, 39)) };
        // what stands under the picture, or beside it
        let (at, room) = if FLAT { (94, WIDE - 100) } else { (8, WIDE - 16) };
        root.rect(x + 5, y + 5, 66, 66).fill(raised(), 32);
        root.ring(x, y, 76, 5, 100, [sel(), sel(), raised()]);
        root.ring(x + 6, y + 6, 64, 2, 100, [good(), good(), raised()]);
        let picture = avatar(root, x + 10, y + 10, 56, name);
        let grouped = phone_number(number);
        let who = name.unwrap_or(if number.is_empty() { tr("Unknown number") } else { grouped.as_str() });
        root.label(at, fit(132, 115, 58), room, Font::Headline, ink(), Align::Center, who).ellipsis(20);
        if name.is_some() && !COMPACT {
            root.label(8, 152, WIDE - 16, Font::Caption, ink2(), Align::Center, grouped.as_str());
        }
        let mut t = Text::new();
        if active {
            let _ = write!(t, "{:02}:{:02}", c.seconds / 60, c.seconds % 60);
            let w = sc_nui::text_width(Font::DisplayTitle, t.as_str().as_bytes());
            let x = at + (room - w - 12) / 2;
            root.rect(x, fit(178, 145, 94), 6, 6).fill(good(), 3);
            root.label(x + 12, fit(168, 135, 84), w + 2, Font::DisplayTitle, ink(), Align::Left, t.as_str());
        } else {
            let _ = t.write_str(tr(match c.state {
                CallState::Dialling => "Calling...",
                CallState::Ringing => "Ringing",
                CallState::Incoming => "Is calling you",
                CallState::Ending => "Ending the call",
                _ => ended(c.cause),
            }));
            root.label(at, fit(172, 137, 84), room, Font::Headline, accent(), Align::Center, t.as_str()).ellipsis(20);
        }
        if matches!(c.state, CallState::Dialling | CallState::Ringing | CallState::Incoming) {
            self.call_dots = Some((core::array::from_fn(|i| root.rect(at + room / 2 - 17 + 14 * i as i32, fit(200, 164, 112), 6, 6).fill(accent(), 3)), picture));
        }
        if active && !(COMPACT && self.tones.as_str().is_empty()) {
            let tones = self.tones.as_str();
            let (text, color) = if tones.is_empty() { (tr("2G, regular voice quality"), ink2()) } else { (tones, ink()) };
            root.label(at, fit(198, 164, 114), room, Font::Caption, color, Align::Center, text);
        }
        if !COMPACT && c.alive() && c.state != CallState::Incoming && c.state != CallState::Ending {
            for (x, icon, name, on) in [(65, &icons::VOLUME_14, tr("Loud"), c.speaker), (122, &icons::KEYPAD_14, tr("Keys"), active && !self.tones.as_str().is_empty())] {
                let b = root.rect(x, 220, 53, 44).fill(if on { sel() } else { card() }, 8).border(if on { sel_line() } else { line() }, 1);
                b.icon(19, 6, icon, if on { WHITE } else { accent() });
                b.label(0, 24, 51, Font::Caption, if on { ink() } else { ink2() }, Align::Center, name);
            }
            for (x, icon) in [(38, &icons::CHEV_U_10), (57, &icons::CHEV_D_10)] {
                key_chip(root, x, 272, false).icon(2, 2, icon, ink());
            }
            let mut t = Text::new();
            t.say("volume {} ·", &[&Shell::call_level(c.volume)]);
            root.label(76, 273, 72, Font::Caption, ink2(), Align::Left, t.as_str());
            key_chip(root, WIDE - 94, 272, false).icon(2, 2, &icons::PHONE_END_10, bad());
            root.label(WIDE - 75, 273, 74, Font::Caption, ink2(), Align::Left, tr("ends"));
        }
        match c.state {
            CallState::Incoming => keys(root, "", "Answer", "Decline"),
            CallState::Ending => {}
            _ if c.alive() => keys(root, if c.speaker { "Earpiece" } else { "Speaker" }, "", "End call"),
            _ => keys(root, "", "", "Back"),
        }
    }

    /// While nobody has answered: a wave through the dots every second, and the picture of a caller shakes.
    pub(crate) fn call_waits(&mut self) {
        let Some((dots, picture)) = self.call_dots.filter(|_| self.animate && self.now.wrapping_sub(self.dots_at) >= 1000) else { return };
        self.dots_at = self.now;
        for (i, d) in dots.into_iter().enumerate() {
            d.hop(-7, 420, 110 * i as u32);
        }
        if self.call.state == CallState::Incoming {
            picture.shake(7, 500);
        }
    }

    pub(crate) fn call_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        if !self.call.alive() {
            if k == key::SOFT_R || k == key::OK {
                let (screen, sel) = self.call_back;
                self.show(ui, host, screen, sel);
            }
            return Action::None;
        }
        match (self.call.state, dial_char(k)) {
            (CallState::Incoming, _) if matches!(k, key::CALL | key::SOFT_L | key::OK) => Action::Call(Order::Answer),
            (CallState::Active, Some(c)) => {
                // the last ones that fit in the line
                let mut t = Text::new();
                let old = self.tones.as_str();
                let _ = write!(t, "{}{}", &old[old.len().saturating_sub(17)..], c as char);
                self.tones = t;
                self.show(ui, host, Screen::Call, 0);
                Action::Call(Order::Tone(c))
            }
            (CallState::Dialling | CallState::Ringing | CallState::Active, _) if matches!(k, key::UP | key::DOWN) => Action::Call(Order::Volume(k == key::UP)),
            (CallState::Dialling | CallState::Ringing | CallState::Active, _) if k == key::SOFT_L => Action::Call(Order::Speaker(!self.call.speaker)),
            _ if k == key::SOFT_R => Action::Call(self.hang_up()),
            _ => Action::None,
        }
    }
}

/// What the cause of the network (GSM 04.08, annex H) means to the user.
fn ended(cause: u8) -> &'static str {
    match cause {
        0 => "No connection",
        1 | 28 => "Wrong number",
        17 => "The line is busy",
        18 | 19 => "No answer",
        21 => "Call declined",
        20 | 27 => "Phone is switched off",
        8 | 50 => "The network does not allow this call",
        34 | 38 | 41 | 42 | 47 => "The network is busy",
        _ => "Call ended",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Contacts;

    struct Bare(Contacts);
    impl Host for Bare {
        fn contacts(&self) -> &Contacts {
            &self.0
        }
    }

    #[test]
    fn a_number_is_typed_and_called_and_the_call_answered_and_ended() {
        let _tree = crate::walk::TREE.lock();
        // SAFETY: `TREE` is held
        let mut ui = unsafe { Ui::init() };
        let mut host = Bare(Contacts::new());
        let mut sh = Shell::new();
        let mut press = |sh: &mut Shell, k| sh.key(&mut ui, &mut host, k);
        for k in [key::STAR, key::STAR, key::DIGIT0 + 3, key::DIGIT0 + 8] {
            press(&mut sh, k);
        }
        assert_eq!(sh.dialled(), "+38");
        assert!(press(&mut sh, key::CALL) == Action::Dial);
        press(&mut sh, key::POUND);
        assert!(press(&mut sh, key::CALL) == Action::None);

        let call = |state| PhoneCall { state, incoming: true, ..Default::default() };
        assert!(sh.follow_call(call(CallState::Incoming)));
        assert!(!sh.follow_call(call(CallState::Incoming)));
        sh.screen = Screen::Call;
        assert!(press(&mut sh, key::DIGIT0) == Action::None);
        assert!(press(&mut sh, key::CALL) == Action::Call(Order::Answer));
        sh.follow_call(call(CallState::Active));
        assert!(press(&mut sh, key::SOFT_L) == Action::Call(Order::Speaker(true)));
        assert!(press(&mut sh, key::DIGIT0 + 5) == Action::Call(Order::Tone(b'5')));
        assert!(press(&mut sh, key::POUND) == Action::Call(Order::Tone(b'#')));
        assert_eq!(sh.tones.as_str(), "5#");
        assert!(press(&mut sh, key::UP) == Action::Call(Order::Volume(true)));
        sh.follow_call(call(CallState::Over));
        assert_eq!(sh.ended.take().map(|e| e.0), Some(Kind::Answered));
        sh.follow_call(call(CallState::Over));
        assert!(sh.ended.is_none());
        sh.follow_call(call(CallState::Incoming));
        assert!(press(&mut sh, key::SOFT_R) == Action::Call(Order::HangUp));
        sh.follow_call(call(CallState::Over));
        assert_eq!(sh.ended.take().map(|e| e.0), Some(Kind::Declined));
        sh.follow_call(call(CallState::Incoming));
        sh.follow_call(call(CallState::Over));
        assert_eq!(sh.ended.take().map(|e| e.0), Some(Kind::New));
        // while an app ran
        sh.follow_call(PhoneCall { len: 1, number: [b'5'; 21], ..call(CallState::Over) });
        assert_eq!(sh.ended.take().map(|e| e.0), Some(Kind::New));
        sh.follow_call(call(CallState::Over));
        press(&mut sh, key::SOFT_R);
        assert!(sh.screen() == Screen::Dial);
        // the service menu has no other door, and a release has not even this one
        sh.screen = Screen::Home;
        for c in "#*56767*#".bytes() {
            #[cfg(feature = "dev")]
            assert!(sh.screen() != Screen::Tests);
            press(&mut sh, match c {
                b'*' => key::STAR,
                b'#' => key::POUND,
                d => key::DIGIT0 + (d - b'0') as u16,
            });
        }
        #[cfg(feature = "dev")]
        assert!(crate::tests::CODE == "#*56767*#" && sh.screen() == Screen::Tests && sh.dialled().is_empty());
        #[cfg(not(feature = "dev"))]
        assert!(sh.screen() == Screen::Dial && sh.dialled() == "#*56767*#");
    }
}
