//! MIDI files, played by the synthesizer extension of the system.
use crate::{decode::{Info, FRAME_MAX}, src::Src};
use sc_sdk::{synth::{Synth, MEMORY, MISSING, MUSIC}, Sys};

/// The largest file; most have less than 100 KB.
pub const FILE_MAX: usize = 192 * 1024;
const RATE: u32 = 22_050;
/// Between two looks at the keys.
const PART: usize = 1024;

static mut FILE: [u8; FILE_MAX] = [0; FILE_MAX];

pub struct Notes<'a> {
    synth: Synth<'a>,
    pub info: Info,
    at: u32,
}

impl<'a> Notes<'a> {
    /// Only one at a time: they share the memory for the file.
    pub fn open(sys: Sys<'a>, s: &mut impl Src) -> Result<Self, &'static str> {
        let size = s.size() as usize;
        if size > FILE_MAX {
            return Err("The file is too large");
        }
        let mut synth = Synth::open(sys, RATE).map_err(|e| match e {
            MISSING => "Get the synthesizer in Caviar",
            MEMORY => "Out of memory",
            _ => "The synthesizer is damaged",
        })?;
        // SAFETY: single-threaded; the last player is gone, so nothing reads the file before it.
        let file: &'static mut [u8] = unsafe { &mut (&mut *core::ptr::addr_of_mut!(FILE))[..size] };
        if !s.exact(0, file) {
            return Err("Card error");
        }
        // some are wrapped like a WAV file
        let from = if file.starts_with(b"RIFF") { file.windows(4).take(64).position(|w| w == b"MThd").unwrap_or(0) } else { 0 };
        let duration_ms = synth.music(&file[from..], false).map_err(|_| "Not a MIDI file")?;
        Ok(Notes { synth, info: Info { rate: RATE, duration_ms }, at: 0 })
    }

    pub fn position_ms(&self) -> u32 {
        self.at
    }

    /// Like `Decoder::read`.
    pub fn read(&mut self, out: &mut [i16; FRAME_MAX]) -> Option<usize> {
        self.at = self.synth.position(MUSIC)?;
        self.synth.render(&mut out[..PART]);
        Some(PART)
    }

    pub fn seek(&mut self, ms: u32) {
        let ms = ms.min(self.info.duration_ms.saturating_sub(500));
        if self.synth.seek(MUSIC, ms) {
            self.at = ms;
        }
    }
}
