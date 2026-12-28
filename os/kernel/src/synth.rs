//! `SysApi::synth_*`: the synthesizer extension (`Kind::Synth`), loaded into the arena behind the running app when that asks for it. The shell plays a MIDI file with it
//! (`tone_*`): then it lies at the end of the arena, and `storage_and_scratch` gives only what is before it.
use crate::{ext::{installed, Place}, shims::sys, LoadError, Package, System};
use core::ffi::c_void;
use sc_abi::{find_resource, synth, Header, Kind, SynthCall, AUDIO_RATES, DATA_RES};
use sc_hal::{Display, Keypad, Platform, Storage};

/// For its state and the sounds of the pieces it plays: at most this much ...
const MEMORY: usize = 288 * 1024;
/// ... and with less there is no use.
const MEMORY_MIN: usize = 64 * 1024;
/// The longest file for a tone of the phone.
pub const TONE_MAX: usize = 64 * 1024;
/// What stays for the shell while it plays one.
const SCRATCH_MIN: usize = 512 * 1024;

#[derive(Clone, Copy)]
pub(crate) struct Synth {
    header: Header,
    /// The code, then the memory for what it does.
    code: *mut u8,
    memory: *mut u8,
    memory_len: u32,
    samples: Place,
    /// What `app_end` was before.
    app_end: usize,
    /// It plays a tone of the phone, and its part of the arena begins at this word.
    tone: Option<usize>,
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// Behind the running app, or for a `tone` at the end of the arena behind room for its file.
    fn load_synth(&mut self, tone: bool) -> Result<(), i32> {
        let place = installed().of(Kind::Synth).next().map(|e| e.place).ok_or(synth::MISSING)?;
        let app = Package::File(place.path());
        let code = |e| if e == LoadError::TooBig { synth::MEMORY } else { synth::DAMAGED };
        let (header, _, lay) = self.look_into(app).map_err(code)?;
        let total = header.content_end();
        let part = |o, b: &mut [u8]| app.fill(&mut self.storage, lay.res_off + o, b);
        let (at, size) = find_resource(total - lay.res_off, DATA_RES, part).ok().flatten().ok_or(synth::DAMAGED)?;
        let mut samples = place;
        (samples.at, samples.size) = (lay.res_off + at, size);

        // whole cache lines, so that nothing of the app is in the first or the last of them
        self.own_frame(); // the second frame may lie where the code goes
        let image = header.mem_size().ok_or(synth::MEMORY)? as usize;
        let from = if tone {
            let all = TONE_MAX + image.next_multiple_of(32) + MEMORY + 64;
            (self.arena.len() * 4).checked_sub(all).filter(|&n| n >= SCRATCH_MIN).ok_or(synth::MEMORY)? / 32 * 8 + TONE_MAX / 4
        } else {
            self.app_end.next_multiple_of(8)
        };
        let free = (self.arena.len() * 4).saturating_sub(from * 4 + image.next_multiple_of(32)) & !31;
        if free < MEMORY_MIN + 32 {
            return Err(synth::MEMORY);
        }
        let all = self.unpack_at(app, &lay, from).map_err(code)?;
        all[lay.image_size as usize..image].fill(0);
        let base = all.as_mut_ptr();
        if header.reloc_count > 0 {
            self.relocate(app, &header, &lay, base).map_err(code)?;
        }
        self.platform.sync_code(base, image);
        // a cache line stays free: `app_end` tells by not being the end that an app runs
        let len = MEMORY.min(free - 32);
        // SAFETY: inside the arena, as computed above.
        let memory = unsafe { base.add(image.next_multiple_of(32)) };
        self.synth = Some(Synth { header, code: base, memory, memory_len: len as u32, samples, app_end: self.app_end, tone: tone.then(|| from - TONE_MAX / 4) });
        if !tone {
            self.app_end = from + (image.next_multiple_of(32) + len) / 4;
        }
        Ok(())
    }

    fn unload_synth(&mut self) {
        if let Some(s) = self.synth.take() {
            self.app_end = s.app_end;
        }
    }

    /// The part of the arena that is free while no app runs, in words.
    pub(crate) fn scratch_end(&self) -> usize {
        self.synth.and_then(|s| s.tone).unwrap_or(self.arena.len())
    }

