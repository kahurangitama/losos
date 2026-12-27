//! What the DSP is told about the sound of a call: how the codec, filters and echo canceller are to work (the maker's "Handset" record
//! of the NV), the loudness, and to begin and end. Stock: `ps.bin` 0x64468 (record), 0x62d07 (loudness), 0x62c1a (on and off),
//! 0x62d5b (microphone). Only the background job is here; it goes one command per turn and never waits.
use super::*;
use crate::audio::voice as codec;

/// NV record 7: modes of 16 bytes name and the data of set-up command 2.
const MODES: u16 = 7;
const MODE_BYTES: usize = 756;
const NAME: &[u8] = b"Handset\0";
const TABLE: u16 = 2;
/// Where the table goes; behind 500 bytes of it the frame records begin, so it goes in two parts.
const TABLE_AT: usize = 0xcf6 / 2;
const PART: usize = 500;
const CONFIRM_MS: u32 = 1000;
/// Between the codec and the first part, and between the commands: a DSP that stops shows at which (docs/GSM.md, E-095).
const PACE_MS: u32 = 100;

#[derive(Default, Clone, Copy, PartialEq)]
enum Step {
    #[default]
    Off,
    /// A part of the table is with the DSP since then.
    Part(usize, u32),
    /// Commands of `begin` given.
    Begin(usize),
    On,
    /// It did not take the table: this call stays silent.
    Failed,
}

#[derive(Default)]
pub(super) struct Voice {
    step: Step,
    volume: u16,
    /// The last thing done, for the pace.
    at: u32,
}

fn table() -> Option<&'static [u8]> {
    nv(MODES)?.chunks_exact(MODE_BYTES).find(|m| m.starts_with(NAME)).map(|m| &m[16..])
}

/// Copy a part in place and announce it.
fn part(n: usize) -> bool {
    let Some(t) = table() else { return false };
    let bytes = if n == 0 { &t[..PART] } else { &t[PART..] };
    bytes.chunks_exact(2).enumerate().for_each(|(i, w)| put(TABLE_AT + i, u16::from_le_bytes([w[0], w[1]])));
    send([0, TABLE, bytes.len() as u16 / 2, n as u16, 0])
}

/// The loudness comes first, so nothing is ever louder than wanted.
fn begin(volume: u16) -> [[u16; 5]; 5] {
    [[0xa, volume, 0, 0, 0], [6, 0, 0, 1, 0], [7, 1, 1, 0, 0], [6, 1, 1, 0, 0], [0x14, 0, 0, 0, 0]]
}
const END: [[u16; 5]; 2] = [[7, 0, 0, 0, 0], [6, 0, 0, 0, 0]];

/// Give the DSP all that a call gives it, without one and with the amplifier off: does it take that and go on?
/// The frames must not stop meanwhile: with an empty queue the DSP sends event 26 all the time and measures nothing afterwards.
pub(super) fn check(p: &mut DspProbe) {
    for n in 0..2 {
        if !part(n) || !wait(p, 1000, |e| e.is_some_and(|e| e[..2] == [CONFIRMED, TABLE])) {
            return;
        }
        p.voice.0 += 1;
    }
    p.vbc[0] = codec::vbc();
    for (n, c) in begin(1).into_iter().chain(END).enumerate() {
        if n == 5 {
            wait(p, 500, |_| false);
            p.vbc[1] = codec::vbc();
        }
        if !send(c) || !wait(p, 100, |_| get(COMMAND_OUT) == get(COMMAND_IN)) {
            break;
        }
        p.voice.1 += 1;
    }
}

/// Keep the frames going until `done` or for `ms`.
fn wait(p: &mut DspProbe, ms: u32, done: impl Fn(Option<[u16; 5]>) -> bool) -> bool {
    let t = millis();
    while millis().wrapping_sub(t) < ms {
        if queued() < 4 {
            queue(IDLE, p.frame_next, 0);
            p.frame_next += 1;
        }
        if done(event()) {
            return true;
        }
    }
    false
}

/// Events `VOICE` since the last exchange.
static mut ASKED: u8 = 0;

/// Pass both voices on, the far one louder if what plays it wants that. In the job.
fn exchange() {
    // SAFETY: only the job comes here.
    let asked = unsafe { &mut *(&raw mut ASKED) };
    *asked += 1;
    let mut loudest = [0; 2];
    if *asked >= 2 {
        *asked = 0;
        for (n, range) in loudest.iter_mut().enumerate() {
            let (mut low, mut high) = (i16::MAX, i16::MIN);
            let to = SETUP_DATA + n * 2 * VOICE_WORDS;
            for i in to..to + VOICE_WORDS {
                let v = get(i + VOICE_WORDS);
                (low, high) = (low.min(v as i16), high.max(v as i16));
                put(i, if n == 1 { sc_gsm::loud::louder(v as i16, codec::boost()) as u16 } else { v });
            }
            *range = high.abs_diff(low);
            let count = VOICE_COUNTS + n * 2;
            put(count, get(count).wrapping_add(1));
        }
    }
    service::exchanged(loudest);
}

impl Voice {
    pub const fn new() -> Self {
        Self { step: Step::Off, volume: 0, at: 0 }
    }

    pub fn heard(&mut self, e: [u16; 5]) {
        if e[0] & 0xff == VOICE {
            exchange();
        }
        if let (Step::Part(n, _), [CONFIRMED, TABLE, ..]) = (self.step, e) {
            self.at = millis();
            self.step = if n == 1 { Step::Begin(0) } else if part(1) { Step::Part(1, millis()) } else { Step::Failed };
        }
    }

    /// `wanted`: the channel carries speech and the call has something to hear. `volume`: 1 = quietest.
    pub fn turn(&mut self, wanted: bool, volume: u16) {
        if !wanted {
            if self.step != Step::Off {
                self.stop();
            }
            return;
        }
        if !codec::ready() {
            self.at = millis();
        }
        let time = millis().wrapping_sub(self.at) >= PACE_MS;
        match self.step {
            Step::Off if time && codec::ready() => self.step = if part(0) { Step::Part(0, millis()) } else { Step::Failed },
            Step::Part(_, t) if millis().wrapping_sub(t) > CONFIRM_MS => self.step = Step::Failed,
            Step::Begin(n) if time => {
                if n == 0 {
                    // the table ran over them; stock 0x37fc6
                    (SETUP_DATA..VOICE_COUNTS + 4).for_each(|i| put(i, 0));
                    service::exchange_anew();
                }
                let c = begin(volume);
                if send(c[n]) {
                    (self.volume, self.at) = (volume, millis());
                    self.step = if n + 1 < c.len() { Step::Begin(n + 1) } else { Step::On };
                }
                codec::speaks(self.step == Step::On);
            }
            Step::On if volume != self.volume && send([0xa, volume, 0, 0, 0]) => self.volume = volume,
            _ => {}
        }
        service::voice(match self.step {
            Step::Off => if codec::ready() { 5 } else if codec::active() { 6 } else { 0 },
            Step::Part(n, _) => 1 + n as u8,
            Step::Begin(n) => 10 + n as u8,
            Step::On => 4,
            Step::Failed => 9,
        });
    }

    /// Also needed however the connection ends.
    pub fn stop(&mut self) {
        codec::speaks(false);
        if matches!(self.step, Step::Begin(_) | Step::On) {
            for c in END {
                let t = millis();
                while !send(c) && millis().wrapping_sub(t) < 20 {}
            }
        }
        self.step = Step::Off;
    }
}
