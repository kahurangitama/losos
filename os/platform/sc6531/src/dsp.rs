//! The modem's DSP: reset, patch upload through the memory it shares with us, first signs of life. Polled, every wait bounded.
//!
//! The order is the stock firmware's (docs/GSM.md, E-011). Nothing here gives the DSP a sound command or lets it write
//! to the audio codec, and [`session`] leaves it in reset. Only [`Requests`] and [`attach`] transmit.
use crate::hw::{delay_ms, millis, rd, set, wr};
use crate::task::rest;
use sc_gsm::register::{Access, Why};
use sc_gsm::rr::{self, Answer, Hop};
use sc_gsm::system::Common;
use sc_gsm::{register, uplink};
use sc_hal::dsp::{DspProbe, DspState};

pub mod attach;
pub mod service;
pub mod line;
mod packet;
#[cfg(feature = "ram-trial")]
pub(crate) use packet::trace_word;
pub use packet::online;
mod voice;

const PATCH_LEN: usize = include_bytes!(concat!(env!("OUT_DIR"), "/dsp_patch.bin")).len();
#[link_section = ".rodata.once"]
static PATCH: [u8; PATCH_LEN] = *include_bytes!(concat!(env!("OUT_DIR"), "/dsp_patch.bin"));

/// Shared memory, 16-bit accesses only.
const SHARED: usize = 0x3000_0000;
const WORDS: usize = 0x800;
/// While the boot ROM runs: our flags, its flags, the block's place and length in words, its data.
const OURS: usize = 0;
const THEIRS: usize = 1;
const PLACE: usize = 2;
const LENGTH: usize = 3;
const DATA: usize = 4;
/// Our flags.
const READY: u16 = 1;
const BLOCK: u16 = 2;
const GO_ON: u16 = 4;
const END: u16 = 8;
const BLOCK_WORDS: usize = 0x400;

/// Once the patch runs (word numbers): queues of 8 records of 5 words with the last written and last read record behind them,
/// commands from us and events from the DSP; the data that goes with a set-up command.
const COMMANDS: usize = 0x33c / 2;
const COMMAND_IN: usize = 0x38c / 2;
const COMMAND_OUT: usize = 0x38e / 2;
const EVENTS: usize = 0x390 / 2;
const EVENT_IN: usize = 0x3e0 / 2;
const EVENT_OUT: usize = 0x3e2 / 2;
const SETUP_DATA: usize = 0x6f6 / 2;
const SETUP_WORDS: usize = 0x280;
/// Two buffers of 160 samples the DSP plays from (stock 0x37be2). The set-up tables run over them, so what is left of those must go:
/// it was the tone with noise in calls.
const SOUND_OUT: usize = 0x976 / 2;
const SOUND_WORDS: usize = 320;
/// The voice of a call goes through us in four buffers of 160 samples: what the DSP sends (at `SETUP_DATA`), what the microphone gave,
/// what the DSP plays (`SOUND_OUT`), what the other side said; behind them the counts of the first and the third. It asks with this event,
/// stock answers every second one (0x57d7c, 0x5fd52, 0x5fd70).
const VOICE: u16 = 0x14;
const VOICE_WORDS: usize = 160;
const VOICE_COUNTS: usize = 0xbf6 / 2;
/// A message id, its value, "taken" from us, and a word the stock sets to 0x8181 before the first command.
const MESSAGE: usize = 0x7f8;
/// A ring of 7 the DSP adds to while it receives blocks and reports with event 0x27; it stops with error 0x1900 when the ring is full.
const EXTRA: u16 = 0x27;
const EXTRA_IN: usize = 0x7de;
const EXTRA_OUT: usize = 0x7df;
const TAKEN: usize = 0x7fa;
const CONTROL: usize = 0x7f0;
const HELLO: usize = 0x7ff;
/// Set-up commands: a part of the ROM fix table, the end of the set-up; and the event that confirms one.
const FIXES: u16 = 0;
const SETUP_END: u16 = 16;
const CONFIRMED: u16 = 15;

