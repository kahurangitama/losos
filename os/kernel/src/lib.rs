//! Kernel/core. Single core, cooperative, no heap: one fixed app arena, one foreground app.
#![cfg_attr(not(test), no_std)]

pub mod bluetooth;
mod incoming;
pub mod input;
mod install;
mod loader;
mod charger;
pub mod ext;
mod powerbank;
mod synth;
pub use synth::TONE_MAX;
pub use charger::Power;
mod shims;

pub use loader::{LoadError, Package};

use sc_abi::{key, Event, EV_KEY_DOWN, EV_KEY_UP, EV_MEDIA, EV_QUIT, RADIO_VOLUME_MAX, VOLUME_MAX};
use sc_hal::mixer::{self, Leveler};
use sc_hal::{Display, Keypad, Platform, Rows, Storage};
use sc_image::Planar;

/// Longest intent URI (bytes, excluding the NUL).
pub const MAX_URI: usize = 256;

/// Keypad scan period while waiting for events.
const POLL_MS: u32 = 4;
/// Between two looks whether somebody calls while an app runs.
const CALL_MS: u32 = 500;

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
    /// Show an offered file over everything, or with `None` put back what was there. The flag: an app runs, and
    /// may have drawn into the display by itself.
    pub incoming: fn(&mut dyn Display, u32, bool, Option<&bluetooth::Incoming>),
}

const _: () = assert!(VOLUME_MAX == mixer::STEPS);

/// What the receiver gets when the app asks for `app` of `RADIO_VOLUME_MAX`. Only silence is silent.
fn radio_level(app: u8, volume: u8) -> u8 {
    let max = RADIO_VOLUME_MAX as u32;
    let level = (app.min(RADIO_VOLUME_MAX) as u32 * volume as u32 + max / 2) / max;
    level.max((app != 0 && volume != 0) as u32) as u8
}

/// How long the screen takes to fade out, and the level in percent it fades to before the light goes off.
const FADE_MS: u32 = 3000;
const FADE_END: u32 = 7;

/// Fades the backlight out and turns it off when no key has been touched for a while, in the OS and in apps alike. A key
/// during the fade brings the light back and is passed on; the key that wakes a dark screen up is not. Inactive until `set_backlight` is provided.
struct Backlight {
    set: Option<fn(u32)>,
    percent: u32,
    /// 0 = never
    timeout_ms: u32,
    last_key_ms: u32,
    /// the level last set, in percent
    level: u32,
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
                (self.off, self.level) = (false, self.percent);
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
        }
        if self.off {
            return;
        }
        let idle = now.wrapping_sub(self.last_key_ms);
        let level = if self.timeout_ms == 0 || idle < self.timeout_ms {
            self.percent
        } else {
            // squared: the eye sees the steps between low levels best, so they get more of the time
            match FADE_MS.saturating_sub(idle - self.timeout_ms) {
                0 => 0,
                left => (self.percent * (left * left / FADE_MS) / FADE_MS).max(FADE_END.min(self.percent)),
            }
        };
        if level != self.level {
            set(level);
            (self.off, self.level) = (level == 0, level);
        }
    }
}

/// A film frame of `jw` x `jh` as big as fits in `out`, `w` x `h` pixels of the screen.
fn film_target(jw: usize, jh: usize, w: usize, h: usize, sideways: bool, out: &mut [u16]) -> Option<Planar<'_>> {
    match sideways {
        true => Planar::new(jw, jh, sc_image::Mode::Whole, h, w, out).map(Planar::turned),
        false => Planar::new(jw, jh, sc_image::Mode::Whole, w, h, out),
    }
}

