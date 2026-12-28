//! The synthesizer as an extension of the system (`sc_abi::SynthCall`): one piece of music, two effects over it and notes sent one by
//! one. Everything is in the memory the system gives: first `State`, then the sounds in use, which are read from the package.
#![no_std]
#[cfg(feature = "device")]
extern crate sc_sdk; // the panic handler
use core::{ffi::c_void, mem::size_of};
use losos_audio::midi::{waveform, Bank, GmSynth, LiveDecoder, MidiError, MidiSource, SmfPlayer};
use sc_abi::{synth, SynthCall};

const TRACKS: usize = 32;
const BLOCK: usize = 64;
/// Sounds in memory at once.
const SOUNDS: usize = 160;
/// Full volume; it moves by `STEP` with every block.
const FULL: i32 = 1 << 12;
/// The engine leaves room for many notes at once, which makes most music far quieter than a recording: this much louder ...
const LOUDER: i32 = 4;
/// ... and where that is too much, no higher than this.
const CEILING: i32 = 29_000;

/// The file of the app.
#[derive(Clone, Copy)]
struct Data(*const u8, usize);
impl MidiSource for Data {
    fn len(&self) -> usize {
        self.1
    }
    fn byte(&self, at: usize) -> Result<u8, MidiError> {
        // SAFETY: inside the file, which the app leaves where it is while it plays.
        if at < self.1 { Ok(unsafe { *self.0.add(at) }) } else { Err(MidiError::Truncated) }
    }
}

#[derive(Clone, Copy)]
struct Sound {
    offset: u32,
    len: u16,
    at: u32,
}

/// The sounds read so far, one after another.
struct Sounds {
    list: [Sound; SOUNDS],
    count: usize,
    used: usize,
}

/// The bank as the engine wants it: what is not there yet is read.
struct Reader<'a> {
    sounds: &'a mut Sounds,
    pcm: &'a mut [u8],
    call: &'a SynthCall,
}
impl Bank for Reader<'_> {
    fn find(&mut self, region: u16) -> Option<u32> {
        let (offset, len) = waveform(region)?;
        let s = &mut *self.sounds;
        if let Some(have) = s.list[..s.count].iter().find(|x| (x.offset, x.len) == (offset, len)) {
            return Some(have.at);
        }
        let place = s.list.get_mut(s.count)?;
        let to = self.pcm.get_mut(s.used..s.used + len as usize)?;
        if (self.call.read)(self.call.ctx, offset, to.as_mut_ptr(), len as u32) == 0 {
            return None;
        }
        *place = Sound { offset, len, at: s.used as u32 };
        (s.count, s.used) = (s.count + 1, s.used + len as usize);
        Some(place.at)
    }
    fn pcm(&self) -> &[u8] {
        self.pcm
    }
}

type Player<const V: usize> = SmfPlayer<Data, TRACKS, V>;

struct State {
    mix: Mix,
    sounds: Sounds,
}

struct Mix {
    rate: u32,
    music: Option<Player<16>>,
    effects: [Option<Player<8>>; 2],
    /// The effect that started last.
    last: usize,
    live: GmSynth<8>,
    /// Of music and effects: as wanted, and now.
    want: [i32; 2],
    now: [i32; 2],
    /// What the ceiling leaves of the sound, 256 = all of it.
    limit: i32,
}

fn ms(samples: u64, rate: u32) -> i32 {
    (samples * 1000 / rate as u64).min(i32::MAX as u64) as i32
}

/// Read the sounds of a piece; if there is no room for them all, forget the others first, which `silence` must allow.
fn start<const V: usize>(player: &mut Player<V>, bank: &mut Reader, mut silence: impl FnMut()) -> Result<(), MidiError> {
    if player.prefetch(bank)? > 0 {
        silence();
        (bank.sounds.count, bank.sounds.used) = (0, 0);
        player.prefetch(bank)?;
    }
    Ok(())
}

impl Mix {
    fn new(rate: u32) -> Option<Self> {
        Some(Mix { rate, music: None, effects: [None, None], last: 0, live: GmSynth::new(rate).ok()?, want: [FULL; 2], now: [FULL; 2], limit: 256 })
    }