/// The frame queue: 26 records of 11 words, one per TDMA frame, 3 more words for each in a second area, last written and
/// last read record. Stock 0x3645c.
const FRAMES: usize = 0;
const FRAMES_MORE: usize = 0xeea / 2;
const FRAME_IN: usize = 0x23c / 2;
const FRAME_OUT: usize = 0x23e / 2;
const FRAME_SLOTS: u16 = 26;
/// Record kinds: do nothing for one frame, for a number of frames. Neither uses the radio.
const IDLE: u16 = 0;
const SKIP: u16 = 1;
/// Look for the synchronisation bursts of one channel for `SEARCH_FRAMES` frames and decode them. Stock 0x593b8.
const SEARCH: u16 = 9;
const SEARCH_FRAMES: u16 = 26;
/// Decode the synchronisation burst of a cell whose timing is known, one frame. Stock 0x591e6.
const CHECK: u16 = 10;
/// Decoded bursts, 6 of 36 words, last written and last read. Stock 0x36862.
const BURSTS: usize = 0x40c / 2;
const BURST_IN: usize = 0x5bc / 2;
const BURST_OUT: usize = 0x5be / 2;
const BURST_SLOTS: u16 = 6;
/// Kind of a decoded synchronisation burst.
const SYNC: u16 = 1;
/// A block on a normal channel, one record for each of its four bursts; type and answer kind of the broadcast channel.
const NORMAL: u16 = 2;
const BROADCAST: u16 = 7;
/// Broadcast blocks can be asked for as these: the coding is the same. The last names
/// timeslot 1, where the broadcast is not; what is there is not looked at.
const KINDS: [u16; 4] = [BROADCAST, 5, 3, 5];
/// Frames in which every block is read, then frames in which only the broadcast and one phone's paging blocks are.
const ALL_FRAMES: u32 = 440;
const STAY_FRAMES: u32 = 2600;
const HYPERFRAME: u32 = 0x29_7000;
/// Highest gain setting the stock uses.
const GAIN_MAX: u16 = 45;
/// How far below the measured level to receive: 4 to 12 below reads every block, 4 above hardly any (docs/GSM.md E-030).
const GAIN_BELOW: u16 = 8;
/// Measure the level of up to 6 channels.
const MEASURE: u16 = 11;
/// Answers: channel, level * 16, unknown, state (1 = good, 2 = too strong for the gain used, 3 = too weak; then the value
/// is that gain, not a level).
const LEVELS: usize = 0x5c0 / 2;
const LEVEL_IN: usize = 0x6b0 / 2;
const LEVEL_OUT: usize = 0x6b2 / 2;
const LEVEL_SLOTS: u16 = 30;
/// The DSP's channel numbers: 1-124 GSM 900, 125-498 DCS 1800 (512-885), 499-547 E-GSM (975-1023). Stock 0x5fdd4.
const CHANNELS: usize = 547;
/// Supply of the radio part: bit 0 = off. Read only here.
const LDO_RF: u32 = 0x8200_149c;
/// In a record's first word: tell us when it is reached.
const TELL: u16 = 0x8200;
/// Commands (first word) the stock gives before the first frame: meaning unknown, start the frames.
const BEFORE_START: u16 = 47;
const START: u16 = 1;

/// The phone's fixed NV: records of id, length, data, each at a multiple of 4. Read only, it holds the calibration and the IMEI.
const NV: usize = 0x003b_0004;
const NV_END: usize = 0x003b_7c00;
/// Set-up commands 1 and 3-15 in the stock's order: id, NV record, place in it, length, and the byte of NV record 3 that must
/// not be 0 for it to be sent (0 = always sent). Stock 0x3776c.
const TABLES: [(u16, u16, usize, usize, usize); 14] = [
    (1, 1, 0, 0x3f4, 0),
    (3, 2, 2, 0x7e, 0),
    (4, 2, 0x80, 0x318, 0x2a),
    (5, 2, 0x618, 0x318, 0x2c),
    (6, 2, 0xbb0, 0x318, 0x2d),
    (7, 2, 0x1148, 0x318, 0x2e),
    (8, 2, 0x302, 0x46, 0),
    (9, 2, 0x89a, 0x96, 0),
    (10, 2, 0xe32, 0x78, 0),
    (11, 2, 0x13ca, 0x32, 0),
    (12, 2, 0x398, 0x280, 0),
    (13, 2, 0x930, 0x280, 0),
    (14, 2, 0xec8, 0x280, 0),
    (15, 2, 0x1460, 0x280, 0),
];

const RST_SET: usize = 0x8b00_1068;
const RST_CLR: usize = 0x8b00_2068;
const RST_DSP: u32 = 1 << 16;
/// Signals between the processors: status (bits 2 and 3 come from the DSP), and clear.
const SIGNALS: usize = 0x8b00_0140;
const SIGNAL_CLEAR: usize = 0x8b00_0160;
/// Written to `SIGNAL_CLEAR`: wake the DSP.
const TO_DSP: u32 = 1;
const FROM_DSP: u32 = 0xc;
/// Boot vector (bits 15:0), use it (bit 16).
const BOOT: usize = 0x8b00_01a0;
const BOOT_ON: u32 = 1 << 16;
/// Boot mode in bits 7:3.
const MODE: usize = 0x8b00_01c0;

fn get(i: usize) -> u16 {
    unsafe { core::ptr::read_volatile((SHARED + i * 2) as *const u16) }
}
fn put(i: usize, v: u16) {
    unsafe { core::ptr::write_volatile((SHARED + i * 2) as *mut u16, v) }
}
/// See `Net::sound`: 160 samples each, two to and two from the DSP.
pub fn shared_sound() -> [u16; 4] {
    let max = |at: usize| (at..at + SOUND_WORDS).map(|i| (get(i) as i16).unsigned_abs()).max().unwrap_or(0);
    [max(SOUND_OUT), max(SETUP_DATA), get(0x6f0 / 2), get(0x6ee / 2)]
}
fn until(ms: u32, mut done: impl FnMut() -> bool) -> bool {
    let t = millis();
    while !done() {
        let gone = millis().wrapping_sub(t);
        if gone > ms {
            return done();
        }
        if gone > 0 {
            rest();
        }
    }
    true
}
/// Writes pass through a queue the DSP can hold up, so wait until the word reads back.
fn put_sure(i: usize, v: u16) -> bool {
    until(20, || {
        put(i, v);
        get(i) == v
    })
}
fn boot_mode(m: u32) {
    wr(MODE, rd(MODE) & !0xf8 | m << 3);
}
fn hold() {
    wr(RST_SET, RST_DSP);
}

