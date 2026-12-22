//! The modem's DSP: reset, patch upload through the memory it shares with us, first signs of life. Polled, every wait bounded.
//!
//! The order is the stock firmware's (docs/GSM.md, E-011). Nothing here powers the radio, gives
//! the DSP a radio or sound command or lets it write to the audio codec, and [`probe`] leaves it in reset.
use crate::hw::{delay_ms, millis, rd, set, wr};
use sc_hal::dsp::{DspProbe, DspState};

static PATCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dsp_patch.bin"));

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
/// A message id, its value, "taken" from us, and a word the stock sets to 0x8181 before the first command.
const MESSAGE: usize = 0x7f8;
const TAKEN: usize = 0x7fa;
const CONTROL: usize = 0x7f0;
const HELLO: usize = 0x7ff;
/// Set-up commands: a part of the ROM fix table, the end of the set-up; and the event that confirms one.
const FIXES: u16 = 0;
const SETUP_END: u16 = 16;
const CONFIRMED: u16 = 15;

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
fn until(ms: u32, mut done: impl FnMut() -> bool) -> bool {
    let t = millis();
    while !done() {
        if millis().wrapping_sub(t) > ms {
            return done();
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

/// Start the DSP, watch it for a second, put it back into reset.
pub fn probe() -> DspProbe {
    let mut p = DspProbe::default();
    if crate::audio::speaker_enabled() {
        p.state = DspState::SpeakerOn;
        return p;
    }
    p.state = start(&mut p);
    p.words = [get(OURS), get(THEIRS)];
    p.regs = [rd(BOOT), rd(MODE), rd(SIGNALS)];
    if p.state == DspState::Started {
        listen(&mut p);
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
    Some(e)
}

/// Give a set-up command; its data is already in place.
fn command(id: u16, words: u16) -> bool {
    let next = (get(COMMAND_IN) + 1) & 7;
    [0, id, words, 0, 0].into_iter().enumerate().for_each(|(i, w)| put(COMMANDS + next as usize * 5 + i, w));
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

fn listen(p: &mut DspProbe) {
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
    let t = millis();
    while millis().wrapping_sub(t) < 1000 {
        if let Some(e) = event() {
            note(p, e);
        }
    }
    p.message = (get(MESSAGE), get(MESSAGE + 1));
}
