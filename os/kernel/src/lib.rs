//! Kernel/core. Single core, cooperative, no heap: one fixed app arena, one foreground app.
#![no_std]

pub mod input;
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

/// Turns the backlight off when no key has been touched for a while, in the OS and in apps alike. The key that
/// wakes the screen up is not passed on. Inactive until `set_backlight` is provided.
struct Backlight {
    set: Option<fn(u32)>,
    percent: u32,
    /// 0 = never
    timeout_ms: u32,
    last_key_ms: u32,
    off: bool,
    held: [u16; 4],
    /// the key that woke the screen, until it is released
    swallowed: u16,
}

impl Backlight {
    /// Record a key transition. Returns false if it must not be delivered.
    fn key(&mut self, key: u16, pressed: bool, now: u32) -> bool {
        self.last_key_ms = now;
        let (from, to) = if pressed { (0, key) } else { (key, 0) };
        if let Some(slot) = self.held.iter_mut().find(|k| **k == from) {
            *slot = to;
        }
        if pressed {
            if let Some(set) = self.set.filter(|_| self.off) {
                set(self.percent);
                self.off = false;
                self.swallowed = key;
                return false;
            }
        } else if key == self.swallowed {
            self.swallowed = 0;
            return false;
        }
        true
    }

    fn tick(&mut self, now: u32) {
        let Some(set) = self.set else { return };
        if self.held != [0; 4] {
            self.last_key_ms = now; // a key held down is activity
        } else if !self.off && self.timeout_ms != 0 && now.wrapping_sub(self.last_key_ms) >= self.timeout_ms {
            set(0);
            self.off = true;
        }
    }
}

pub(crate) const BT_PATH_MAX: usize = 512;

pub struct System<D, K, S, P> {
    pub ui: Option<UiProvider>,
    backlight: Backlight,
    /// System volume, applied on top of whatever volume the running app asks for.
    volume: u8,
    app_volume: u8,
    /// `perm::*` bits the shell lets the next app use (it asks the user); cleared when the app ends.
    grants: u32,
    /// What the running app may use: what it asked for in its metadata and was granted.
    pub(crate) app_perms: u32,
    /// The file the running app sends over Bluetooth; length 0 = none.
    pub(crate) bt_path: [u8; BT_PATH_MAX],
    pub(crate) bt_len: usize,
    pub display: D,
    pub keypad: K,
    pub storage: S,
    pub platform: P,
    arena: &'static mut [u32],
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// `arena` is the RAM region app images are loaded into (word aligned by type).
    pub fn new(display: D, keypad: K, storage: S, platform: P, arena: &'static mut [u32]) -> Self {
        let backlight = Backlight { set: None, percent: 100, timeout_ms: 0, last_key_ms: 0, off: false, held: [0; 4], swallowed: 0 };
        Self { ui: None, backlight, volume: 255, app_volume: 255, grants: 0, app_perms: 0, bt_path: [0; BT_PATH_MAX], bt_len: 0, display, keypad, storage, platform, arena }
    }

    /// Allow the next app launched to use these `perm::*` bits, if it asks for them. Only for one launch.
    pub fn grant_next_app(&mut self, perms: u32) {
        self.grants = perms;
    }

    /// Put the backlight under the OS's control: `set` takes a level in percent.
    pub fn set_backlight_policy(&mut self, set: fn(u32), percent: u32, timeout_ms: u32) {
        let b = &mut self.backlight;
        if b.set.is_none() {
            b.last_key_ms = self.platform.millis();
        }
        if !b.off && b.percent != percent {
            set(percent);
        }
        (b.set, b.percent, b.timeout_ms) = (Some(set), percent, timeout_ms);
    }

    /// Restart the idle timers, e.g. after a long operation the user was waiting for.
    pub fn touch(&mut self) {
        self.backlight.last_key_ms = self.platform.millis();
    }

    /// Turn the backlight on if it timed out (an alarm, say) and restart the idle timers.
    pub fn wake_screen(&mut self) {
        let b = &mut self.backlight;
        b.last_key_ms = self.platform.millis();
        if let Some(set) = b.set.filter(|_| b.off) {
            set(b.percent);
            b.off = false;
        }
    }

    /// Time since a key was last pressed or released.
    pub fn idle_ms(&self) -> u32 {
        self.platform.millis().wrapping_sub(self.backlight.last_key_ms)
    }

    /// Set the system volume (255 = no attenuation).
    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume;
        self.apply_volume();
    }

    fn apply_volume(&mut self) {
        self.platform.audio_set_volume((self.app_volume as u32 * self.volume as u32 / 255) as u8);
    }

    pub fn arena_bytes(&self) -> usize {
        self.arena.len() * 4
    }

    /// Storage, plus the app arena as scratch memory for the OS. No app may be running; launching one overwrites it.
    pub fn storage_and_scratch(&mut self) -> (&mut S, &mut [u32]) {
        (&mut self.storage, &mut *self.arena)
    }

    /// Read the next part of the file being sent over Bluetooth, if there is room for one.
    pub fn bt_send_feed(&mut self, path: &str) {
        let Some((at, buf)) = self.platform.bt_send_want() else { return };
        let mut n = 0;
        while n < buf.len() {
            match self.storage.read(path, at + n as u32, &mut buf[n..]) {
                Ok(0) | Err(_) => break,
                Ok(r) => n += r,
            }
        }
        let ok = n == buf.len();
        self.platform.bt_send_loaded(ok);
    }

    /// Keep the app's transfer going: the shell does not run while an app does.
    fn bt_app_step(&mut self) {
        if self.bt_len == 0 {
            return;
        }
        self.platform.bt_pair_poll();
        let path = self.bt_path;
        self.bt_send_feed(core::str::from_utf8(&path[..self.bt_len]).unwrap_or(""));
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
            self.platform.watchdog_feed();
            self.bt_app_step();
            if let Some(ui) = self.ui.filter(|u| (u.active)()) {
                (ui.pump)(&mut self.display, self.platform.millis());
                self.display.flush();
            }
            self.backlight.tick(self.platform.millis());
            let now = self.platform.millis();
            if let Some(k) = self.display.debug_poll().or_else(|| self.keypad.poll()).filter(|k| self.backlight.key(k.key, k.pressed, now)) {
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

#[cfg(test)]
mod tests {
    use super::Backlight;

    fn lit(_: u32) {}

    fn backlight() -> Backlight {
        Backlight { set: Some(lit), percent: 100, timeout_ms: 1000, last_key_ms: 0, off: false, held: [0; 4], swallowed: 0 }
    }

    #[test]
    fn goes_off_after_the_timeout_and_swallows_the_waking_key() {
        let mut b = backlight();
        b.tick(999);
        assert!(!b.off);
        b.tick(1000);
        assert!(b.off);
        assert!(!b.key(5, true, 1500));
        assert!(!b.off);
        assert!(!b.key(5, false, 1600));
        assert!(b.key(5, true, 1700));
        assert!(b.key(5, false, 1800));
    }

    #[test]
    fn a_held_key_keeps_it_on() {
        let mut b = backlight();
        assert!(b.key(1, true, 0));
        b.tick(5000);
        assert!(!b.off);
        assert!(b.key(1, false, 5100));
        b.tick(6099);
        assert!(!b.off);
        b.tick(6100);
        assert!(b.off);
    }

    #[test]
    fn zero_means_never() {
        let mut b = backlight();
        b.timeout_ms = 0;
        b.tick(u32::MAX / 2);
        assert!(!b.off);
    }
}