/// Hand the patch to the boot ROM; false = it stopped at `p.block`.
fn upload(p: &mut DspProbe) -> bool {
    let last = PATCH.len().div_ceil(BLOCK_WORDS * 2) - 1;
    for (n, block) in PATCH.chunks(BLOCK_WORDS * 2).enumerate() {
        p.block = n as u8;
        if !put_sure(PLACE, (n * BLOCK_WORDS) as u16) || !put_sure(LENGTH, (block.len() / 2) as u16) {
            return false;
        }
        for (i, w) in block.chunks_exact(2).enumerate() {
            put(DATA + i, u16::from_le_bytes([w[0], w[1]]));
        }
        if !put_sure(OURS, READY | BLOCK) || !until(100, || get(THEIRS) & 2 != 0) {
            return false;
        }
        if !put_sure(OURS, READY) || !put_sure(OURS, READY | GO_ON) || !until(100, || get(THEIRS) & 4 != 0) {
            return false;
        }
        if !until(100, || rd(SIGNALS) & 4 != 0) {
            return false;
        }
        wr(SIGNAL_CLEAR, 4);
        wr(SIGNAL_CLEAR, 8);
        if !put_sure(OURS, READY) {
            return false;
        }
    }
    p.block = last as u8 + 1;
    put_sure(OURS, END)
}

fn start(p: &mut DspProbe) -> DspState {
    if PATCH.is_empty() {
        return DspState::NoImage;
    }
    hold();
    delay_ms(1);
    (0..WORDS).for_each(|i| put(i, 0));
    if !put_sure(OURS, READY) {
        return DspState::NoMemory;
    }
    boot_mode(4);
    wr(BOOT, rd(BOOT) & !0xffff | 0xa800);
    set(BOOT, BOOT_ON);
    delay_ms(1);
    if !put_sure(OURS, READY) {
        return DspState::NoMemory;
    }
    wr(RST_CLR, RST_DSP);
    wr(SIGNAL_CLEAR, 4);
    let t = millis();
    if !until(200, || get(THEIRS) & 1 != 0) {
        return DspState::NoBoot;
    }
    if !upload(p) {
        return DspState::Stopped;
    }
    p.load_ms = millis().wrapping_sub(t);
    boot_mode(0);
    wr(BOOT, rd(BOOT) & !BOOT_ON);
    hold();
    delay_ms(1);
    wr(RST_CLR, RST_DSP);
    DspState::Started
}

/// Start the DSP, set it up, let it count frames for a moment, put it back into reset.
pub fn probe(ask: bool) -> DspProbe {
    session(|p| {
        // first, so that all that follows shows that the DSP still works
        voice::check(p);
        let mut strongest = p.strongest;
        levels(p, &mut strongest);
        search(p, ask);
    })
}

/// Start the DSP, set it up, start the frames; when all that worked run `body`; put the DSP back into reset.
fn session(body: impl FnOnce(&mut DspProbe)) -> DspProbe {
    let mut p = DspProbe::default();
    if crate::audio::speaker_enabled() {
        p.state = DspState::SpeakerOn;
        return p;
    }
    p.state = start(&mut p);
    p.words = [get(OURS), get(THEIRS)];
    p.regs = [rd(BOOT), rd(MODE), rd(SIGNALS)];
    if p.state == DspState::Started {
        listen(&mut p, body);
    }
    if p.state != DspState::NoImage {
        hold();
        wr(BOOT, rd(BOOT) & !BOOT_ON);
        boot_mode(0);
        wr(SIGNAL_CLEAR, FROM_DSP);
    }
    p
}

/// The next event, if there is one.
fn event() -> Option<[u16; 5]> {
    if rd(SIGNALS) & FROM_DSP != 0 {
        wr(SIGNAL_CLEAR, FROM_DSP);
        put(TAKEN, 1);
    }
    let last = get(EVENT_OUT);
    if get(EVENT_IN) == last {
        return None;
    }
    let next = (last + 1) & 7;
    let e = core::array::from_fn(|i| get(EVENTS + next as usize * 5 + i));
    put_sure(EVENT_OUT, next);
    // the stock drops the entries too (0x57ee8)
    if e[0] & 0xff == EXTRA {
        put_sure(EXTRA_OUT, get(EXTRA_IN));
    }
    Some(e)
}

/// Give a set-up command; its data is already in place.
fn command(id: u16, words: u16) -> bool {
    send([0, id, words, 0, 0])
}
fn send(c: [u16; 5]) -> bool {
    let next = (get(COMMAND_IN) + 1) & 7;
    c.into_iter().enumerate().for_each(|(i, w)| put(COMMANDS + next as usize * 5 + i, w));
    if get(COMMAND_OUT) == next || !put_sure(COMMAND_IN, next) {
        return false;
    }
    wr(SIGNAL_CLEAR, TO_DSP);
    true
}

/// Wait until the DSP confirms the set-up command `id`.
fn confirmed(p: &mut DspProbe, id: u16) -> bool {
    let t = millis();
    while millis().wrapping_sub(t) < 100 {
        match event() {
            Some([CONFIRMED, i, ..]) if i == id => return true,
            Some(e) => note(p, e),
            None if millis() != t => rest(),
            None => {}
        }
    }
    false
}
fn note(p: &mut DspProbe, e: [u16; 5]) {
    if let Some(m) = p.first.get_mut(p.events as usize) {
        *m = (e[0], e[1]);
    }
    p.events += 1;
}