    fn play(&mut self, call: &SynthCall, bank: &mut Reader) -> i32 {
        if call.voice > synth::EFFECT {
            return synth::ARGUMENT;
        }
        let music = call.voice == synth::MUSIC;
        if call.data_len == 0 {
            if music { self.music = None } else { self.effects = [None, None] }
            return 0;
        }
        let data = Data(call.data, call.data_len as usize);
        let looping = call.value & synth::LOOP != 0;
        let Self { rate, music: tune, effects, last, live, .. } = self;
        let r = if music {
            *tune = None;
            Player::new(data, *rate, 0).and_then(|mut p| {
                start(&mut p, bank, || {
                    *effects = [None, None];
                    live.reset();
                })?;
                p.set_looping(looping);
                Ok(ms(tune.insert(p).duration_samples(), *rate))
            })
        } else {
            // the music needs its sounds: an effect for which there is no room lacks some notes
            Player::new(data, *rate, 0).and_then(|mut p| {
                p.prefetch(bank)?;
                p.set_looping(looping);
                let slot = effects.iter().position(Option::is_none).unwrap_or(1 - *last);
                *last = slot;
                Ok(ms(effects[slot].insert(p).duration_samples(), *rate))
            })
        };
        r.unwrap_or(synth::NOT_MIDI)
    }

    /// False: nothing sounds.
    fn render(&mut self, out: &mut [i16], bank: &mut Reader) -> bool {
        let mut any = false;
        for out in out.chunks_mut(BLOCK) {
            let mut sum = [0i32; BLOCK];
            let mut part = [0i16; BLOCK];
            let part = &mut part[..out.len()];
            // about 60 ms from silence to full
            let step = (FULL * 1000 / 60 * BLOCK as i32 / self.rate as i32).max(1);
            let gains = core::array::from_fn::<_, 2, _>(|i| {
                let from = self.now[i];
                self.now[i] += (self.want[i] - from).clamp(-step, step);
                (from, self.now[i])
            });
            let mut add = |part: &[i16], (from, to): (i32, i32)| {
                any = true;
                for (i, (s, &x)) in sum.iter_mut().zip(part).enumerate() {
                    *s += (x as i32 * (from + ((to - from) * i as i32 >> 6))) >> 12;
                }
            };
            if let Some(p) = &mut self.music {
                let _ = p.render(part, bank); // after an error the rest is silence and it is finished
                add(part, gains[0]);
                if p.finished() {
                    self.music = None;
                }
            }
            for e in &mut self.effects {
                if let Some(p) = e {
                    let _ = p.render(part, bank);
                    add(part, gains[1]);
                    if p.finished() {
                        *e = None;
                    }
                }
            }
            if self.live.active_voices() != 0 {
                self.live.render(part, bank.pcm());
                add(part, gains[1]);
            }
            // down at once for a peak, up again within a quarter of a second
            let peak = sum.iter().map(|s| s.abs()).max().unwrap_or(0).max(1) * LOUDER;
            let most = (CEILING * 256 / peak).min(256);
            let from = self.limit.min(most);
            self.limit = (from + 1 + 256 * 4 * BLOCK as i32 / self.rate as i32).min(most);
            for (i, (o, s)) in out.iter_mut().zip(sum).enumerate() {
                *o = (s * LOUDER * (from + ((self.limit - from) * i as i32 >> 6)) >> 8) as i16;
            }
        }
        any
    }
}

/// The player of a voice and what can be asked of any.
macro_rules! with {
    ($state:expr, $voice:expr, $p:ident => $do:expr) => {
        match $voice {
            synth::MUSIC => $state.music.as_mut().map(|$p| $do),
            synth::EFFECT => {
                let last = $state.last;
                $state.effects[last].as_mut().map(|$p| $do)
            }
            _ => return synth::ARGUMENT,
        }
    };
}