    /// Start the MIDI file at `path` as a tone of the phone, `again` and again or once; `tone_render` makes it. No app may be running. It
    /// ends when an app starts or the extensions change.
    pub fn tone_open(&mut self, path: &str, rate_hz: u32, again: bool) -> Result<(), i32> {
        self.synth = None;
        if self.app_runs() || !AUDIO_RATES.contains(&rate_hz) {
            return Err(synth::ARGUMENT);
        }
        self.load_synth(true)?;
        let from = self.scratch_end();
        // SAFETY: words are bytes too; this part of the arena is behind what `storage_and_scratch` gives and before the code.
        let file = unsafe { core::slice::from_raw_parts_mut(self.arena[from..].as_mut_ptr() as *mut u8, TONE_MAX) };
        let mut n = 0;
        while n < file.len() {
            match self.storage.read(path, n as u32, &mut file[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(_) => {
                    self.synth = None;
                    return Err(synth::DAMAGED);
                }
            }
        }
        let (data, ctx) = (file.as_ptr(), self as *mut Self as *mut c_void);
        let r = match call::<D, K, S, P>(ctx, |c| (c.op, c.value) = (synth::OPEN, rate_hz)) {
            0 => synth_play::<D, K, S, P>(ctx, synth::MUSIC, data, n, again as u32 * synth::LOOP),
            e => e,
        };
        if r <= 0 {
            self.synth = None;
            return Err(r.min(synth::NOT_MIDI));
        }
        Ok(())
    }

    /// The next samples of the tone, false when it has ended. `None`: its memory was needed for something else.
    pub fn tone_render(&mut self, pcm: &mut [i16]) -> Option<bool> {
        self.synth.filter(|s| s.tone.is_some())?;
        Some(synth_render::<D, K, S, P>(self as *mut Self as *mut c_void, pcm.as_mut_ptr(), pcm.len()) == 1)
    }

    /// Let it fade within 60 ms.
    pub fn tone_fade(&mut self) {
        synth_volume::<D, K, S, P>(self as *mut Self as *mut c_void, synth::MUSIC, 0);
    }

    pub fn tone_close(&mut self) {
        if self.synth.is_some_and(|s| s.tone.is_some()) {
            self.synth = None;
        }
    }
}

extern "C" fn read<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, at: u32, to: *mut u8, len: u32) -> i32 {
    // SAFETY: as for the shims; `call` below holds no reference while the extension runs.
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Some(synth) = s.synth.filter(|_| !to.is_null()) else { return 0 };
    // SAFETY: the extension gives a part of its own memory.
    let to = unsafe { core::slice::from_raw_parts_mut(to, len as usize) };
    synth.samples.fill(&mut s.storage, at, to).is_ok() as i32
}

fn call<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, fill: impl FnOnce(&mut SynthCall)) -> i32 {
    // SAFETY: as for the shims.
    let Some(s) = (unsafe { sys::<D, K, S, P>(ctx) }).synth else { return synth::MISSING };
    let mut c = SynthCall {
        op: 0,
        memory: s.memory,
        memory_len: s.memory_len,
        voice: 0,
        value: 0,
        data: core::ptr::null(),
        data_len: 0,
        pcm: core::ptr::null_mut(),
        pcm_len: 0,
        read: read::<D, K, S, P>,
        ctx,
    };
    fill(&mut c);
    // SAFETY: loaded, relocated and synced by `load_synth`, and there until `unload_synth`.
    unsafe { P::call_ext(s.code, &s.header, &mut c as *mut SynthCall as *mut c_void) }
}

pub(crate) extern "C" fn synth_open<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, rate_hz: u32) -> i32 {
    if !AUDIO_RATES.contains(&rate_hz) {
        return synth::ARGUMENT;
    }
    // SAFETY: as for the shims.
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    s.unload_synth();
    if let Err(e) = s.load_synth(false) {
        return e;
    }
    let r = call::<D, K, S, P>(ctx, |c| (c.op, c.value) = (synth::OPEN, rate_hz));
    if r < 0 {
        synth_close::<D, K, S, P>(ctx);
    }
    r.min(0)
}

pub(crate) extern "C" fn synth_close<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    // SAFETY: as for the shims.
    unsafe { sys::<D, K, S, P>(ctx) }.unload_synth();
}

pub(crate) extern "C" fn synth_play<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, voice: u32, data: *const u8, len: usize, flags: u32) -> i32 {
    if data.is_null() && len != 0 {
        return synth::ARGUMENT;
    }
    call::<D, K, S, P>(ctx, |c| (c.op, c.voice, c.data, c.data_len, c.value) = (synth::PLAY, voice, data, len as u32, flags))
}

pub(crate) extern "C" fn synth_send<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, message: u32) -> i32 {
    call::<D, K, S, P>(ctx, |c| (c.op, c.value) = (synth::SEND, message))
}

pub(crate) extern "C" fn synth_volume<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, voice: u32, percent: u32) -> i32 {
    call::<D, K, S, P>(ctx, |c| (c.op, c.voice, c.value) = (synth::VOLUME, voice, percent))
}

pub(crate) extern "C" fn synth_seek<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, voice: u32, ms: u32) -> i32 {
    call::<D, K, S, P>(ctx, |c| (c.op, c.voice, c.value) = (synth::SEEK, voice, ms))
}

pub(crate) extern "C" fn synth_position<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, voice: u32) -> i32 {
    call::<D, K, S, P>(ctx, |c| (c.op, c.voice) = (synth::POSITION, voice))
}

pub(crate) extern "C" fn synth_render<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, pcm: *mut i16, count: usize) -> i32 {
    if pcm.is_null() || pcm as usize % 2 != 0 {
        return synth::ARGUMENT;
    }
    call::<D, K, S, P>(ctx, |c| (c.op, c.pcm, c.pcm_len) = (synth::RENDER, pcm, count as u32))
}