/// The table of ROM fixes at the end of the patch, behind the marker 5a5a a5a5: parts of (length, address and data).
fn fixes() -> &'static [u8] {
    let at = PATCH.windows(4).position(|w| w == [0x5a, 0x5a, 0xa5, 0xa5]);
    at.map_or(&[], |i| &PATCH[i + 4..])
}

/// A record of the fixed NV.
fn nv(id: u16) -> Option<&'static [u8]> {
    let mut at = NV;
    while at + 4 <= NV_END {
        let head = rd(at);
        let (i, len) = (head as u16, (head >> 16) as usize);
        if i == 0xffff || len == 0 || at + 4 + len > NV_END {
            return None;
        }
        if i == id {
            // the flash is mapped at 0 and nothing writes this part of it
            return Some(unsafe { core::slice::from_raw_parts((at + 4) as *const u8, len) });
        }
        at = (at + 4 + len + 3) & !3;
    }
    None
}

/// Put the data of a set-up command in place.
fn data(bytes: &[u8]) {
    bytes.chunks_exact(2).enumerate().for_each(|(i, w)| put(SETUP_DATA + i, u16::from_le_bytes([w[0], w[1]])));
}

/// Send the calibration tables; false when one is missing or not confirmed.
fn calibrate(p: &mut DspProbe) -> bool {
    let Some(used) = nv(3) else { return false };
    for (id, record, at, len, flag) in TABLES {
        if flag != 0 && used.get(flag).is_none_or(|&f| f == 0) {
            continue;
        }
        p.tables.0 += 1;
        let Some(bytes) = nv(record).and_then(|r| r.get(at..at + len)) else { return false };
        data(bytes);
        if !command(id, 0) || !confirmed(p, id) {
            return false;
        }
        p.tables.1 += 1;
    }
    true
}

/// End a set-up. Never confirmed, the stock marks it done itself: look whether the DSP took it from the queue.
fn end_setup() -> bool {
    command(SETUP_END, 0) && until(100, || get(COMMAND_OUT) == get(COMMAND_IN))
}

/// The three gains the levels are measured with, most sensitive first. Stock 0x57738.
fn gains() -> Option<[u8; 3]> {
    let r = nv(1)?;
    let g = [r.get(0x58)? / 2, r.get(0x5a)? / 2, r.get(0x5c)? / 2];
    Some(if g[0] > 45 || g[1] > 45 { [0, 15, 30] } else { g })
}

/// The gain to measure with again after an answer with this `state`; None = no other. Stock 0x6657c.
fn other_gain(gains: &[u8; 3], used: u8, state: u16) -> Option<u8> {
    let at = gains.iter().position(|&g| g == used).unwrap_or(1);
    match state {
        2 => gains.get(at + 1).copied(),
        3 => at.checked_sub(1).map(|i| gains[i]),
        _ => None,
    }
}

/// The next answer of a level measurement.
fn level_answer() -> Option<[u16; 4]> {
    if get(LEVEL_IN) == get(LEVEL_OUT) {
        return None;
    }
    let next = (get(LEVEL_OUT) + 1) % LEVEL_SLOTS;
    let answer = core::array::from_fn(|i| get(LEVELS + next as usize * 4 + i));
    put_sure(LEVEL_OUT, next).then_some(answer)
}

/// How strong each channel is; the strongest go to `strongest`, in order. Receives only. Stock 0x58146 (request), 0x3626a and 0x6657c (answers).
fn levels(p: &mut DspProbe, strongest: &mut [(u16, u16)]) {
    const NONE: u16 = 0xffff;
    p.radio_power = crate::hw::adi_read(LDO_RF);
    let Some(gains) = gains() else { return };
    let mut gain = [gains[1]; CHANNELS + 1];
    let mut level = [NONE; CHANNELS + 1];
    let (mut at, mut pass, mut rest) = (1, 0, 0);
    let mut number = p.frame_next;
    let t = millis();
    while pass < 3 && millis().wrapping_sub(t) < 3000 {
        if let Some(e) = event() {
            note(p, e);
        }
        while let Some([channel, value, _, state]) = level_answer() {
            p.answers[(state as usize).min(3)] += 1;
            let c = channel as usize;
            if !(1..=CHANNELS).contains(&c) {
                continue;
            }
            match other_gain(&gains, gain[c], state) {
                Some(g) => gain[c] = g,
                None if state == 1 => level[c] = value,
                // nothing there, or too strong for any
                None => level[c] = if state == 3 { 0 } else { (gain[c] as u16) << 4 },
            }
        }
        if queued() >= 4 {
            crate::task::rest();
            continue;
        }
        let mut wanted = [NONE; 6];
        for w in &mut wanted {
            while at <= CHANNELS && level[at] != NONE {
                at += 1;
            }
            if at <= CHANNELS {
                *w = (gain[at] as u16) << 10 | at as u16;
                at += 1;
            }
        }
        if wanted[0] != NONE {
            queue_channels(MEASURE, number, 0, &wanted);
        } else {
            // let the last answers arrive before the next pass
            queue(IDLE, number, 0);
            rest += 1;
            if rest == 10 {
                (at, rest, pass) = (1, 0, pass + 1);
            }
        }
        number += 1;
    }
    for c in 1..=CHANNELS {
        if level[c] == NONE {
            continue;
        }
        p.measured += 1;
        let mut new = (c as u16, level[c]);
        for s in strongest.iter_mut() {
            if s.0 == 0 || new.1 > s.1 {
                core::mem::swap(s, &mut new);
            }
        }
        p.weakest = if p.measured == 1 { level[c] } else { p.weakest.min(level[c]) };
    }
    p.strongest.iter_mut().zip(strongest.iter()).for_each(|(to, from)| *to = *from);
    p.frame_next = number;
}

