//! The screen of a phone call.
use crate::calls::Kind;
use crate::draw::*;
use crate::sms::name_of;
use crate::{dial_char, Action, Host, Screen, Shell};
use core::fmt::Write;
use sc_abi::key;
use sc_hal::dsp::{CallState, Order, PhoneCall};
use sc_nui::{Align, Font, Obj, Ui};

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

    pub(crate) fn call_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let c = &self.call;
        title(root, if c.incoming { "Incoming call" } else { "Call" });
        let picture = avatar(root, 88, 62, 64, if c.state == CallState::Over { 0x5a6070 } else { 0x4f7be0 });
        let number = c.number();
        let name = name_of(host.contacts(), number);
        let who = name.unwrap_or(if number.is_empty() { tr("Unknown number") } else { number });
        root.label(8, 142, 224, Font::S18, ink(), Align::Center, who).ellipsis(22);
        if name.is_some() {
            root.label(8, 170, 224, Font::S14, ink2(), Align::Center, number);
        }
        let mut t = Text::new();
        let _ = match c.state {
            CallState::Active => write!(t, "{:02}:{:02}", c.seconds / 60, c.seconds % 60),
            s => t.write_str(tr(match s {
                CallState::Dialling => "Calling...",
                CallState::Ringing => "Ringing",
                CallState::Incoming => "Is calling you",
                CallState::Ending => "Ending the call",
                _ => ended(c.cause),
            })),
        };
        root.label(8, 206, 224, Font::S16, accent(), Align::Center, t.as_str());
        if matches!(c.state, CallState::Dialling | CallState::Ringing | CallState::Incoming) {
            self.call_dots = Some((core::array::from_fn(|i| root.rect(103 + 14 * i as i32, 196, 6, 6).fill(accent(), 3)), picture));
        }
        if c.alive() && c.state != CallState::Incoming {
            let mut t = Text::new();
            let _ = write!(t, "{} {}", tr("Volume"), c.volume);
            root.label(8, 234, 224, Font::S14, ink2(), Align::Center, t.as_str());
            root.label(8, 256, 224, Font::S18, ink(), Align::Center, self.tones.as_str());
        }
        match c.state {
            CallState::Incoming => softkeys(root, "Answer", "Decline"),
            CallState::Ending => {}
            _ if c.alive() => softkeys(root, if c.speaker { "Earpiece" } else { "Speaker" }, "End call"),
            _ => softkeys(root, "", "Back"),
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
        fn app_count(&self) -> usize {
            0
        }
        fn app_name(&self, _: usize) -> &str {
            ""
        }
        fn contacts(&self) -> &Contacts {
            &self.0
        }
    }

    #[test]
    fn a_number_is_typed_and_called_and_the_call_answered_and_ended() {
        // SAFETY: the only user of the widget tree in this process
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
        // the service menu has no other door
        sh.screen = Screen::Home;
        for c in crate::tests::CODE.bytes() {
            assert!(sh.screen() != Screen::Tests);
            press(&mut sh, match c {
                b'*' => key::STAR,
                b'#' => key::POUND,
                d => key::DIGIT0 + (d - b'0') as u16,
            });
        }
        assert!(sh.screen() == Screen::Tests && sh.dialled().is_empty());
    }
}
