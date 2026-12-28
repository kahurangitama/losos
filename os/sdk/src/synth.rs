//! Music and effects from MIDI files, made by the synthesizer extension: `SysApi::synth_*` with the output included.
//!
//! ```ignore
//! let mut synth = Synth::open(sys, 16_000).ok();              // Err: no extension; go on without music
//! synth.music(&MUSIC, true);
//! loop { sys.poll_event(40); synth.pump(); ... synth.effect(&CLICK); }
//! ```
use crate::Sys;
use core::mem::{offset_of, size_of};
pub use sc_abi::synth::*;
use sc_abi::SysApi;

/// A write to the output costs the phone the same whether it is short or long.
const CHUNK: usize = 256;
/// Effects are heard after this time at most.
const QUEUE_MS: usize = 150;

impl Sys<'_> {
    /// `SysApi::synth_open` without an output, for apps that mix sounds of their own; else use [`Synth`].
    pub fn synth_open(&self, rate_hz: u32) -> Result<(), i32> {
        if !self.has(offset_of!(SysApi, synth_render) + size_of::<usize>()) {
            return Err(MISSING);
        }
        done((self.0.synth_open)(self.0.ctx, rate_hz)).map(|_| ())
    }
}

fn done(r: i32) -> Result<u32, i32> {
    u32::try_from(r).map_err(|_| r)
}

/// The synthesizer with the output of the phone. Both are closed when it is dropped.
pub struct Synth<'a> {
    sys: Sys<'a>,
    rate: u32,
    /// Samples the output takes when it is empty.
    room: usize,
    playing: bool,
}

impl<'a> Synth<'a> {
    pub fn open(sys: Sys<'a>, rate_hz: u32) -> Result<Self, i32> {
        sys.synth_open(rate_hz)?;
        Ok(Synth { sys, rate: rate_hz, room: 0, playing: false })
    }

    /// Play a MIDI file from its start, over and over with `again`. Returns its length in ms.
    pub fn music(&mut self, file: &'a [u8], again: bool) -> Result<u32, i32> {
        self.play(MUSIC, file, again as u32 * LOOP)
    }

    /// Play a short MIDI file over the music.
    pub fn effect(&mut self, file: &'a [u8]) -> Result<u32, i32> {
        self.play(EFFECT, file, 0)
    }

    fn play(&mut self, voice: u32, file: &'a [u8], flags: u32) -> Result<u32, i32> {
        done((self.sys.0.synth_play)(self.sys.0.ctx, voice, file.as_ptr(), file.len(), flags))
    }

    pub fn stop(&mut self, voice: u32) {
        (self.sys.0.synth_play)(self.sys.0.ctx, voice, core::ptr::null(), 0, 0);
    }

    /// A MIDI channel message by hand, for instance `[0x90, 60, 100]`: a note on channel 0.
    pub fn send(&mut self, [status, a, b]: [u8; 3]) {
        (self.sys.0.synth_send)(self.sys.0.ctx, u32::from_le_bytes([status, a, b, 0]));
    }

    /// 0..=100; it glides there.
    pub fn volume(&mut self, voice: u32, percent: u32) {
        (self.sys.0.synth_volume)(self.sys.0.ctx, voice, percent);
    }

    pub fn seek(&mut self, voice: u32, ms: u32) -> bool {
        (self.sys.0.synth_seek)(self.sys.0.ctx, voice, ms) == 0
    }

    /// In ms, as far as it is made: what is heard lags by what is queued. `None`: ended.
    pub fn position(&self, voice: u32) -> Option<u32> {
        done((self.sys.0.synth_position)(self.sys.0.ctx, voice)).ok()
    }

    /// Make samples without the output. False: silence, until something is played.
    pub fn render(&mut self, pcm: &mut [i16]) -> bool {
        (self.sys.0.synth_render)(self.sys.0.ctx, pcm.as_mut_ptr(), pcm.len()) == 1
    }

    /// Fill the output. Call it every 80 ms or oftener, also in the middle of long work: the phone queues no more than 150 ms. The output is
    /// opened when there is something to play and closed when all has been heard, so that the phone can rest. True while it is open.
    pub fn pump(&mut self) -> bool {
        let mut pcm = [0i16; CHUNK];
        if !self.playing {
            if !self.render(&mut pcm) || !self.sys.audio_open(self.rate) {
                return false;
            }
            (self.playing, self.room) = (true, self.sys.audio_space());
            self.sys.audio_write(&pcm);
        }
        let want = (self.rate as usize * QUEUE_MS / 1000).clamp(CHUNK, self.room.max(CHUNK));
        loop {
            let space = self.sys.audio_space();
            let queued = self.room.saturating_sub(space);
            if queued + CHUNK > want || space < CHUNK {
                return true;
            }
            if !self.render(&mut pcm) {
                if queued == 0 {
                    self.quiet();
                }
                return self.playing;
            }
            self.sys.audio_write(&pcm);
        }
    }

    /// Close the output at once; `pump` opens it again and goes on from there.
    pub fn quiet(&mut self) {
        if core::mem::take(&mut self.playing) {
            self.sys.audio_close();
        }
    }
}

impl Drop for Synth<'_> {
    fn drop(&mut self) {
        self.quiet();
        (self.sys.0.synth_close)(self.sys.0.ctx);
    }
}