/// Look for a cell on each of the strongest channels. Receives only. Stock 0x50ab4 (request), 0x50ef2 and 0x52210 (answer).
fn search(p: &mut DspProbe, ask: bool) {
    let mut number = p.frame_next;
    p.events = 0;
    p.first = Default::default();
    for (channel, level) in p.strongest {
        if channel == 0 {
            break;
        }
        let radio = tune(channel, level);
        if let Some(w) = look(p, &mut number, radio, 2) {
            if p.system[2][2] == 0 {
                number = broadcast(p, number, radio, &w, ask);
            }
        }
    }
    p.frame_next = number;
}

/// A channel and the gain that fits its level, as frame records want them.
fn tune(channel: u16, level: u16) -> u16 {
    ((level + 8) >> 4).saturating_sub(GAIN_BELOW).min(GAIN_MAX) << 10 | channel
}

/// Look for the synchronisation bursts of one channel, `tries` times at most. Returns the decoded one.
fn look(p: &mut DspProbe, number: &mut u32, radio: u16, tries: u8) -> Option<[u16; 11]> {
    look_as(p, number, radio, tries, 0)
}

/// The same with word 5, which the stock sets to 1 for some searches (0x593b8); its meaning is unknown.
fn look_as(p: &mut DspProbe, number: &mut u32, radio: u16, tries: u8, word5: u16) -> Option<[u16; 11]> {
    for _ in 0..tries {
        // the number is the frame the record ends in
        let end = *number + SEARCH_FRAMES as u32 - 1;
        let mut r = record(SEARCH, end, SEARCH_FRAMES);
        r[1] |= 0x10;
        r[4] = 0xff;
        r[5] = word5;
        r[6] = radio;
        r[10] = 0x3ff;
        let t = millis();
        while !push(&r, &[0xffff; 3]) {
            if millis().wrapping_sub(t) > 200 {
                return None;
            }
            rest();
        }
        *number = end + 1;
        p.searches += 1;
        let mut idle = 0;
        let mut found = None;
        while idle < 12 && millis().wrapping_sub(t) < 400 {
            if let Some(e) = event() {
                note(p, e);
            }
            if let Some(w) = burst::<11>() {
                p.bursts += 1;
                if p.bursts == 1 {
                    p.burst = w;
                }
                if w[0] == SYNC && w[1] == 0 {
                    found = Some(w);
                    if p.found == 0 {
                        p.burst = w;
                    }
                    if let Some(c) = p.cells.get_mut(p.found as usize) {
                        *c = (radio & 0x3ff, [w[9], w[10]]);
                    }
                    p.found += 1;
                }
            }
            if queued() < 4 {
                queue(IDLE, *number, 0);
                *number += 1;
                idle += 1;
            } else {
                rest();
            }
        }
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Records the DSP has not taken yet.
fn queued() -> u16 {
    (get(FRAME_IN) + FRAME_SLOTS - get(FRAME_OUT)) % FRAME_SLOTS
}

/// The first words of the next decoded burst or block, if there is one.
fn burst<const N: usize>() -> Option<[u16; N]> {
    if get(BURST_IN) == get(BURST_OUT) {
        return None;
    }
    let next = (get(BURST_OUT) + 1) % BURST_SLOTS;
    let w = core::array::from_fn(|i| get(BURSTS + next as usize * 36 + i));
    put_sure(BURST_OUT, next).then_some(w)
}

/// Frames to add to our count to get the network's, from a decoded sync burst. Stock 0x67f96 and 0x560c4.
fn network_offset(w: &[u16; 11]) -> u32 {
    let [b0, b1] = w[9].to_be_bytes().map(u32::from);
    let [b2, b3] = w[10].to_be_bytes().map(u32::from);
    let t1 = (b0 & 3) << 9 | b1 << 1 | b2 >> 7;
    let t2 = (b2 & 0x7f) >> 2;
    let t3 = ((b2 & 3) << 1 | b3 & 1) * 10 + 1;
    let network = 51 * ((t3 + 52 - t2) % 26) + t3 + 1326 * t1;
    let ours = w[2] as u32 | (w[3] as u32 & 0xff) << 16;
    let [length, left] = w[4].to_be_bytes().map(u32::from);
    (network + 2 * HYPERFRAME + length - ours - left) % HYPERFRAME
}

/// Where a block of the common channels is counted in `DspProbe::common` (GSM 04.08, 9.1.18-9.1.25).
fn common(good: bool, block: &[u8; 23]) -> usize {
    match block[2] {
        _ if !good => 1,
        // type 1 whose one identity has no digits
        0x21 if block[4] == 1 && block[5] & 7 == 0 => 2,
        0x21 | 0x22 | 0x24 => 3,
        0x39 | 0x3a | 0x3f => 4,
        _ => 5,
    }
}

/// Read the broadcast and the common channels of the cell just found for two seconds, then stay on it as a phone
/// at rest does for twelve; or, with `ask`, keep reading everything and send channel requests. Stock 0x594de. Returns
/// the next frame number.
fn broadcast(p: &mut DspProbe, mut number: u32, radio: u16, sync: &[u16; 11], ask: bool) -> u32 {
    let offset = network_offset(sync);
    let mut r = record(NORMAL, 0, 0);
    // the training sequence is the low half of the cell's colour code
    r[4] = (sync[9] >> 10 & 7) << 8;
    r[6] = radio;
    r[10] = 0x1ff;
    let start = number;
    let end = number + ALL_FRAMES + if ask { ASK_FRAMES } else { STAY_FRAMES };
    let mut requests = None;
    p.events = 0;
    p.first = Default::default();
    p.blocks_asked = 0;
    p.blocks = (0, 0);
    p.system = Default::default();
    p.common = [0; 6];
    p.stay = Default::default();
    p.drift = 0;
    p.kinds = Default::default();
    p.paging = (0, 0, 0);
    p.checks = (0, 0);
    let t = millis();
    let mut part = 4;
    let mut kind = 0;
    let mut check = 0;
    let mut paging = None;
    while number < end && millis().wrapping_sub(t) < 16_000 {
        if crate::watchdog::enabled() {
            crate::watchdog::feed();
        }
        if let Some(e) = event() {
            note(p, e);
        }
        if get(BURST_IN) != get(BURST_OUT) {
            let next = (get(BURST_OUT) + 1) % BURST_SLOTS;
            let w: [u16; 21] = core::array::from_fn(|i| get(BURSTS + next as usize * 36 + i));
            if !put_sure(BURST_OUT, next) {
                break;
            }
            if w[0] == SYNC {
                p.checks.0 += 1;
                if w[1] == 0 {
                    p.checks.1 += 1;
                    p.drift = w[7].wrapping_sub(sync[7]) as i16;
                }
                continue;
            }
            let good = KINDS.contains(&w[0]) && w[1] == 0;
            let block: [u8; 23] = core::array::from_fn(|i| w[9 + i / 2].to_be_bytes()[i % 2]);
            // the answer carries the number of the block's last frame
            let last_ours = w[2] as u32 | (w[3] as u32 & 0xff) << 16;
            let last = (last_ours + offset) % HYPERFRAME;
            if let Some(q) = requests.as_ref().filter(|_| good) {
                Requests::answer(q, p, &block);
            }
            if last_ours >= start + ALL_FRAMES {
                if last % 51 == 5 && !ask {
                    let i = (last / 51 % 4) as usize;
                    p.kinds[i].1 += (good && w[0] == KINDS[i]) as u16;
                    if i == 3 {
                        continue;
                    }
                }
                let count = if good { &mut p.stay.0 } else { &mut p.stay.1 };
                *count += 1;
            }
            if last % 51 != 5 {
                p.common[common(good, &block)] += 1;
            } else if good {
                p.blocks.0 += 1;
                // System Information 1-4 have message types 0x19-0x1c
                if let Some(s) = block[2].checked_sub(0x19).and_then(|i| p.system.get_mut(i as usize)) {
                    *s = block;
                }
            } else {
                p.blocks.1 += 1;
            }
        }
        if (get(FRAME_IN) + FRAME_SLOTS - get(FRAME_OUT)) % FRAME_SLOTS >= 4 {
            continue;
        }
        // blocks start at 2 (broadcast), 6, 12, 16, 22 ... 46 (common); between them are the synchronisation bursts
        let frame = (number + offset) % HYPERFRAME;
        let place = frame % 51;
        if number == start + ALL_FRAMES {
            // no card yet: the block of a subscriber number that ends in 000
            paging = Common::from_type3(&p.system[2]).map(|c| c.paging(0));
            p.paging = paging.map_or((0, 0, 0), |g| (g.frame, g.multiframe, g.period));
            requests = Access::from_type3(&p.system[2]).filter(|a| ask && a.allows(0x3ff) && a.closed & 0x3ff == 0).map(|a| Requests::new(a, ASK_LEVELS, Why::Register, ASK_LIMIT));
        }
        let wanted = ask || number < start + ALL_FRAMES || place == 2 || paging.is_some_and(|g| g.starts(frame));
        if part == 4 && matches!(place % 10, 2 | 6) && wanted {
            part = 0;
            kind = 0;
            if place == 2 && number >= start + ALL_FRAMES && !ask {
                kind = (frame / 51 % 4) as usize;
                p.kinds[kind].0 += 1;
            }
            if place == 2 {
                p.blocks_asked += 1;
            } else {
                p.common[0] += 1;
            }
        }
        if part == 4 && place == 11 && number >= start + ALL_FRAMES && number >= check {
            check = number + 204;
            let mut c = record(CHECK, number, 0);
            c[1] |= SYNC << 4;
            c[4] = 0xff;
            c[6] = radio;
            c[10] = 0x1ff;
            push(&c, &[0xffff; 3]);
        } else if part < 4 {
            r[1] = ((number >> 16) as u16) << 9 | KINDS[kind] << 4 | part;
            r[3] = if kind == 3 { 0x100 } else { 0 };
            r[2] = number as u16;
            push(&r, &[0xffff; 3]);
            part += 1;
        } else if let Some(q) = requests.as_mut().filter(|q| place == 20 && number >= q.next && p.asked.answered == 0) {
            if !q.send(p, number, frame, radio & 0x3ff, sync) {
                queue(IDLE, number, 0);
            }
        } else {
            queue(IDLE, number, 0);
        }
        number += 1;
    }
    number
}

/// Requests in one start of the phone, however often the test is run, and the frames between two.
const ASK_LIMIT: u8 = 5;
const ASK_EVERY: u32 = 220;
const ASK_FRAMES: u32 = ASK_LIMIT as u32 * 255 + 450;
static mut ASKED: u8 = 0;
/// Power levels from the weakest up; each is held to what the cell and a hand phone allow. At 900 they are 5 higher.
const ASK_LEVELS: [u8; ASK_LIMIT as usize] = [15, 10, 6, 3, 0];
/// Data to send, 4 entries, last written and last read. Stock 0x36630.
const SENDS: usize = 0x240 / 2;
const SEND_IN: usize = 0x338 / 2;
const SEND_OUT: usize = 0x33a / 2;
/// Set when the fourth entry fills the ring of a packet channel, for "in" is "out" then as in an empty one; the DSP takes it back.
const SEND_FULL: usize = 0xf86 / 2;
/// Two places for a new power level. Stock 0x36a90.
const POWER: usize = 0x3ec / 2;
/// Command: the strongest level allowed at 900, 1800, 1900 and 850.
const POWER_LIMIT: u16 = 0x1d;

/// Channel requests with rising power until the network answers one. **This transmits.** Stock 0x58822.
struct Requests {
    access: Access,
    /// Power level of each at 1800 MHz; at 900 MHz five more.
    levels: [u8; ASK_LIMIT as usize],
    why: Why,
    /// Requests of all kinds after which there are no more until the phone restarts.
    cap: u8,
    next: u32,
    /// Byte and network frame of each.
    sent: [(u8, u32); ASK_LIMIT as usize],
}

impl Requests {
    fn new(access: Access, levels: [u8; ASK_LIMIT as usize], why: Why, cap: u8) -> Self {
        Requests { access, levels, why, cap, next: 0, sent: [(0, 0); ASK_LIMIT as usize] }
    }
    /// Send one in the frame that is `ours` to the DSP; false = nothing was queued.
    fn send(&mut self, p: &mut DspProbe, ours: u32, frame: u32, radio: u16, sync: &[u16; 11]) -> bool {
        let i = p.asked.sent as usize;
        let Some(&step) = self.levels.get(i) else { return false };
        // counted before anything else, so that no failure leads to more
        // SAFETY: one thread, never touched by an interrupt
        let before = unsafe { ASKED };
        if before >= self.cap || crate::audio::speaker_enabled() {
            return false;
        }
        unsafe { ASKED = before + 1 };
        self.next = ours + ASK_EVERY;
        let (arfcn, step) = match radio {
            125..=498 => (radio + 387, step),
            _ => (radio, step + 5),
        };
        let level = uplink::level(arfcn, self.access.power, step);
        if i == 0 && !send([POWER_LIMIT, 5, 0, 0, 5]) {
            return false;
        }
        let place = (i as u8 + 1) & 1;
        if (get(SEND_IN) + 1) & 3 == get(SEND_OUT) || !put_sure(POWER + place as usize, level as u16) {
            return false;
        }
        let byte = register::request_byte(self.why, self.access.fine, millis() as u8);
        if !push(&uplink::request_record(ours, radio, 0, 0, Some(place)), &[0xffff; 3]) {
            return false;
        }
        self.sent[i] = (byte, frame);
        p.asked.levels[i] = level;
        p.asked.sent += 1;
        hand_over(&uplink::request((sync[9] >> 10) as u8 & 63, byte));
        true
    }
    /// Look for the answer in a block; the channel, if it gives one.
    fn answer(&self, p: &mut DspProbe, block: &[u8; 23]) -> Option<rr::Channel> {
        if p.asked.answered != 0 {
            return None;
        }
        for (i, &(byte, frame)) in self.sent[..p.asked.sent as usize].iter().enumerate() {
            // the DSP may count the frame differently than we think
            for off in [0, 1, -1, 2, -2, 3, -3] {
                let ours = rr::reference(byte, (frame + HYPERFRAME).wrapping_add_signed(off) % HYPERFRAME);
                let given = match rr::answer(block, ours) {
                    Some(Answer::Channel(c)) => {
                        let arfcn = if let Hop::Fixed(a) = c.hop { a } else { 0 };
                        p.asked.channel = (c.kind, c.slot, arfcn, c.advance);
                        Some(c)
                    }
                    Some(Answer::Wait(s)) => {
                        p.asked.wait = Some(s);
                        None
                    }
                    None => continue,
                };
                (p.asked.answered, p.asked.off) = (i as u8 + 1, off as i8);
                return given;
            }
        }
        None
    }
}

/// Give the DSP data to send; false when its ring is full. Stock 0x36630.
fn hand_over(e: &uplink::Entry) -> bool {
    lay(e) && send(e.command)
}
/// Put data into the ring without telling the DSP yet: one command tells of several (stock 0x7b7dc).
fn lay(e: &uplink::Entry) -> bool {
    let entry = (get(SEND_IN) + 1) & 3;
    entry != get(SEND_OUT) && place(e, entry)
}
/// The same on a packet channel, where the ring takes a fourth entry. Stock 0x375cc.
fn lay_packet(e: &uplink::Entry) -> bool {
    let entry = (get(SEND_IN) + 1) & 3;
    if get(SEND_FULL) != 0 {
        return false;
    }
    if entry == get(SEND_OUT) {
        // not read back: the DSP may be quicker
        put(SEND_FULL, 1);
    }
    place(e, entry)
}
fn place(e: &uplink::Entry, entry: u16) -> bool {
    e.words.iter().enumerate().for_each(|(k, &w)| put(SENDS + entry as usize * uplink::ENTRY + k, w));
    put_sure(SEND_IN, entry)
}

fn listen(p: &mut DspProbe, body: impl FnOnce(&mut DspProbe)) {
    if set_up(p) {
        body(p);
    }
    p.asked.taken = p.asked.sent.saturating_sub((get(SEND_IN).wrapping_sub(get(SEND_OUT)) & 3) as u8);
    p.message = (get(MESSAGE), get(MESSAGE + 1));
}

/// Load the DSP again in the middle of a session; the frames are counted anew from `p.frame_next`.
fn restart(p: &mut DspProbe) -> bool {
    p.state = start(p);
    p.state == DspState::Started && set_up(p)
}

/// Give the started DSP its fixes and tables and start the frames.
fn set_up(p: &mut DspProbe) -> bool {
    delay_ms(1);
    (0..HELLO).filter(|i| !(0x7e0..CONTROL).contains(i)).for_each(|i| put(i, 0));
    put(TAKEN, 1);
    put(HELLO, 0x8181);
    wr(SIGNAL_CLEAR, FROM_DSP);
    let mut rest = fixes();
    let mut ok = !rest.is_empty();
    while ok && rest.len() >= 2 {
        let n = u16::from_le_bytes([rest[0], rest[1]]) as usize;
        if n == 0 || n > SETUP_WORDS || rest.len() < 2 + n * 2 {
            break;
        }
        data(&rest[2..2 + n * 2]);
        rest = &rest[2 + n * 2..];
        p.fixes.0 += 1;
        ok = command(FIXES, n as u16) && confirmed(p, FIXES);
        p.fixes.1 += ok as u8;
    }
    p.ready = ok && rest.is_empty() && end_setup() && calibrate(p) && end_setup();
    if p.ready {
        (0..SOUND_WORDS).for_each(|i| put(SOUND_OUT + i, 0));
        frames(p);
    }
    p.ready
}

/// Queue a frame record without radio work; `number` is the frame it ends in.
fn queue(kind: u16, number: u32, count: u16) -> bool {
    queue_channels(kind, number, count, &[0xffff; 6])
}
/// The same with the channels to measure, each with its gain in bits 15:10; 0xffff = none.
fn queue_channels(kind: u16, number: u32, count: u16, channels: &[u16; 6]) -> bool {
    let mut r = record(kind, number, count);
    r[6..10].copy_from_slice(&channels[..4]);
    push(&r, &[channels[4], channels[5], 0xffff])
}
/// An empty frame record. Stock 0x5810c.
fn record(kind: u16, number: u32, count: u16) -> [u16; 11] {
    [kind, ((number >> 16) as u16) << 9, number as u16, count, 0, 0, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]
}
fn push(r: &[u16; 11], more: &[u16; 3]) -> bool {
    let next = (get(FRAME_IN) + 1) % FRAME_SLOTS;
    if next == get(FRAME_OUT) {
        return false;
    }
    more.iter().enumerate().for_each(|(i, &w)| put(FRAMES_MORE + next as usize * 3 + i, w));
    r.iter().enumerate().for_each(|(i, &w)| put(FRAMES + next as usize * 11 + i, w));
    put_sure(FRAME_IN, next)
}

/// Start the frame count as the stock does (0x3544c) and keep it fed with idle frames for 1.5 s; the radio stays unused.
fn frames(p: &mut DspProbe) {
    const WAIT: u16 = 100;
    let mut number = WAIT as u32 - 1;
    let mut ok = send([BEFORE_START, 1, 0, 0, 0]) && queue(SKIP, number, WAIT);
    for _ in 0..4 {
        number += 1;
        ok = ok && queue(IDLE, number, 0);
    }
    if !ok {
        return;
    }
    put(FRAMES + 2 * 11, get(FRAMES + 2 * 11) | TELL);
    if !send([START, 0, 0, 0, 0]) {
        return;
    }
    let t = millis();
    let mut last = get(FRAME_OUT);
    let mut first_at = 0;
    while millis().wrapping_sub(t) < 700 {
        if let Some(e) = event() {
            note(p, e);
        }
        let out = get(FRAME_OUT);
        if out != last {
            let now = millis().wrapping_sub(t);
            if p.frames == 0 {
                first_at = now;
            }
            p.frames += (out + FRAME_SLOTS - last) % FRAME_SLOTS;
            p.frame_ms = (first_at, now);
            last = out;
        }
        if (get(FRAME_IN) + FRAME_SLOTS - out) % FRAME_SLOTS < 4 {
            number += 1;
            queue(IDLE, number, 0);
        } else {
            rest();
        }
    }
    p.frame_next = number + 1;
}