/// # Safety
/// `call` is null or points to a `SynthCall` that is as it says, with memory that is untouched since `synth::OPEN`.
#[cfg_attr(feature = "device", no_mangle)]
pub unsafe extern "C" fn ext_main(call: *mut c_void) -> i32 {
    let Some(call) = (call as *mut SynthCall).as_ref() else { return synth::ARGUMENT };
    let head = size_of::<State>().next_multiple_of(32);
    if call.memory.is_null() || call.memory as usize % align_of::<State>() != 0 || (call.memory_len as usize) < head {
        return synth::MEMORY;
    }
    let state = call.memory as *mut State;
    if call.op == synth::OPEN {
        let Some(mix) = Mix::new(call.value) else { return synth::ARGUMENT };
        state.write(State { mix, sounds: Sounds { list: [Sound { offset: 0, len: 0, at: 0 }; SOUNDS], count: 0, used: 0 } });
        return 0;
    }
    let State { mix, sounds } = &mut *state;
    let pcm = core::slice::from_raw_parts_mut(call.memory.add(head), call.memory_len as usize - head);
    let bank = &mut Reader { sounds, pcm, call };
    match call.op {
        synth::PLAY => mix.play(call, bank),
        synth::SEND => {
            let mut decode = LiveDecoder::new();
            let b = call.value.to_le_bytes();
            let Some(m) = b.iter().take(3).find_map(|&b| decode.push(b)) else { return synth::ARGUMENT };
            mix.live.message(m, bank);
            0
        }
        synth::VOLUME => {
            let Some(v) = mix.want.get_mut(call.voice as usize) else { return synth::ARGUMENT };
            *v = call.value.min(100) as i32 * FULL / 100;
            0
        }
        synth::SEEK => {
            let to = call.value as u64 * mix.rate as u64 / 1000;
            match with!(mix, call.voice, p => p.seek(to, bank)) {
                Some(Ok(())) => 0,
                Some(Err(_)) => synth::NOT_MIDI,
                None => synth::ENDED,
            }
        }
        synth::POSITION => {
            let rate = mix.rate;
            with!(mix, call.voice, p => ms(p.position(), rate)).unwrap_or(synth::ENDED)
        }
        synth::RENDER => {
            if call.pcm.is_null() {
                return synth::ARGUMENT;
            }
            let out = core::slice::from_raw_parts_mut(call.pcm, call.pcm_len as usize);
            mix.render(out, bank) as i32
        }
        _ => synth::ARGUMENT,
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{vec, vec::Vec};

    static SAMPLES: &[u8] = include_bytes!("../samples.pcm");
    static DEMO: &[u8] = include_bytes!("../engine/tests/demo.mid");

    extern "C" fn read(ctx: *mut c_void, at: u32, to: *mut u8, len: u32) -> i32 {
        // SAFETY: `ctx` is the counter of the test, `to` has room for `len`.
        unsafe {
            *(ctx as *mut u32) += 1;
            to.copy_from_nonoverlapping(SAMPLES[at as usize..][..len as usize].as_ptr(), len as usize);
        }
        1
    }

    #[repr(align(32))]
    #[derive(Clone, Copy)]
    struct Line(#[allow(dead_code)] [u8; 32]);
    struct Phone {
        memory: Vec<Line>,
        reads: u32,
    }
    impl Phone {
        fn new(bytes: usize) -> Self {
            Phone { memory: vec![Line([0xAA; 32]); bytes / 32], reads: 0 }
        }
        fn ask(&mut self, op: u32, voice: u32, value: u32, data: &[u8], pcm: &mut [i16]) -> i32 {
            let mut c = SynthCall {
                op,
                memory: self.memory.as_mut_ptr() as *mut u8,
                memory_len: self.memory.len() as u32 * 32,
                voice,
                value,
                data: data.as_ptr(),
                data_len: data.len() as u32,
                pcm: pcm.as_mut_ptr(),
                pcm_len: pcm.len() as u32,
                read,
                ctx: &mut self.reads as *mut u32 as *mut c_void,
            };
            unsafe { ext_main(&mut c as *mut SynthCall as *mut c_void) }
        }
        fn open(bytes: usize) -> Self {
            let mut p = Self::new(bytes);
            assert_eq!(p.ask(synth::OPEN, 0, 16_000, &[], &mut []), 0);
            p
        }
        fn play(&mut self, voice: u32, data: &[u8], flags: u32) -> i32 {
            self.ask(synth::PLAY, voice, flags, data, &mut [])
        }
        fn render(&mut self, n: usize) -> (Vec<i16>, i32) {
            let mut out = vec![0x55; n];
            let r = self.ask(synth::RENDER, 0, 0, &[], &mut out);
            (out, r)
        }
    }

    /// Notes one after another, each `(program, key)`, of `ticks`: 96 are a second.
    fn tune(notes: &[(u8, u8)], ticks: u8) -> Vec<u8> {
        let mut t = vec![];
        for &(p, k) in notes {
            t.extend([0, 0xC0, p, 0, 0x90, k, 100, ticks, 0x80, k, 0]);
        }
        t.extend([0, 0xFF, 0x2F, 0]);
        let mut f = b"MThd\0\0\0\x06\0\0\0\x01\0\x30MTrk".to_vec();
        f.extend((t.len() as u32).to_be_bytes());
        f.extend(t);
        f
    }
    fn power(s: &[i16]) -> i64 {
        s.iter().map(|&x| x as i64 * x as i64).sum::<i64>() / s.len() as i64
    }

    /// `MIDI=folder cargo test --release -p ext-synth wav` writes a WAV file beside every MIDI file, to listen to, and tells its level.
    #[test]
    fn wav() {
        let Ok(folder) = std::env::var("MIDI") else { return };
        let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "mid")).collect();
        files.sort();
        for f in files {
            let mut p = Phone::open(288 << 10);
            let data = std::fs::read(&f).unwrap();
            let ms = p.play(synth::MUSIC, &data, 0);
            assert!(ms > 0, "{f:?}: {ms}");
            let (s, _) = p.render(ms as usize * 16);
            let (peak, rms) = (s.iter().map(|x| (*x as i32).abs()).max().unwrap(), (power(&s) as f64).sqrt());
            let state = unsafe { &*(p.memory.as_ptr() as *const State) };
            std::println!("{:<18} {ms:>6} ms  peak {peak:>5}  rms {rms:>5.0}  {:>2} sounds {:>6} bytes", f.file_stem().unwrap().to_string_lossy(), state.sounds.count, state.sounds.used);
            let n = s.len() as u32 * 2;
            let mut w = b"RIFF".to_vec();
            w.extend((36 + n).to_le_bytes());
            w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
            w.extend(16_000u32.to_le_bytes());
            w.extend(32_000u32.to_le_bytes());
            w.extend(b"\x02\0\x10\0data");
            w.extend(n.to_le_bytes());
            w.extend(s.iter().flat_map(|x| x.to_le_bytes()));
            std::fs::write(f.with_extension("wav"), w).unwrap();
        }
    }

    #[test]
    fn a_piece_sounds_as_with_the_whole_bank_and_reads_only_what_it_needs() {
        let mut p = Phone::open(288 << 10);
        assert_eq!(p.render(100), (vec![0; 100], 0));
        let ms = p.play(synth::MUSIC, DEMO, 0);
        // so quiet that the ceiling is never reached; the glide there is over before the first note is loud
        p.ask(synth::VOLUME, synth::MUSIC, 25, &[], &mut []);
        let (reads, used) = (p.reads, unsafe { (*(p.memory.as_ptr() as *const State)).sounds.used });
        std::println!("{ms} ms, {reads} sounds, {used} bytes; state {} bytes", size_of::<State>());
        assert!(reads > 3 && used < 200_000);
        let n = ms as usize * 16;
        // in odd pieces, as an app asks for them
        let mut all = vec![];
        for part in [1, 63, 64, 65, 1000].into_iter().cycle() {
            let (s, r) = p.render(part);
            all.extend(s);
            if r == 0 {
                break;
            }
        }
        assert_eq!(p.reads, reads, "nothing is read while it plays");
        let mut whole = SmfPlayer::<_, 32, 16>::new(losos_audio::midi::SliceSource(DEMO), 16_000, 0).unwrap();
        let mut want = vec![0; n];
        whole.render(&mut want, &mut losos_audio::midi::Whole(SAMPLES)).unwrap();
        assert!(all[1600..n].iter().zip(&want[1600..]).all(|(a, w)| (*a as i32 - *w as i32).abs() <= 4));
        assert_eq!(p.ask(synth::POSITION, synth::MUSIC, 0, &[], &mut []), synth::ENDED);
    }

    #[test]
    fn a_loop_goes_on_and_volume_glides() {
        let mut p = Phone::open(288 << 10);
        let f = tune(&[(16, 60), (16, 64)], 48);
        assert_eq!(p.play(synth::MUSIC, &f, synth::LOOP), 1000 + 750);
        for second in 0..5 {
            let (s, r) = p.render(16_000);
            assert!(r == 1 && s.chunks(2000).all(|c| power(c) > 100_000), "{second}");
        }
        let at = p.ask(synth::POSITION, synth::MUSIC, 0, &[], &mut []);
        assert!((0..=1000).contains(&at), "{at}");
        assert_eq!(p.ask(synth::VOLUME, synth::MUSIC, 0, &[], &mut []), 0);
        let (s, _) = p.render(3200);
        assert!(power(&s[..320]) > 50_000 && s[1200..].iter().all(|&x| x == 0));
        assert_eq!(p.play(synth::MUSIC, &[], 0), 0);
        assert_eq!(p.render(64).1, 0);
    }

    #[test]
    fn effects_and_notes_sound_over_the_music() {
        let mut p = Phone::open(288 << 10);
        let (music, effect) = (tune(&[(16, 48); 8], 96), tune(&[(56, 72)], 48));
        p.play(synth::MUSIC, &music, 0);
        let alone = power(&p.render(8000).0);
        assert_eq!(p.play(synth::EFFECT, &effect, 0), 1250);
        assert!(power(&p.render(4000).0) > alone * 5 / 4);
        p.play(synth::MUSIC, &[], 0);
        p.play(synth::EFFECT, &[], 0);
        assert_eq!(p.render(64).1, 0);
        // a note by hand: program, on, off
        for m in [0x00_28_C3u32, 0x64_40_93] {
            assert_eq!(p.ask(synth::SEND, 0, m, &[], &mut []), 0);
        }
        assert!(power(&p.render(8000).0) > 100_000);
        p.ask(synth::SEND, 0, 0x00_40_83, &[], &mut []);
        p.render(48_000);
        assert_eq!(p.render(64), (vec![0; 64], 0));
    }

    #[test]
    fn little_memory_costs_notes_and_nothing_else() {
        let head = size_of::<State>().next_multiple_of(32);
        let every: Vec<_> = (0..127).map(|i| (i, 60)).collect();
        let f = tune(&every, 6);
        for room in [0, 5000, 60_000] {
            let mut p = Phone::open(head + room + 32);
            assert!(p.play(synth::MUSIC, &f, 0) > 7000);
            let (s, _) = p.render(16_000 * 8);
            assert_eq!(s.iter().any(|&x| x != 0), room > 5000 || p.reads > 0);
        }
        // the sounds of the last piece make room for the next
        let mut p = Phone::open(head + 60_000);
        for i in 0..100 {
            let f = tune(&[(i, 60)], 24);
            p.play(synth::MUSIC, &f, 0);
            assert!(power(&p.render(4000).0) > 0, "{i}");
        }
        assert_eq!(Phone::new(64).ask(synth::OPEN, 0, 16_000, &[], &mut []), synth::MEMORY);
    }

    #[test]
    fn it_is_loud_but_never_over_the_ceiling() {
        let mut p = Phone::open(288 << 10);
        // twelve notes at full strength
        for k in 0..12 {
            p.ask(synth::SEND, 0, 0x7F_00_90 | (48 + 3 * k) << 8, &[], &mut []);
        }
        p.play(synth::MUSIC, DEMO, 0);
        let s = p.render(48_000).0;
        let peak = s.iter().map(|x| (*x as i32).abs()).max().unwrap();
        assert!((CEILING - 500..=CEILING).contains(&peak), "{peak}");
    }

    #[test]
    fn seeking_keeps_the_instrument() {
        let mut p = Phone::open(288 << 10);
        let f = tune(&[(16, 60), (56, 72), (56, 72), (56, 72)], 96);
        p.play(synth::MUSIC, &f, 0);
        let plain = p.render(16_000 * 3).0;
        p.play(synth::MUSIC, &f, 0);
        assert_eq!(p.ask(synth::SEEK, synth::MUSIC, 2000, &[], &mut []), 0);
        assert_eq!(p.ask(synth::POSITION, synth::MUSIC, 0, &[], &mut []), 2000);
        let after = power(&p.render(15_000).0);
        let before = power(&plain[32_000..47_000]);
        assert!((before * 3 / 4..before * 5 / 4).contains(&after), "{before} {after}");
        assert_eq!(p.ask(synth::SEEK, synth::EFFECT, 0, &[], &mut []), synth::ENDED);
        assert_eq!(p.ask(synth::SEEK, 7, 0, &[], &mut []), synth::ARGUMENT);
    }

    #[test]
    fn broken_files_are_refused_or_end() {
        let mut p = Phone::open(288 << 10);
        for n in 1..DEMO.len() {
            let r = p.play(synth::MUSIC, &DEMO[..n], 0);
            assert!(r == synth::NOT_MIDI, "{n}: {r}");
        }
        assert_eq!(p.play(3, DEMO, 0), synth::ARGUMENT);
        assert_eq!(unsafe { ext_main(core::ptr::null_mut()) }, synth::ARGUMENT);
        // any damage: no crash, and it comes to an end
        let mut x = 7u32;
        for _ in 0..300 {
            let mut f = DEMO.to_vec();
            for _ in 0..3 {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                f[(x >> 8) as usize % DEMO.len()] = x as u8;
            }
            if p.play(synth::MUSIC, &f, synth::LOOP) >= 0 {
                p.render(4000);
            }
        }
    }
}
