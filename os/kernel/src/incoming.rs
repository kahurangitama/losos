//! The window that asks whether to take an offered file, over whatever is on the screen: the shell or any app.
//! What runs stands still in `next_event` until the file has arrived, or is not wanted, and the user has seen how it ended.
use crate::bluetooth::{Event, Stage, Wish};
use crate::{System, POLL_MS};
use sc_abi::key;
use sc_hal::dsp::CallState;
use sc_hal::{Display, Keypad, Platform, Storage};

/// Without an answer for this long the file is declined; a result nobody looks at goes away as well.
const ANSWER_MS: u32 = 30_000;
/// Keys pressed right after something new appeared were meant for what was there before.
const GUARD_MS: u32 = 500;
/// Drawing the progress takes time from the transfer.
const PROGRESS_MS: u32 = 250;
/// A film is over when no frame of it was asked for in this time; how a call ended stays in view as long.
const BUSY_MS: u32 = 3000;

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// There is a file to ask about, and nothing that must not be interrupted: a recording, a phone call.
    pub(crate) fn incoming_due(&mut self) -> bool {
        if self.bt().incoming.is_none() || self.ui.is_none() || self.mic {
            return false;
        }
        let now = self.platform.millis();
        if !matches!(self.platform.gsm_net().call.state, CallState::None | CallState::Over) {
            self.busy_at = Some(now);
        }
        !self.busy_at.is_some_and(|at| now.wrapping_sub(at) < BUSY_MS)
    }

    pub(crate) fn incoming_window(&mut self) {
        let Some(ui) = self.ui else { return };
        let app = self.app_runs();
        let (mut shown, mut drawn, mut since) = (None, 0, 0);
        while let Some(file) = self.bt().incoming {
            self.platform.watchdog_feed();
            let now = self.platform.millis();
            let on_the_way = matches!(file.stage, Stage::Moving(n) if n > 0);
            if shown != Some(file) && !(on_the_way && now.wrapping_sub(drawn) < PROGRESS_MS) {
                if !on_the_way {
                    since = now;
                    self.wake_screen();
                }
                (shown, drawn) = (Some(file), now);
                (ui.incoming)(&mut self.display, now, app, Some(&file));
            }
            (ui.pump)(&mut self.display, now);
            self.display.flush();
            self.backlight.tick(now);
            if self.call_waits(now) {
                break; // it is shown again after the call
            }
            let pressed = self.key_change(now).filter(|k| k.pressed).map(|k| k.key);
            let open = now.wrapping_sub(since);
            let answer = match (file.stage, pressed.filter(|_| open >= GUARD_MS)) {
                (Stage::Asked, Some(key::OK | key::SOFT_L)) => Some(true),
                (_, Some(key::SOFT_R | key::END)) => Some(false),
                (Stage::Received | Stage::NotReceived(_), Some(key::OK | key::SOFT_L)) => Some(false),
                (Stage::Moving(_), _) => None,
                _ => (open >= ANSWER_MS).then_some(false),
            };
            if let Some(yes) = answer {
                // what runs did not see the key go down
                self.backlight.swallowed = pressed.unwrap_or(0);
                let _ = self.bt_ask(Wish::Answer(yes));
            }
            if let Some(event) = self.bt.advance(&mut self.platform, &mut self.storage) {
                self.bt.keep(event);
            }
            self.platform.idle(POLL_MS);
        }
        (ui.incoming)(&mut self.display, self.platform.millis(), app, None);
        self.display.flush();
        self.touch();
        self.bt.keep(Event::Changed);
    }
}
