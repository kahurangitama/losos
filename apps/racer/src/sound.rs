//! What the race sounds like, made by the synthesizer extension (`sc_sdk::synth`): music in the menus and under the race,
//! effects from short scores (`music/*.txt`, made into MIDI files by `build.rs`), and the engine as a held note on a
//! channel of its own whose pitch follows the revs. Without the extension the game is silent and plays the same.
use crate::game::{ev, Sfx};
use sc_sdk::synth::{Synth, MUSIC};
use sc_sdk::Sys;

macro_rules! score {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".mid"))
    };
}

/// The samples of the synthesizer have this rate.
const RATE: u32 = 16_000;
/// Channels of the live notes (the scores use 0.. and 9 for drums).
const ENGINE: u8 = 12;
const BOOST: u8 = 13;
const DRUMS: u8 = 9;
/// General MIDI programs: a sawtooth lead for the engine, a square lead an octave up under nitro.
const ENGINE_PROGRAM: u8 = 81;
const BOOST_PROGRAM: u8 = 80;
const ENGINE_KEY: u8 = 33; // A1
/// Bend range of the engine channel: an octave each way.
const RANGE: u8 = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tune {
    None,
    Menu,
    Race,
}

/// 0 music and effects, 1 effects only, 2 silent.
pub const MODES: [&str; 3] = ["MUSIC + EFFECTS", "EFFECTS ONLY", "OFF"];

pub struct Sound<'a> {
    synth: Option<Synth<'a>>,
    mode: u8,
    tune: Tune,
    engine_on: bool,
    boost_on: bool,
    bend: u16,
    level: u8,
    /// Next tyre squeal and gravel crunch hits, ms.
    skid_ms: i32,
    rough_ms: i32,
}

