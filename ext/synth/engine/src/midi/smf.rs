use super::{channel_message, data_count, region_for, universal_sysex, Bank, GmSynth, Message, MidiError};
/// Random-access immutable bytes, e.g. flash, mapped ROM, or SD with a caller
/// supplied cache. Reads must return an error rather than panic on I/O failure.
pub trait MidiSource {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn byte(&self, offset: usize) -> Result<u8, MidiError>;
}
#[derive(Clone, Copy)]
pub struct SliceSource<'a>(pub &'a [u8]);
impl MidiSource for SliceSource<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn byte(&self, offset: usize) -> Result<u8, MidiError> {
        self.0.get(offset).copied().ok_or(MidiError::Truncated)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Single,
    Parallel,
    Sequential,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    Ppqn(u16),
    Smpte { fps: i8, ticks_per_frame: u8 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scheduled {
    pub sample: u64,
    pub tick: u64,
    pub track: u16,
    pub message: Message,
}
#[derive(Clone, Copy)]
struct Track {
    start: usize,
    pos: usize,
    end: usize,
    tick: u64,
    running: u8,
    sysex: [u8; 7],
    sysex_len: u8,
    sysex_open: bool,
    done: bool,
}
const EMPTY: Track = Track {
    start: 0,
    pos: 0,
    end: 0,
    tick: 0,
    running: 0,
    sysex: [0; 7],
    sysex_len: 0,
    sysex_open: false,
    done: true,
};
fn b<S: MidiSource>(s: &S, p: &mut usize, end: usize) -> Result<u8, MidiError> {
    if *p >= end {
        return Err(MidiError::Truncated);
    }
    let x = s.byte(*p)?;
    *p += 1;
    Ok(x)
}
fn be<S: MidiSource>(s: &S, p: &mut usize, end: usize, n: usize) -> Result<u32, MidiError> {
    let mut v = 0;
    for _ in 0..n {
        v = (v << 8) | b(s, p, end)? as u32;
    }
    Ok(v)
}
fn tag<S: MidiSource>(s: &S, p: &mut usize, end: usize) -> Result<[u8; 4], MidiError> {
    Ok([b(s, p, end)?, b(s, p, end)?, b(s, p, end)?, b(s, p, end)?])
}
fn vlq<S: MidiSource>(s: &S, p: &mut usize, end: usize) -> Result<u32, MidiError> {
    let mut x = 0;
    for _ in 0..4 {
        let c = b(s, p, end)?;
        x = (x << 7) | (c & 127) as u32;
        if c & 128 == 0 {
            return Ok(x);
        }
    }
    Err(MidiError::Vlq)
}
fn skip(p: &mut usize, n: usize, end: usize) -> Result<(), MidiError> {
    *p = p
        .checked_add(n)
        .filter(|&x| x <= end)
        .ok_or(MidiError::Truncated)?;
    Ok(())
}
impl Track {
    fn reset<S: MidiSource>(&mut self, s: &S) -> Result<(), MidiError> {
        self.pos = self.start;
        self.tick = 0;
        self.running = 0;
        self.sysex_open = false;
        self.sysex_len = 0;
        self.done = false;
        if self.pos == self.end {
            return Err(MidiError::Track);
        }
        self.tick = vlq(s, &mut self.pos, self.end)? as u64;
        Ok(())
    }
    fn event<S: MidiSource>(&mut self, s: &S) -> Result<Message, MidiError> {
        let first = b(s, &mut self.pos, self.end)?;
        let status = if first < 128 {
            if self.running == 0 {
                return Err(MidiError::Status);
            }
            self.pos -= 1;
            self.running
        } else {
            first
        };
        let msg = match status {
            0x80..=0xef => {
                self.running = status;
                let a = b(s, &mut self.pos, self.end)?;
                let x = if data_count(status) == 2 {
                    b(s, &mut self.pos, self.end)?
                } else {
                    0
                };
                if a >= 128 || x >= 128 {
                    return Err(MidiError::Data);
                }
                channel_message(status, a, x)
            }
            0xff => {
                self.running = 0;
                let ty = b(s, &mut self.pos, self.end)?;
                if ty >= 128 {
                    return Err(MidiError::Data);
                }
                let len = vlq(s, &mut self.pos, self.end)? as usize;
                match ty {
                    0x2f => {
                        if len != 0 {
                            return Err(MidiError::Track);
                        }
                        self.done = true;
                        Message::EndTrack
                    }
                    0x51 => {
                        if len != 3 {
                            return Err(MidiError::Tempo);
                        }
                        let tempo = be(s, &mut self.pos, self.end, 3)?;
                        if tempo == 0 {
                            return Err(MidiError::Tempo);
                        }
                        Message::Tempo(tempo)
                    }
                    _ => {
                        skip(&mut self.pos, len, self.end)?;
                        Message::Other
                    }
                }
            }
            0xf0 | 0xf7 => {
                self.running = 0;
                let len = vlq(s, &mut self.pos, self.end)? as usize;
                if status == 0xf0 {
                    self.sysex_open = true;
                    self.sysex_len = 0;
                }
                if !self.sysex_open {
                    skip(&mut self.pos, len, self.end)?;
                    Message::Other
                } else {
                    let start = self.pos;
                    skip(&mut self.pos, len, self.end)?;
                    let capacity = 7usize.saturating_sub(self.sysex_len as usize);
                    for i in 0..len.min(capacity) {
                        self.sysex[self.sysex_len as usize] = s.byte(start + i)?;
                        self.sysex_len += 1;
                    }
                    if len > capacity {
                        self.sysex_len = 8;
                    }
                    if len > 0 && s.byte(self.pos - 1)? == 0xf7 {
                        self.sysex_open = false;
                        if self.sysex_len <= 7 {
                            universal_sysex(&self.sysex[..self.sysex_len as usize])
                        } else {
                            Message::Other
                        }
                    } else {
                        Message::Other
                    }
                }
            }
            _ => return Err(MidiError::Status),
        };
        if !self.done {
            if self.pos == self.end {
                return Err(MidiError::Track);
            } // SMF requires EOT
            self.tick = self
                .tick
                .checked_add(vlq(s, &mut self.pos, self.end)? as u64)
                .ok_or(MidiError::Overflow)?;
        }
        Ok(msg)
    }
}
/// Track merge cursor: each track retains only its next tick and byte offset.
/// Type 2 files contain independent patterns; select one at construction.
pub struct Smf<S: MidiSource, const T: usize = 32> {
    source: S,
    tracks: [Track; T],
    count: usize,
    format: Format,
    timing: Timing,
    pattern: usize,
    rate: u32,
    last_tick: u64,
    sample: u64,
    remainder: u64,
    tempo: u32,
}
impl<S: MidiSource, const T: usize> Smf<S, T> {
    pub fn new(source: S, rate: u32, pattern: usize) -> Result<Self, MidiError> {
        if !(8000..=48000).contains(&rate) {
            return Err(MidiError::Rate);
        }
        let end = source.len();
        let mut pos = 0;
        if tag(&source, &mut pos, end)? != *b"MThd" {
            return Err(MidiError::Header);
        }
        let hlen = be(&source, &mut pos, end, 4)? as usize;
        if hlen < 6 {
            return Err(MidiError::Header);
        }
        let hend = pos
            .checked_add(hlen)
            .filter(|&x| x <= end)
            .ok_or(MidiError::Truncated)?;
        let format = match be(&source, &mut pos, hend, 2)? {
            0 => Format::Single,
            1 => Format::Parallel,
            2 => Format::Sequential,
            _ => return Err(MidiError::Format),
        };
        let count = be(&source, &mut pos, hend, 2)? as usize;
        if count == 0 || count > T {
            return Err(MidiError::TrackLimit);
        }
        if format == Format::Single && count != 1 {
            return Err(MidiError::Format);
        }
        if (format != Format::Sequential && pattern != 0) || pattern >= count {
            return Err(MidiError::Pattern);
        }
        let d = be(&source, &mut pos, hend, 2)? as u16;
        let timing = if d & 0x8000 == 0 {
            if d == 0 {
                return Err(MidiError::Timing);
            }
            Timing::Ppqn(d)
        } else {
            let fps = (d >> 8) as u8 as i8;
            let t = d as u8;
            if ![-24, -25, -29, -30].contains(&fps) || t == 0 {
                return Err(MidiError::Timing);
            }
            Timing::Smpte {
                fps,
                ticks_per_frame: t,
            }
        };
        pos = hend;
        let mut tracks = [EMPTY; T];
        let mut found = 0;
        while found < count {
            let id = tag(&source, &mut pos, end)?;
            let len = be(&source, &mut pos, end, 4)? as usize;
            let start = pos;
            skip(&mut pos, len, end)?;
            if id == *b"MTrk" {
                tracks[found] = Track {
                    start,
                    pos: start,
                    end: pos,
                    tick: 0,
                    ..EMPTY
                };
                found += 1;
            }
        }
        let mut smf = Self {
            source,
            tracks,
            count,
            format,
            timing,
            pattern,
            rate,
            last_tick: 0,
            sample: 0,
            remainder: 0,
            tempo: 500000,
        };
        smf.rewind()?;
        Ok(smf)
    }
    pub fn format(&self) -> Format {
        self.format
    }
    pub fn timing(&self) -> Timing {
        self.timing
    }
    pub fn track_count(&self) -> usize {
        self.count
    }
    pub fn rate(&self) -> u32 {
        self.rate
    }
    pub fn rewind(&mut self) -> Result<(), MidiError> {
        self.last_tick = 0;
        self.sample = 0;
        self.remainder = 0;
        self.tempo = 500000;
        for i in 0..self.count {
            if self.format != Format::Sequential || i == self.pattern {
                self.tracks[i].reset(&self.source)?;
            } else {
                self.tracks[i].done = true;
            }
        }
        Ok(())
    }
    fn ratio(&self) -> (u64, u64) {
        match self.timing {
            Timing::Ppqn(q) => (self.rate as u64 * self.tempo as u64, q as u64 * 1000000),
            Timing::Smpte {
                fps: -29,
                ticks_per_frame: t,
            } => (self.rate as u64 * 1001, 30000 * t as u64),
            Timing::Smpte {
                fps,
                ticks_per_frame: t,
            } => (self.rate as u64, (-fps) as u64 * t as u64),
        }
    }
    /// Read one event in chronological order. Ties use ascending track index.
    /// The fractional sample remainder survives tempo changes, avoiding drift.
    pub fn next_event(&mut self) -> Result<Option<Scheduled>, MidiError> {
        let Some((i, tick)) = self.tracks[..self.count]
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.done)
            .map(|(i, t)| (i, t.tick))
            .min_by_key(|&(i, t)| (t, i))
        else {
            return Ok(None);
        };
        let delta = tick
            .checked_sub(self.last_tick)
            .ok_or(MidiError::Overflow)?;
        let (num, den) = self.ratio();
        let whole = delta.checked_mul(num / den).ok_or(MidiError::Overflow)?;
        let total = delta
            .checked_mul(num % den)
            .and_then(|x| x.checked_add(self.remainder))
            .ok_or(MidiError::Overflow)?;
        self.sample = self
            .sample
            .checked_add(whole)
            .and_then(|v| v.checked_add(total / den))
            .ok_or(MidiError::Overflow)?;
        self.remainder = total % den;
        self.last_tick = tick;
        let message = self.tracks[i].event(&self.source)?;
        if let Message::Tempo(v) = message {
            self.tempo = v;
        }
        Ok(Some(Scheduled {
            sample: self.sample,
            tick,
            track: i as u16,
            message,
        }))
    }
    /// Validate selected pattern and obtain its end sample without PCM rendering.
    /// Returns cursor to its initial state even if scanning fails.
    pub fn duration(&mut self) -> Result<u64, MidiError> {
        self.rewind()?;
        let result = (|| {
            let mut last = 0;
            while let Some(e) = self.next_event()? {
                last = e.sample;
            }
            Ok(last)
        })();
        self.rewind()?;
        result
    }
}
/// Allocation-free streamed player. On parse/I/O errors, render returns an error
/// and silences the remaining block; discard/restart the player after an error.
pub struct SmfPlayer<S: MidiSource, const T: usize = 32, const V: usize = 24> {
    seq: Smf<S, T>,
    synth: GmSynth<V>,
    next: Option<Scheduled>,
    pos: u64,
    end: u64,
    tail: u64,
    released: bool,
    volume: u8,
    failed: bool,
    looping: bool,
}
impl<S: MidiSource, const T: usize, const V: usize> SmfPlayer<S, T, V> {
    pub fn new(source: S, rate: u32, pattern: usize) -> Result<Self, MidiError> {
        let mut seq = Smf::new(source, rate, pattern)?;
        let end = seq.duration()?;
        let tail = (rate as u64 * 750) / 1000;
        end.checked_add(tail).ok_or(MidiError::Overflow)?;
        let next = seq.next_event()?;
        Ok(Self {
            seq,
            synth: GmSynth::new(rate)?,
            next,
            pos: 0,
            end,
            tail,
            released: false,
            volume: 100,
            failed: false,
            looping: false,
        })
    }
    pub fn duration_samples(&self) -> u64 {
        self.end + self.tail
    }
    pub fn rate(&self) -> u32 {
        self.seq.rate()
    }
    pub fn track_count(&self) -> usize {
        self.seq.track_count()
    }
    pub fn format(&self) -> Format {
        self.seq.format()
    }
    pub fn position(&self) -> u64 {
        self.pos
    }
    pub fn synth(&self) -> &GmSynth<V> {
        &self.synth
    }
    pub fn set_volume(&mut self, n: u8) {
        self.volume = n.min(100);
    }
    /// From the last event on to the first again, without a gap: notes that still sound fade over the start.
    pub fn set_looping(&mut self, on: bool) {
        self.looping = on && self.end != 0;
    }
    /// Let the bank look for the samples of every note now, so that none has to be fetched while playing.
    /// Returns how many regions it does not have.
    pub fn prefetch(&mut self, bank: &mut impl Bank) -> Result<u32, MidiError> {
        self.seq.rewind()?;
        let mut programs = [0u8; 16];
        let mut asked = [0u32; super::REGION_COUNT.div_ceil(32)];
        let mut missing = 0;
        while let Some(e) = self.seq.next_event()? {
            match e.message {
                Message::GmReset => programs = [0; 16],
                Message::Program { channel, program } => programs[channel as usize & 15] = program,
                Message::NoteOn { channel, key, .. } => {
                    let Some(r) = region_for(programs[channel as usize & 15], key, channel == 9) else { continue };
                    let (word, bit) = (&mut asked[r as usize / 32], 1 << (r % 32));
                    if *word & bit == 0 {
                        *word |= bit;
                        missing += bank.find(r).is_none() as u32;
                    }
                }
                _ => {}
            }
        }
        self.reset()?;
        Ok(missing)
    }
    /// Go on from `sample`, with the instruments and controllers as they are there; notes that began before are left out.
    pub fn seek(&mut self, sample: u64, bank: &mut impl Bank) -> Result<(), MidiError> {
        self.reset()?;
        let to = sample.min(self.end);
        while let Some(e) = self.next.filter(|e| e.sample < to) {
            if !matches!(e.message, Message::NoteOn { .. } | Message::NoteOff { .. }) {
                self.synth.message(e.message, bank);
            }
            self.next = self.seq.next_event()?;
        }
        self.pos = to;
        Ok(())
    }
    pub fn finished(&self) -> bool {
        self.pos >= self.duration_samples() || self.failed
    }
    pub fn reset(&mut self) -> Result<(), MidiError> {
        self.seq.rewind()?;
        self.next = self.seq.next_event()?;
        self.synth.reset();
        self.pos = 0;
        self.failed = false;
        self.released = false;
        Ok(())
    }
    fn prepare(&mut self, bank: &mut impl Bank) -> Result<(), MidiError> {
        if self.looping && self.next.is_none() && self.pos >= self.end {
            self.synth.all_notes_off();
            self.seq.rewind()?;
            self.next = self.seq.next_event()?;
            self.pos = 0;
        }
        while let Some(e) = self.next {
            if e.sample > self.pos {
                break;
            }
            self.synth.message(e.message, bank);
            self.next = self.seq.next_event()?;
        }
        if self.next.is_none() && !self.released && !self.looping && self.pos >= self.end {
            self.synth.all_notes_off();
            self.released = true;
        }
        Ok(())
    }
    // A block ends at the next event or at the release/tail boundary.
    // All events still execute at exactly their original sample position.
    fn block_len(&mut self, capacity: usize, bank: &mut impl Bank) -> Result<usize, MidiError> {
        if self.finished() { return Ok(0); }
        if let Err(e) = self.prepare(bank) {
            self.failed = true;
            return Err(e);
        }
        let boundary = match self.next {
            Some(e) => e.sample.min(self.duration_samples()),
            None if !self.released => self.end,
            None => self.duration_samples(),
        };
        Ok((boundary - self.pos).min(capacity as u64) as usize)
    }
    // Identical two-stage integer rounding; only the last 10 ms need a fade.
    fn scale_block<const C: usize>(&self, out: &mut [[i16; C]]) {
        if self.volume != 100 {
            for frame in out.iter_mut() {
                for x in frame { *x = (*x as i32 * self.volume as i32 / 100) as i16; }
            }
        }
        let fade = (self.rate() / 100) as u64;
        if self.looping {
            return;
        }
        let start = self.duration_samples() - fade;
        let first = start.saturating_sub(self.pos).min(out.len() as u64) as usize;
        if first < out.len() {
            let mut remaining = (self.duration_samples() - 1 - self.pos - first as u64) as i32;
            for frame in &mut out[first..] {
                for x in frame { *x = (*x as i32 * remaining / fade as i32) as i16; }
                remaining -= 1;
            }
        }
    }
    pub fn render(&mut self, out: &mut [i16], bank: &mut impl Bank) -> Result<usize, MidiError> {
        out.fill(0);
        let mut n = 0;
        while n < out.len() {
            let len = self.block_len(out.len() - n, bank)?;
            if len == 0 { break; }
            let block = &mut out[n..n + len];
            self.synth.render(block, bank.pcm());
            // Single-channel arrays are layout-compatible; safe conversion.
            self.scale_block::<1>(block.as_chunks_mut::<1>().0);
            self.pos += len as u64;
            n += len;
        }
        Ok(n)
    }
    pub fn render_stereo(&mut self, out: &mut [[i16; 2]], bank: &mut impl Bank) -> Result<usize, MidiError> {
        out.fill([0, 0]);
        let mut n = 0;
        while n < out.len() {
            let len = self.block_len(out.len() - n, bank)?;
            if len == 0 { break; }
            let block = &mut out[n..n + len];
            self.synth.render_stereo(block, bank.pcm());
            self.scale_block::<2>(block);
            self.pos += len as u64;
            n += len;
        }
        Ok(n)
    }
}
