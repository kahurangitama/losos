//! `SysApi::synth_*`: the synthesizer extension (`Kind::Synth`), loaded into the arena behind the running app when that asks for it.
use crate::{ext::{installed, Place}, shims::sys, LoadError, Package, System};
use core::ffi::c_void;
use sc_abi::{find_resource, synth, Header, Kind, SynthCall, AUDIO_RATES, DATA_RES};
use sc_hal::{Display, Keypad, Platform, Storage};

/// For its state and the sounds of the pieces it plays: at most this much ...
const MEMORY: usize = 288 * 1024;
/// ... and with less there is no use.
const MEMORY_MIN: usize = 64 * 1024;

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
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    fn load_synth(&mut self) -> Result<(), i32> {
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
        let from = self.app_end.next_multiple_of(8);
        let image = header.mem_size().ok_or(synth::MEMORY)? as usize;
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
        self.synth = Some(Synth { header, code: base, memory, memory_len: len as u32, samples, app_end: self.app_end });
        self.app_end = from + (image.next_multiple_of(32) + len) / 4;
        Ok(())
    }

    fn unload_synth(&mut self) {
        if let Some(s) = self.synth.take() {
            self.app_end = s.app_end;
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
    if let Err(e) = s.load_synth() {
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