impl<'a> Sound<'a> {
    pub fn open(sys: Sys<'a>, mode: u8) -> Sound<'a> {
        let synth = if mode < 2 { Synth::open(sys, RATE).ok() } else { None };
        Sound { synth, mode, tune: Tune::None, engine_on: false, boost_on: false, bend: 8192, level: 0, skid_ms: 0, rough_ms: 0 }
    }

    /// Change what is heard; turning it on again opens the synthesizer.
    pub fn set_mode(&mut self, sys: Sys<'a>, mode: u8) {
        if mode == self.mode {
            return;
        }
        self.mode = mode;
        self.engine(false);
        if mode >= 2 {
            self.synth = None;
            self.tune = Tune::None;
            return;
        }
        if self.synth.is_none() {
            self.synth = Synth::open(sys, RATE).ok();
        }
        let t = core::mem::replace(&mut self.tune, Tune::None);
        self.play_tune(t);
    }

    fn play_tune(&mut self, t: Tune) {
        if self.tune == t {
            return;
        }
        self.tune = t;
        let Some(s) = self.synth.as_mut() else { return };
        if self.mode != 0 || t == Tune::None {
            s.stop(MUSIC);
            return;
        }
        let file: &'static [u8] = if t == Tune::Menu { score!("menu") } else { score!("race") };
        let _ = s.music(file, true);
        s.volume(MUSIC, if t == Tune::Menu { 80 } else { 38 });
    }

    pub fn menu(&mut self) {
        self.engine(false);
        self.play_tune(Tune::Menu);
    }

    pub fn race(&mut self) {
        self.play_tune(Tune::Race);
        self.engine(true);
    }

    /// The engine note on or off.
    fn engine(&mut self, on: bool) {
        if on == self.engine_on {
            return;
        }
        self.engine_on = on;
        let Some(s) = self.synth.as_mut() else { return };
        if on {
            for (ch, prog) in [(ENGINE, ENGINE_PROGRAM), (BOOST, BOOST_PROGRAM)] {
                s.send([0xC0 | ch, prog, 0]);
                // pitch bend range: registered parameter 0
                s.send([0xB0 | ch, 101, 0]);
                s.send([0xB0 | ch, 100, 0]);
                s.send([0xB0 | ch, 6, RANGE]);
                s.send([0xB0 | ch, 38, 0]);
            }
            s.send([0xB0 | ENGINE, 7, 70]);
            s.send([0x90 | ENGINE, ENGINE_KEY, 96]);
            self.bend = 8192;
            self.level = 70;
        } else {
            s.send([0x80 | ENGINE, ENGINE_KEY, 0]);
            if self.boost_on {
                s.send([0x80 | BOOST, ENGINE_KEY + 12, 0]);
                self.boost_on = false;
            }
        }
    }

    pub fn effect(&mut self, file: &'static [u8]) {
        if let Some(s) = self.synth.as_mut() {
            let _ = s.effect(file);
        }
    }

    pub fn click(&mut self) {
        self.effect(score!("click"));
    }

    pub fn select(&mut self) {
        self.effect(score!("select"));
    }

    /// A frame of the race: one-off sounds, the engine's pitch and loudness, tyres and gravel.
    pub fn frame(&mut self, x: &Sfx, dt: i32) {
        if self.synth.is_none() {
            return;
        }
        // the weightiest one-off sound of the frame
        let e = x.events;
        let file: Option<&'static [u8]> = if e & ev::WIN != 0 {
            Some(score!("win"))
        } else if e & ev::LOSE != 0 {
            Some(score!("lose"))
        } else if e & ev::RECORD != 0 {
            Some(score!("record"))
        } else if e & ev::OUT != 0 {
            Some(score!("out"))
        } else if e & ev::LAP != 0 {
            Some(score!("lap"))
        } else if e & ev::CHECKPOINT != 0 {
            Some(score!("check"))
        } else if e & ev::GO != 0 {
            Some(score!("go"))
        } else if e & ev::BEEP != 0 {
            Some(score!("beep"))
        } else if e & ev::HIT != 0 {
            Some(score!("hit"))
        } else if e & ev::BOOST != 0 {
            Some(score!("boost"))
        } else {
            None
        };
        if let Some(f) = file {
            self.effect(f);
        }
        if e & ev::FINISH != 0 {
            self.play_tune(Tune::None);
        }
        let Some(s) = self.synth.as_mut() else { return };
        if self.engine_on {
            // revs 0..1000 over two octaves around A1, louder with the throttle
            let bend = (8192 + (x.rpm - 500) * 8191 / 500).clamp(0, 16383) as u16;
            if bend.abs_diff(self.bend) > 40 {
                s.send([0xE0 | ENGINE, (bend & 127) as u8, (bend >> 7) as u8]);
                self.bend = bend;
            }
            let level = if x.throttle { 92 } else { 62 };
            if level != self.level {
                s.send([0xB0 | ENGINE, 7, level]);
                self.level = level;
            }
            if x.boost != self.boost_on {
                self.boost_on = x.boost;
                if x.boost {
                    s.send([0xE0 | BOOST, (bend & 127) as u8, (bend >> 7) as u8]);
                    s.send([0x90 | BOOST, ENGINE_KEY + 12, 70]);
                } else {
                    s.send([0x80 | BOOST, ENGINE_KEY + 12, 0]);
                }
            } else if self.boost_on {
                s.send([0xE0 | BOOST, (bend & 127) as u8, (bend >> 7) as u8]);
            }
        }
        // tyres squeal as a quick run of cabasa hits, gravel as maracas
        self.skid_ms -= dt;
        self.rough_ms -= dt;
        if x.skid > 90 && self.skid_ms <= 0 {
            s.send([0x90 | DRUMS, 69, (40 + x.skid / 3).min(120) as u8]);
            self.skid_ms = 60;
        }
        if x.offroad && self.rough_ms <= 0 {
            s.send([0x90 | DRUMS, 70, 70]);
            self.rough_ms = 90;
        }
    }

    /// Keep the output fed; every frame, and during long work.
    pub fn pump(&mut self) {
        if let Some(s) = self.synth.as_mut() {
            s.pump();
        }
    }

    /// Silence the race (pause, results): music stays as it is.
    pub fn hush(&mut self) {
        self.engine(false);
    }
}