/// Decode the JPEG at `part` (offset, size) of a file in hardware into what `target` makes for its size.
fn decode_part<'a, S: Storage, P: Platform>(platform: &mut P, storage: &mut S, path: &str, (from, size): (u32, u32), work: &mut [u8], target: impl FnOnce(usize, usize) -> Option<Planar<'a>>) -> bool {
    let mut read = |at: u32, buf: &mut [u8]| {
        let n = buf.len().min(size.saturating_sub(at) as usize);
        storage.read(path, from.saturating_add(at), &mut buf[..n]).unwrap_or(0)
    };
    let Some(job) = sc_hal::jpeg::parse_file(&mut read, work) else { return false };
    let Some(mut picture) = target(job.width as usize, job.height as usize) else { return false };
    let mut at = job.scan as u32;
    let mut source = |buf: &mut [u8]| {
        let n = read(at, buf);
        at += n as u32;
        n
    };
    platform.jpeg_decode(&job, picture.shrink, work, &mut source, &mut |s| picture.rows(s.y, s.stride, s.luma, s.chroma, s.chroma_halved)).is_ok()
}

pub(crate) const BT_PATH_MAX: usize = 512;

pub struct System<D, K, S, P> {
    pub ui: Option<UiProvider>,
    backlight: Backlight,
    /// The mixer: the level of all programs, 0..=`VOLUME_MAX`, on top of whatever volume the running one asks for ...
    volume: u8,
    /// ... and that of the phone's calls and messages, which counts while `ringing`.
    ring_volume: u8,
    ringing: bool,
    /// All programs sound alike loud.
    leveler: Leveler,
    /// False: samples go out as they come, for tests that read them.
    pub leveling: bool,
    audio_rate: u32,
    app_volume: u8,
    /// What the running app asked for with `radio_volume`.
    app_radio: u8,
    /// `perm::*` bits the shell lets the next app use (it asks the user); cleared when the app ends.
    grants: u32,
    /// What the running app may use: what it asked for in its metadata and was granted.
    pub(crate) app_perms: u32,
    /// Its id, zero padded.
    pub(crate) app_id: [u8; sc_abi::STR_MAX],
    /// The key for the secrets of apps, once there was one. The shell keeps it with the settings.
    pub vault: Option<[u8; 32]>,
    /// Code of the language the user chose, for the apps.
    pub language: [u8; 4],
    /// What the running app was told to speak.
    pub(crate) app_language: [u8; 4],
    pub(crate) bt: bluetooth::Session,
    pub display: D,
    pub keypad: K,
    pub storage: S,
    pub platform: P,
    arena: &'static mut [u32],
    /// Where the memory of the running app and its synthesizer ends in `arena`, in words; the whole length when none runs.
    pub(crate) app_end: usize,
    /// When an app was last told to make way for a phone call, or that was looked at.
    call_at: u32,
    /// The screen shows the second frame at the end of `arena`, not the display's own.
    second: bool,
    /// The running app has the microphone open.
    pub(crate) mic: bool,
    /// When a film or a phone call was last seen going on: an offered file waits a little longer.
    pub(crate) busy_at: Option<u32>,
    power_bank: powerbank::PowerBank,
    charger: charger::Charger,
    /// When the battery was last read for it.
    charger_at: u32,
    engine: ext::Engine,
    /// The synthesizer the running app opened.
    pub(crate) synth: Option<synth::Synth>,
    /// `take_installed`
    pub(crate) packages_changed: bool,
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// `arena` is the RAM region app images are loaded into (word aligned by type).
    pub fn new(display: D, keypad: K, storage: S, platform: P, arena: &'static mut [u32]) -> Self {
        let backlight = Backlight { set: None, percent: 100, timeout_ms: 0, last_key_ms: 0, level: 100, off: false, held: [0; 4], swallowed: 0 };
        let app_end = arena.len();
        Self { app_end, call_at: 0, second: false, mic: false, busy_at: None, power_bank: Default::default(), charger: charger::Charger::new(), charger_at: 0, engine: ext::Engine::NONE, synth: None, packages_changed: false, ui: None, backlight, volume: VOLUME_MAX, ring_volume: VOLUME_MAX, ringing: false, leveler: Leveler::new(), leveling: true, audio_rate: 0, app_volume: 255, app_radio: 0, grants: 0, app_perms: 0, app_id: [0; sc_abi::STR_MAX], vault: None, language: *b"en\0\0", app_language: *b"en\0\0", bt: bluetooth::Session::new(), display, keypad, storage, platform, arena }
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
            b.level = percent;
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
            (b.off, b.level) = (false, b.percent);
        }
    }

    /// False after the backlight timed out.
    pub fn screen_lit(&self) -> bool {
        !self.backlight.off
    }

    /// Time since a key was last pressed or released.
    pub fn idle_ms(&self) -> u32 {
        self.platform.millis().wrapping_sub(self.backlight.last_key_ms)
    }

    /// Set the system volume, 0..=`VOLUME_MAX`.
    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume.min(VOLUME_MAX);
        self.apply_volume();
        if self.app_radio != 0 {
            self.apply_radio_volume();
        }
    }

    /// An app may have changed it.
    pub fn volume(&self) -> u8 {
        self.volume
    }

    fn apply_radio_volume(&mut self) -> bool {
        self.platform.radio_volume(radio_level(self.app_radio, self.volume))
    }

    fn apply_volume(&mut self) {
        let gain = if self.ringing { mixer::gain(self.ring_volume) } else { (self.app_volume as u32 * mixer::gain(self.volume) as u32 / 255) as u8 };
        self.platform.audio_set_volume(gain);
    }

    pub fn set_ring_volume(&mut self, volume: u8) {
        self.ring_volume = volume.min(VOLUME_MAX);
        self.apply_volume();
    }

    pub fn ring_volume(&self) -> u8 {
        self.ring_volume
    }

    /// Open the output for the sound of a call or a message (`ringing`, with its own level) or of a program.
    pub fn sound_open(&mut self, rate_hz: u32, ringing: bool) -> bool {
        if !self.platform.audio_open(rate_hz) {
            return false;
        }
        (self.ringing, self.audio_rate, self.leveler) = (ringing, rate_hz, Leveler::new());
        self.apply_volume();
        true
    }

    /// Queue samples, brought to the common loudness. Returns how many were taken.
    pub fn sound_write(&mut self, pcm: &[i16]) -> usize {
        // only what fits: the leveler must not hear anything twice
        if !self.leveling {
            return self.platform.audio_write(pcm);
        }
        let n = pcm.len().min(self.platform.audio_space());
        let mut done = 0;
        let mut out = [0; 4 * mixer::BLOCK];
        for part in pcm[..n].chunks(out.len()) {
            for (to, from) in out.chunks_mut(mixer::BLOCK).zip(part.chunks(mixer::BLOCK)) {
                self.leveler.run(from, self.audio_rate, to);
            }
            let took = self.platform.audio_write(&out[..part.len()]);
            done += took;
            if took < part.len() {
                break;
            }
        }
        done
    }

    pub fn sound_close(&mut self) {
        self.platform.audio_close();
        self.ringing = false;
    }

    pub fn arena_bytes(&self) -> usize {
        self.arena.len() * 4
    }

    /// Decode the JPEG at `path` in hardware, like `sc_image::decode_to`. `work`: 64 KiB. False if that is not possible: the
    /// software decoder may still manage.
    pub fn picture_load(&mut self, path: &str, mode: sc_image::Mode, w: usize, h: usize, out: &mut [u16], work: &mut [u8]) -> bool {
        decode_part(&mut self.platform, &mut self.storage, path, (0, u32::MAX), work, |jw, jh| Planar::new(jw, jh, mode, w, h, out))
    }

    /// Show the JPEG that is `size` bytes at `offset` of a file in rows `y..y + h`: `SysApi::film_frame`.
    pub fn film_frame(&mut self, path: &str, part: (u32, u32), (y, h): (u16, u16), sideways: bool, work: &mut [u8]) -> bool {
        let (w, rows) = (self.display.width(), h as usize);
        let whole = y == 0 && h == self.display.height();
        if let Some(to) = self.other_frame().filter(|_| whole) {
            // drawn while the frame before is still on its way to the panel
            // SAFETY: `other_frame` gives `w * h` pixels that are not on the screen.
            let out = unsafe { core::slice::from_raw_parts_mut(to, w as usize * rows) };
            let ok = decode_part(&mut self.platform, &mut self.storage, path, part, work, |jw, jh| film_target(jw, jh, w as usize, rows, sideways, out));
            if ok {
                // SAFETY: a whole frame, valid until `own_frame` at the end of the app.
                unsafe { self.display.present(to, &Rows::ALL) };
                self.second = !self.second;
            }
            self.backlight.last_key_ms = self.platform.millis();
            return ok;
        }
        let display = &mut self.display;
        // asked for only when the headers are read: it waits until the frame before is on the panel
        let ok = decode_part(&mut self.platform, &mut self.storage, path, part, work, |jw, jh| {
            let (to, stride) = display.direct(0, y, w, h).filter(|d| d.1 == w as usize)?;
            // SAFETY: `direct` hands out `h` whole rows, and nothing else draws before `direct_end`.
            let out = unsafe { core::slice::from_raw_parts_mut(to, stride * rows) };
            film_target(jw, jh, stride, rows, sideways, out)
        });
        self.display.direct_end(0, y, w, h);
        self.backlight.last_key_ms = self.platform.millis();
        ok
    }

    /// The frame that is not on the screen: the display's own, or one behind the app's memory. None = no room or no such display.
    fn other_frame(&mut self) -> Option<*mut u16> {
        let own = self.display.framebuffer()?;
        if self.second {
            return Some(own);
        }
        let words = (self.display.width() as usize * self.display.height() as usize).div_ceil(2);
        // 8 words = a cache line
        let at = self.arena.len().checked_sub(words)? & !7;
        (at >= self.app_end).then(|| self.arena[at..].as_mut_ptr() as *mut u16)
    }

    /// Back to the display's own frame, with what is on the screen now: the memory of the second one is about to be used again.
    pub(crate) fn own_frame(&mut self) {
        if !core::mem::take(&mut self.second) {
            return;
        }
        let (w, h) = (self.display.width(), self.display.height());
        let (Some(own), Some((now, _))) = (self.display.framebuffer(), self.display.direct(0, 0, w, h)) else { return };
        // SAFETY: two different frames of `w * h` pixels; `direct` waited until none is being sent.
        unsafe {
            core::ptr::copy_nonoverlapping(now, own, w as usize * h as usize);
            self.display.present(own, &Rows::ALL);
        }
    }

    /// Storage, plus the app arena as scratch memory for the OS. No app may be running; launching one overwrites it.
    pub fn storage_and_scratch(&mut self) -> (&mut S, &mut [u32]) {
        let end = self.scratch_end();
        (&mut self.storage, &mut self.arena[..end])
    }

    /// Bluetooth as it is now.
    pub fn bt(&self) -> &bluetooth::State {
        self.bt.state()
    }

    pub fn bt_ask(&mut self, wish: bluetooth::Wish) -> Result<(), bluetooth::Refusal> {
        self.bt.ask(wish, &mut self.platform, &mut self.storage)
    }

    /// The device paired last, to be kept over a restart: address, link key, length of its name (bit 7: a headset), name.
    pub fn bt_bond(&self) -> Option<bluetooth::Bond> {
        self.bt.bond()
    }

    pub fn set_bt_bond(&mut self, bond: Option<bluetooth::Bond>) {
        self.bt.set_bond(bond);
    }

    /// Call often: pairing and files only move on in here.
    pub fn bt_step(&mut self) -> Option<bluetooth::Event> {
        self.bt.step(&mut self.platform, &mut self.storage)
    }

    pub fn log(&mut self, msg: &str) {
        self.platform.log(msg);
    }

    fn app_runs(&self) -> bool {
        self.app_end < self.arena_bytes() / 4
    }

    /// Somebody calls. Looked at every now and then only.
    fn call_waits(&mut self, now: u32) -> bool {
        if now.wrapping_sub(self.call_at) < CALL_MS {
            return false;
        }
        self.call_at = now;
        self.platform.gsm_net().call.state == sc_hal::dsp::CallState::Incoming
    }

    fn key_change(&mut self, now: u32) -> Option<sc_hal::KeyEvent> {
        self.display.debug_poll().or_else(|| self.keypad.poll()).filter(|k| self.backlight.key(k.key, k.pressed, now))
    }

    /// Wait for the next input event. `timeout_ms`: 0 = poll, `u32::MAX` = forever.
    /// The End key is reported as `EV_QUIT` (key-down only).
    pub fn next_event(&mut self, timeout_ms: u32) -> Option<Event> {
        self.display.flush(); // present whatever the app drew before we block on input
        let start = self.platform.millis();
        loop {
            self.platform.watchdog_feed();
            self.guard_power_bank();
            self.guard_charger();
            // the shell takes its own steps
            if self.app_runs() {
                self.bt.step_under_app(&mut self.platform, &mut self.storage);
            }
            if self.incoming_due() {
                // whoever saw a key go down must see it come up
                if let Some(k) = self.backlight.held.iter_mut().find(|k| **k != 0) {
                    return Some(Event { kind: EV_KEY_UP, key: core::mem::take(k), arg: 0 });
                }
                self.incoming_window();
            }
            if let Some(ui) = self.ui.filter(|u| (u.active)()) {
                (ui.pump)(&mut self.display, self.platform.millis());
                self.display.flush();
            }
            self.backlight.tick(self.platform.millis());
            let now = self.platform.millis();
            if self.app_runs() && self.call_waits(now) {
                // the shell answers it: the app ends as with the End key
                self.wake_screen();
                return Some(Event { kind: EV_QUIT, key: key::END, arg: 0 });
            }
            if let Some(k) = self.key_change(now) {
                return Some(if k.pressed && k.key == key::END {
                    Event { kind: EV_QUIT, key: k.key, arg: 0 }
                } else {
                    Event { kind: if k.pressed { EV_KEY_DOWN } else { EV_KEY_UP }, key: k.key, arg: 0 }
                });
            }
            // taken in the shell too, or an old press would reach the next app
            if let Some(key) = self.platform.bt_button().filter(|_| self.app_runs()) {
                return Some(Event { kind: EV_MEDIA, key, arg: 0 });
            }
            if timeout_ms == 0 {
                return None;
            }
            let poll = if self.backlight.off { self.platform.nap_ms() } else { POLL_MS };
            let wait = if timeout_ms == u32::MAX {
                poll
            } else {
                let elapsed = self.platform.millis().wrapping_sub(start);
                if elapsed >= timeout_ms {
                    return None;
                }
                (timeout_ms - elapsed).min(poll)
            };
            self.platform.idle(wait);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{radio_level, Backlight, FADE_END, FADE_MS};

    #[test]
    fn the_radio_follows_the_system_volume() {
        assert!((0..=16).all(|v| radio_level(10, v) == v));
        assert_eq!((radio_level(0, 16), radio_level(1, 1), radio_level(5, 16)), (0, 1, 8));
    }

    fn lit(_: u32) {}

    fn backlight() -> Backlight {
        Backlight { set: Some(lit), percent: 100, timeout_ms: 1000, last_key_ms: 0, level: 100, off: false, held: [0; 4], swallowed: 0 }
    }

    #[test]
    fn goes_off_after_the_timeout_and_swallows_the_waking_key() {
        let mut b = backlight();
        b.tick(999);
        assert!(!b.off);
        assert_eq!(b.level, 100);
        b.tick(1000 + FADE_MS - 1);
        assert!(!b.off);
        b.tick(1000 + FADE_MS);
        assert!(b.off);
        assert!(!b.key(5, true, 4500));
        assert!(!b.off);
        assert!(!b.key(5, false, 4600));
        assert!(b.key(5, true, 4700));
        assert!(b.key(5, false, 4800));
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
        b.tick(6100 + FADE_MS);
        assert!(b.off);
    }

    #[test]
    fn fades_down_and_a_key_during_the_fade_is_delivered() {
        let mut b = backlight();
        let mut last = 100;
        for t in (1000..1000 + FADE_MS).step_by(4) {
            b.tick(t);
            assert!(b.level <= last && b.level >= FADE_END);
            last = b.level;
        }
        assert_eq!(last, FADE_END);
        assert!(b.key(5, true, 3990));
        assert!(b.key(5, false, 3995));
        b.tick(3999);
        assert_eq!((b.level, b.off), (100, false));
    }

    #[test]
    fn zero_means_never() {
        let mut b = backlight();
        b.timeout_ms = 0;
        b.tick(u32::MAX / 2);
        assert!(!b.off);
    }
}
