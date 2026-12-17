//! Kernel/core. Single core, cooperative, no heap: one fixed app arena, one foreground app.
#![no_std]

mod loader;
mod shims;

pub use loader::LoadError;

use sc_abi::{key, Event, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};
use sc_hal::{Display, Keypad, Platform, Storage};

/// Longest intent URI (bytes, excluding the NUL).
pub const MAX_URI: usize = 256;

/// Keypad scan period while waiting for events.
const POLL_MS: u32 = 4;

/// A widget toolkit the firmware offers to apps through `SysApi::ui`.
#[derive(Clone, Copy)]
pub struct UiProvider {
    pub api: &'static sc_abi::UiApi,
    /// True while the running app owns a toolkit screen.
    pub active: fn() -> bool,
    /// Advance animations and draw pending changes into the display.
    pub pump: fn(&mut dyn Display, u32),
    /// Delete the app's screen and restore the OS one. Must be harmless if the app never opened one.
    pub end: fn(),
}

pub struct System<D, K, S, P> {
    pub ui: Option<UiProvider>,
    pub display: D,
    pub keypad: K,
    pub storage: S,
    pub platform: P,
    arena: &'static mut [u32],
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// `arena` is the RAM region app images are loaded into (word aligned by type).
    pub fn new(display: D, keypad: K, storage: S, platform: P, arena: &'static mut [u32]) -> Self {
        Self { ui: None, display, keypad, storage, platform, arena }
    }

    pub fn arena_bytes(&self) -> usize {
        self.arena.len() * 4
    }

    pub fn log(&mut self, msg: &str) {
        self.platform.log(msg);
    }

    /// Wait for the next input event. `timeout_ms`: 0 = poll, `u32::MAX` = forever.
    /// The End key is reported as `EV_QUIT` (key-down only).
    pub fn next_event(&mut self, timeout_ms: u32) -> Option<Event> {
        self.display.flush(); // present whatever the app drew before we block on input
        let start = self.platform.millis();
        loop {
            if let Some(ui) = self.ui.filter(|u| (u.active)()) {
                (ui.pump)(&mut self.display, self.platform.millis());
                self.display.flush();
            }
            if let Some(k) = self.keypad.poll() {
                return Some(if k.pressed && k.key == key::END {
                    Event { kind: EV_QUIT, key: k.key, arg: 0 }
                } else {
                    Event { kind: if k.pressed { EV_KEY_DOWN } else { EV_KEY_UP }, key: k.key, arg: 0 }
                });
            }
            if timeout_ms == 0 {
                return None;
            }
            let wait = if timeout_ms == u32::MAX {
                POLL_MS
            } else {
                let elapsed = self.platform.millis().wrapping_sub(start);
                if elapsed >= timeout_ms {
                    return None;
                }
                (timeout_ms - elapsed).min(POLL_MS)
            };
            self.platform.idle(wait);
        }
    }
}
