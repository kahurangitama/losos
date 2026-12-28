//! Tiny Kingdoms, a turn-based strategy game, on the System API. The game itself is the `tiny-kingdoms` crate in `core`.
//!
//! Keys on the map: arrows or digits = cursor, OK = act, `*` = zoom, `#` = next unit, 0 = end turn, Soft-L = menu,
//! Soft-R = info or cancel, Call = council, End = save and exit. In menus: arrows and OK, or the digit of an entry.
#![cfg_attr(not(test), no_std)]

mod shell;
mod sound;

use sc_sdk::{synth::{Synth, MUSIC}, *};
use sound::{Effect, Tune};
use shell::{App, Os, STRIP};
use tiny_kingdoms::render::Scene;

/// The samples of the synthesizer have this rate.
const RATE: u32 = 16_000;
/// Percent: under the effects.
const MUSIC_VOLUME: u32 = 70;

struct Phone<'a>(Sys<'a>, Option<Synth<'a>>);

impl Os for Phone<'_> {
    fn event(&mut self, timeout_ms: u32) -> Option<Event> {
        self.0.poll_event(timeout_ms)
    }
    fn millis(&self) -> u32 {
        self.0.millis()
    }
    fn blit(&mut self, y: u16, rows: &[u16]) {
        self.0.blit(0, y, shell::W as u16, (rows.len() / shell::W) as u16, rows);
    }
    fn read(&mut self, path: &str, buf: &mut [u8]) -> Option<usize> {
        self.0.read_file(path, 0, buf)
    }
    fn write(&mut self, path: &str, data: &[u8]) -> bool {
        self.0.write_file(path, data)
    }
    fn make_dir(&mut self, path: &str) {
        self.0.make_dir(path); // fails if it exists; the write that follows tells the rest
    }
    fn language(&self) -> [u8; 4] {
        self.0.language()
    }
    fn has_sound(&self) -> bool {
        self.1.is_some()
    }
    fn music(&mut self, tune: Option<Tune>) {
        let Some(s) = &mut self.1 else { return };
        s.volume(MUSIC, MUSIC_VOLUME);
        match tune {
            // without its music the game goes on
            Some(t) => drop(s.music(t.file(), true)),
            None => s.stop(MUSIC),
        }
    }
    fn fade_music(&mut self) {
        if let Some(s) = &mut self.1 {
            s.volume(MUSIC, 0);
        }
    }
    fn effect(&mut self, effect: Effect) {
        if let Some(s) = &mut self.1 {
            let _ = s.effect(effect.file());
        }
    }
    fn pump(&mut self) -> bool {
        let Some(s) = &mut self.1 else { return false };
        if self.0.system_volume(0) == Some(0) {
            s.quiet();
            return false;
        }
        s.pump()
    }
    fn quiet(&mut self) {
        if let Some(s) = &mut self.1 {
            s.quiet();
        }
    }
}

static mut SCENE: Scene = Scene::new();
static mut PIXELS: [u16; STRIP] = [0; STRIP];

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    // SAFETY: the OS passes its table, which outlives the app.
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    // SAFETY: single thread, `app_main` runs once per load: these are the only references.
    let (scene, pixels) = unsafe { (&mut *(&raw mut SCENE), &mut *(&raw mut PIXELS)) };
    App::new(Phone(sys, Synth::open(sys, RATE).ok()), scene, pixels).run();
    0
}
