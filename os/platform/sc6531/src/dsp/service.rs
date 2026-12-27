//! The phone stays in its network while the rest of the system runs: registers, listens to its cell, answers the network's calls,
//! reports its place when due, sends what it is given and takes leave at the end. **Transmits.** Runs as the background job (`task`);
//! what both sides use is touched by the main program only with interrupts masked.
//!
//! It stays with one cell until that is lost; it does not look for a better one meanwhile.
use super::packet;
use super::attach::{self, Found, Line, Talk, WAIT_FRAMES};
use super::*;
use crate::{irq::masked, task};
use sc_gsm::cc::{self, Phase};
use sc_gsm::mm::{Phone, Reason};
use sc_gsm::register::{Next, Outcome, Tries};
use sc_gsm::ss::{self, Dialogue};
use sc_gsm::tpdu::Address;
use sc_hal::dsp::{Attach, CallState, LastFailure, Net, NetState, Order, PhoneCall, Sending, Tpdu, Ussd, UssdState};
use sc_hal::sim::{SimProbe, SimState};

type Card = sc_gsm::sim::Sim<crate::sim::Controller>;

/// Between two searches when there is no network.
const SEARCH_AGAIN: u32 = 60_000;
/// The DSP's frame numbers must not reach the end of the hyperframe; it starts anew before, with room for an hour's call.
const LAST_FRAME: u32 = HYPERFRAME - 4 * WAIT_FRAMES - 780_000;
const INBOX: usize = 4;
const TEXT: usize = 480;

struct Out {
    to: [u8; 24],
    to_len: u8,
    text: [u8; TEXT],
    len: u16,
}

static mut NET: Net = Net {
    state: NetState::Off,
    card: SimState::Unsupported,
    pin_tries: 0,
    network: (0, 0),
    channel: 0,
    level: 0,
    sending: Sending::None,
    blocks: (0, 0),
    lost: (0, 0),
    ways: [0; 4],
    failed: LastFailure { count: 0, stage: 0, requests: (0, 0), blocks: (0, 0), talk: [[0; 32]; 2], start: [0; 20], channel: [0; 8] },
    left: false,
    searches: 0,
    reports: (0, 0),
    calls: 0,
    messages: 0,
    gaps: 0,
    longest: 0,
    stack: 0,
    since: 0,
    next: None,
    call: PhoneCall { state: CallState::None, incoming: false, number: [0; 21], len: 0, seconds: 0, cause: 0, volume: 1, speaker: false },
    ussd: Ussd { state: UssdState::None, turn: 0 },
    voice: 0, sound: [0; 4], packet: [0; 23], exchange: [0; 3], heard: [[0; 20]; 8],
    trail: [sc_hal::dsp::Contact { at: 0, paged: false, failed: false, stage: (0, 0, 0), call: 0, cause: 0 }; 4],
    traffic: sc_hal::dsp::Traffic {
        slot: 0, training: 0, hops: false, radio: 0, mode: 0, cipher: (0, false), frames: 0, kinds: [(0, 0, 0); 5], sent: (0, 0),
        linked: false, back: false, deaf: false, power: 0, advance: 0, talk: [[0; 32]; 2],
        answered: 0, lasted: 0, orders: 0, refused: 0, why: 0, release: 0, blocks: [(0, 0); 2], messages: [(0, 0); 8], course: [0; 24],
    },
    events: [(0, 0); 4],
    stopped: (0, 0),
    data: sc_hal::dsp::Data {
        grants: (0, 0, 0),
        tries: 0, stage: 0, attached: false, end: 0, last: 0, cause: 0, asked: 0, wait: None, others: 0, channel: (0, 0, 0, false), flow: (0, 0, 0, false),
        blocks: (0, 0), turns: 0, data: 0, acks: 0, kinds: [0; 4], place: (0, 0, 0), given: 0, told: (0, 0), matched: 0, report: [0; 3],
        polls: 0, answers: 0, late: 0, heard: [0; 4], trouble: 0, stopped: false,
        stays: [sc_hal::dsp::Stay { up: false, end: 0, frames: 0, slot: 0, flow: 0, channel: (0, 0, 0, 0), good: 0, bad: 0, ours: 0, others: 0, other: 0, when: (0, 0), asked: 0, answered: 0 }; 4],
        events: [(0, 0); 4], orders: (0, 0, 0), order: 0, halt: [(0, 0, 0); 2], restarts: 0, ring: (0, 0, 0), last_ask: (0, 0, 0, 0, 0, 0),
        words: [[0; 5]; 4],
        down: ([0; 10], [[0; 4]; 12], 0),
        way: sc_hal::dsp::Way { lost: 0, step: 0, end: 0, cause: 0, names: false, name: (0, false), ms: [0; 4], failed: (0, 0), sent: 0, got: 0, agreed: 0, other: (0, 0, 0), odd: [([0; 4], 0); 2], status: 0, file: (0, 0), flow: (0, 0), codings: [0; 4], up: (0, 0) },
    },
};
/// Tries to get into the packet network in one stay, and the time between them.
const DATA_TRIES: u8 = 3;
const DATA_AGAIN: u32 = 40_000;
/// The level a connection to the internet is tried from.
const GOOD_LEVEL: u8 = 28;
static mut DATA_AT: u32 = 0;
/// The internet is wanted, once.
static mut INTERNET: bool = false;
/// The number to call, once.
static mut DIAL: Option<Address> = None;
/// What the main program and the job tell each other about a code.
struct Codes {
    /// A code or an answer to send; `asks` = its length, 0 = none.
    ask: [u8; Ussd::ASK],
    asks: usize,
    /// The job has a dialogue, which alone can end it.
    open: bool,
    stop: bool,
    text: [u8; Ussd::TEXT],
    len: usize,
    /// `Dialogue::texts` of `text`.
    texts: u8,
}
static mut CODES: Codes = Codes { ask: [0; Ussd::ASK], asks: 0, open: false, stop: false, text: [0; Ussd::TEXT], len: 0, texts: 0 };
/// What the user wants, oldest first: quick keys come faster than the job takes them.
static mut ORDERS: [Option<Order>; 8] = [None; 8];
/// Since when they talk.
static mut TALK: u32 = 0;
static mut STOP: bool = false;
/// Taking leave: the stop must not end that.
static mut LEAVING: bool = false;
static mut SLOT: u8 = 0;
/// The slot whose card answered last.
static mut ANSWERED: Option<u8> = None;
static mut PIN: ([u8; 8], usize) = ([0; 8], 0);
/// When the phone got into the network.
static mut SINCE: u32 = 0;
/// When something is due: from, ms.
static mut DUE: Option<(u32, u32)> = None;
static mut OUT: Out = Out { to: [0; 24], to_len: 0, text: [0; TEXT], len: 0 };
static mut OUT_FULL: bool = false;
static mut REFERENCE: u8 = 0;
/// Parts of the text in `OUT` that were given to the network, and the reference they share. `OUT_FULL` holds until the last one.
static mut PART: u8 = 0;
static mut WHOLE: u8 = 0;
/// The main program wants everything to stand still, as when flash is erased. A DSP that runs meanwhile loses its frames and
/// the network for a minute; one that is held in reset is back in two seconds.
static mut STILL: Still = Still::No;
#[derive(Clone, Copy, PartialEq)]
enum Still {
    No,
    Asked,
    Held,
    Used,
}
/// How long the job waits for the main program to use it.
const STILL_MS: u32 = 1_500;
static mut IN: [Tpdu; INBOX] = [Tpdu { bytes: [0; 176], len: 0 }; INBOX];
static mut IN_COUNT: usize = 0;

/// Only for the background job, or with interrupts masked.
fn state() -> &'static mut Net {
    // SAFETY: the job is never interrupted, the main program masks interrupts; no reference is kept.
    unsafe { &mut *(&raw mut NET) }
}
fn set(s: NetState) {
    state().state = s;
}

pub fn on(slot: u8, pin: &str) -> bool {
    if task::running() || pin.len() > 8 {
        return false;
    }
    // SAFETY: no job runs
    unsafe {
        NET = Net { state: NetState::Starting, ..Net::default() };
        (STOP, LEAVING, SLOT, DUE, OUT_FULL) = (false, false, slot, None, false);
        packet::forget();
        (DIAL, ORDERS, INTERNET, STILL) = (None, [None; 8], false, Still::No);
        (CODES.asks, CODES.open, CODES.stop, CODES.len) = (0, false, false, 0);
        PIN.0[..pin.len()].copy_from_slice(pin.as_bytes());
        PIN.1 = pin.len();
    }
    let ok = task::start(run);
    if !ok {
        set(NetState::Broken);
    }
    ok
}

/// Connect to the internet once; the job does it when it can.
pub fn internet() -> bool {
    if !task::running() || packet::spent() {
        return false;
    }
    unsafe { core::ptr::write_volatile(&raw mut INTERNET, true) };
    packet::expect();
    true
}

/// Run `f`, which may keep interrupts masked for long, while the radio stands still. `None`: not yet, ask again soon; a call or
/// another connection goes on until its end.
pub fn quiet<R>(f: impl FnOnce() -> R) -> Option<R> {
    if !task::running() {
        return Some(f());
    }
    let held = masked(|| {
        // SAFETY: masked
        let s = unsafe { &mut *(&raw mut STILL) };
        let held = *s == Still::Held;
        *s = if held { Still::Used } else { Still::Asked };
        held
    });
    held.then(|| {
        let r = f();
        // SAFETY: the job waits for this
        unsafe { core::ptr::write_volatile(&raw mut STILL, Still::No) };
        r
    })
}

/// In the job.
fn still() -> Still {
    unsafe { core::ptr::read_volatile(&raw const STILL) }
}

pub fn off() {
    unsafe { core::ptr::write_volatile(&raw mut STOP, true) }
}

/// Before the power goes: take leave, but do not wait for ever.
pub fn finish() {
    off();
    let t = millis();
    while task::running() && millis().wrapping_sub(t) < 8_000 {
        delay_ms(10);
    }
}

pub fn net() -> Net {
    let (longest, stack) = task::figures();
    masked(|| {
        let now = millis();
        // SAFETY: masked
        let (since, due) = unsafe { (SINCE, DUE) };
        let n = *state();
        Net {
            longest,
            stack,
            since: if n.state == NetState::Home { now.wrapping_sub(since) / 1000 } else { 0 },
            next: due.map(|(t, ms)| ms.saturating_sub(now.wrapping_sub(t)) / 1000),
            ..n
        }
    })
}

pub fn send(to: &str, text: &str) -> bool {
    masked(|| {
        // SAFETY: masked
        let (out, full) = unsafe { (&mut *(&raw mut OUT), &mut *(&raw mut OUT_FULL)) };
        let n = state();
        if n.state != NetState::Home || *full || n.sending == Sending::Waiting || to.len() > out.to.len() || text.len() > TEXT || sc_gsm::tpdu::plan(text).is_none() {
            return false;
        }
        out.to[..to.len()].copy_from_slice(to.as_bytes());
        out.text[..text.len()].copy_from_slice(text.as_bytes());
        (out.to_len, out.len, *full) = (to.len() as u8, text.len() as u16, true);
        n.sending = Sending::Waiting;
        // SAFETY: masked
        unsafe { PART = 0 };
        true
    })
}

pub fn dial(to: &str) -> bool {
    // not before calls are proven: a wrong emergency call harms others
    let short = to.trim_start_matches('+');
    if matches!(short, "112" | "911" | "999" | "08" | "000" | "110" | "118" | "119" | "101" | "102" | "103" | "104") {
        return false;
    }
    let Some(number) = Address::new(to).filter(|a| !a.digits.is_empty()) else { return false };
    masked(|| {
        let n = state();
        if n.state != NetState::Home || n.call.alive() || n.ussd.alive() {
            return false;
        }
        n.call = PhoneCall { state: CallState::Dialling, ..described(Some(&number)) };
        // SAFETY: masked
        unsafe { (DIAL, ORDERS) = (Some(number), [None; 8]) };
        true
    })
}

pub fn command(order: Order) {
    // SAFETY: masked
    masked(|| unsafe {
        if state().call.alive() {
            // nothing before the end of the call matters any more
            if order == Order::HangUp {
                ORDERS = [None; 8];
            }
            if let Some(free) = (*(&raw mut ORDERS)).iter_mut().find(|o| o.is_none()) {
                *free = Some(order);
            }
        }
    })
}

/// Only for the background job, or with interrupts masked.
fn codes() -> &'static mut Codes {
    // SAFETY: as for `state`
    unsafe { &mut *(&raw mut CODES) }
}

fn turned(now: UssdState) {
    let u = &mut state().ussd;
    *u = Ussd { state: now, turn: u.turn.wrapping_add(1) };
}

/// Send a code, or answer the menu.
pub fn ussd(text: &str) -> bool {
    masked(|| {
        let (n, c) = (state(), codes());
        let free = n.ussd.state == UssdState::Menu || !n.ussd.alive() && n.state == NetState::Home && !n.call.alive();
        if !free || text.is_empty() || text.len() > c.ask.len() || c.asks > 0 {
            return false;
        }
        c.ask[..text.len()].copy_from_slice(text.as_bytes());
        (c.asks, c.len) = (text.len(), 0);
        turned(UssdState::Asking);
        true
    })
}

pub fn ussd_stop() {
    masked(|| {
        if codes().open {
            codes().stop = true;
        } else {
            no_dialogue();
        }
    })
}

pub fn ussd_text(to: &mut [u8; Ussd::TEXT]) -> usize {
    masked(|| {
        *to = codes().text;
        codes().len
    })
}

/// In the job: what the user wants of the dialogue, and how it stands.
pub(super) fn dialogue(d: &mut Dialogue) {
    let c = codes();
    if core::mem::take(&mut c.stop) && !d.over() {
        c.asks = 0;
        d.stop();
    }
    if d.phase == ss::Phase::Menu && c.asks > 0 {
        d.answer(core::str::from_utf8(&c.ask[..c.asks]).unwrap_or(""));
        c.asks = 0;
    }
    c.open = !d.over();
    // the next code already waits for the end of this connection
    if c.asks > 0 {
        return;
    }
    let now = match d.phase {
        ss::Phase::Waiting | ss::Phase::Asked => UssdState::Asking,
        ss::Phase::Menu => UssdState::Menu,
        ss::Phase::Done => UssdState::Done,
        ss::Phase::Refused(e) => UssdState::Refused(e),
        ss::Phase::Silent => UssdState::Silent,
        ss::Phase::Stopped => UssdState::Broken,
    };
    if now != state().ussd.state || d.texts != c.texts {
        (c.len, c.texts) = (0, d.texts);
        d.text(&mut |ch| {
            let n = ch.len_utf8();
            if let Some(to) = c.text.get_mut(c.len..c.len + n) {
                ch.encode_utf8(to);
                c.len += n;
            }
        });
        turned(now);
    }
}

/// The code the user wants sent, once.
fn code() -> Option<Dialogue> {
    let c = codes();
    let d = Dialogue::new(core::str::from_utf8(&c.ask[..core::mem::take(&mut c.asks)]).unwrap_or(""));
    (c.open, c.stop) = (d.is_some(), false);
    d
}

/// There is no connection, so there is no dialogue.
fn no_dialogue() {
    if state().ussd.alive() {
        (codes().asks, codes().len) = (0, 0);
        turned(UssdState::Broken);
    }
}

/// A call that begins: at the earpiece.
fn described(number: Option<&Address>) -> PhoneCall {
    // SAFETY: masked or in the job
    unsafe { SPEAKER = false }
    let mut c = PhoneCall::default();
    if let Some(n) = number {
        let mut add = |b: u8| {
            c.number[c.len as usize] = b;
            c.len += 1;
        };
        if n.international() {
            add(b'+');
        }
        n.digits.as_str().bytes().for_each(add);
    }
    c
}

/// What the user wants, once.
pub(super) fn order() -> Option<Order> {
    // SAFETY: masked
    masked(|| unsafe {
        let all = &mut *(&raw mut ORDERS);
        let first = all[0].take();
        all.rotate_left(1);
        first
    })
}

/// The loudness of a call for the DSP, 1 = quietest. The user makes it louder, step by step.
/// Of the earpiece and of the loudspeaker.
static mut VOLUME: [u16; 2] = [1; 2];
static mut SPEAKER: bool = false;
/// Stock's range: the table has nine gains, the last is 0 dB.
const LOUDEST: u16 = 9;

pub(super) fn volume() -> u16 {
    unsafe { VOLUME[SPEAKER as usize] }
}
pub(super) fn louder(up: bool) {
    // SAFETY: in the job
    unsafe { VOLUME[SPEAKER as usize] = if up { (volume() + 1).min(LOUDEST) } else { (volume() - 1).max(1) } }
    state().call.volume = volume() as u8;
}
/// Where the earpiece begins in the next call, 1 to `LOUDEST`; the user can change it in the call.
pub fn set_volume(level: u8) {
    // SAFETY: one aligned word; the job only steps it, in a call, and then the mixer follows the call
    unsafe { core::ptr::write_volatile(&raw mut VOLUME[0], (level as u16).clamp(1, LOUDEST)) }
}
/// The loudspeaker may be at an ear: it always begins at the quietest.
pub(super) fn aloud(on: bool) {
    // SAFETY: in the job
    unsafe { (VOLUME[1], SPEAKER) = (1, on) }
    (state().call.volume, state().call.speaker) = (volume() as u8, on);
}

pub(super) fn sound() -> u8 {
    state().voice
}
/// How far the sound of the call got, see `Net::voice`.
pub(super) fn voice(step: u8) {
    state().voice = step;
}

/// An event of the DSP, wherever it came.
pub(super) fn heard(e: [u16; 5]) {
    if task::inside() {
        let list = &mut state().events;
        if list[0].0 != e[0] {
            list.rotate_right(1);
        }
        list[0] = (e[0], e[1]);
    }
}
/// The voice exchange was asked for; the swing of both voices passed on.
pub(super) fn exchanged(loudest: [u16; 2]) {
    let x = &mut state().exchange;
    *x = [x[0].saturating_add(1), x[1].max(loudest[0]), x[2].max(loudest[1])];
}
/// The largest swings of the microphone and of the far side since the last look.
#[cfg(feature = "usb-debug")]
pub fn swings() -> [u16; 2] {
    masked(|| {
        let x = &mut state().exchange;
        [core::mem::take(&mut x[1]), core::mem::take(&mut x[2])]
    })
}
pub(super) fn exchange_anew() {
    state().exchange = [0; 3];
}
/// It took no frame for a second.
pub(super) fn stopped(sound: u8) {
    let n = state();
    n.stopped = (n.stopped.0.saturating_add(1), sound);
}

/// The sound of a call without a call, while the phone listens to its cell.
static mut TRY: bool = false;
static mut TRIED: voice::Voice = voice::Voice::new();

pub(super) fn try_sound(e: Option<[u16; 5]>) {
    if task::inside() {
        // SAFETY: in the job
        let v = unsafe { &mut *(&raw mut TRIED) };
        if let Some(e) = e {
            v.heard(e);
        }
        v.turn(unsafe { core::ptr::read_volatile(&raw const TRY) }, 1);
    }
}

/// Let the DSP receive a speech channel meanwhile: slot 0 of our cell's own carrier, where there are only common channels and no
/// one's speech, so it decodes noise. Never sends.
static mut SPEECH: bool = false;
static mut SPEECH_NEW: bool = false;
/// The DSP had a speech channel for a try: start it anew before it sends anything.
static mut USED: bool = false;

pub(super) fn try_speech() -> bool {
    task::inside() && unsafe { core::ptr::read_volatile(&raw const SPEECH) }
}
/// Queue the record of a speech channel for this frame; false = it has none. `cell`: the record the cell is read with.
pub(super) fn speech_record(number: u32, frame: u32, cell: &[u16; 11]) -> bool {
    use sc_gsm::rr::{Channel, Hop};
    let c = Channel { kind: 1, slot: 0, training: (cell[4] >> 8) as u8 & 7, hop: Hop::Fixed(0), advance: 0 };
    let Some(mut r) = c.record(frame, number, cell[6] & 0x3ff, (cell[6] >> 10) as u8, 0, false) else { return false };
    // SAFETY: in the job
    unsafe {
        if SPEECH_NEW && r[1] >> 4 & 0xf == 2 && super::send([0xd, 0, 0, 0, 0]) && put_sure(attach::MODE, 1) {
            r[4] |= 0x1000;
            SPEECH_NEW = false;
        }
    }
    push(&r, &[0xffff; 3]);
    true
}

/// From the main program, the phone being in its network: receive a speech channel (`speech_record`), open the codec and begin the sound as a call does, at the lowest loudness
/// and without connecting the earpiece. Sends nothing.
pub fn rehearse() -> DspProbe {
    use crate::audio::voice as codec;
    let mut p = DspProbe::default();
    if net().state != NetState::Home || net().call.alive() {
        return p;
    }
    let begin = |on| unsafe { core::ptr::write_volatile(&raw mut TRY, on) };
    let speech = |on| unsafe {
        core::ptr::write_volatile(&raw mut SPEECH_NEW, on);
        core::ptr::write_volatile(&raw mut SPEECH, on);
    };
    // longer than the watchdog waits
    let feed = || if crate::watchdog::enabled() { crate::watchdog::feed() };
    for (i, ms) in [3000, 3000, 9000, 3000].into_iter().enumerate() {
        feed();
        match i {
            0 => speech(true),
            1 => codec::open(),
            2 => begin(true),
            3 => {
                p.step = net().voice;
                p.vbc[1] = codec::vbc();
                // does the voice go through us by itself, or only after this command? Stock 0x644e0
                p.exchange[0] = net().exchange;
                let through = |on| crate::irq::masked(|| {
                    exchange_anew();
                    super::send([0x37, on, 0, 0, 0])
                });
                through(1);
                delay_ms(1000);
                p.exchange[1] = net().exchange;
                codec::loop_back(true);
                // What the DSP plays without anybody talking (docs/GSM.md, E-099): next to nothing.
                for n in 0..p.played.1.len() {
                    delay_ms(150);
                    codec::played(&mut p.played.1[n..=n]);
                }
                codec::loop_back(false);
                p.interface = codec::interface();
                through(0);
                begin(false);
                speech(false);
                delay_ms(100);
                codec::follow(false, false);
                unsafe { core::ptr::write_volatile(&raw mut USED, true) };
            }
            _ => {}
        }
        let (t, blocks, mut last) = (millis(), net().blocks, get(FRAME_OUT));
        while millis().wrapping_sub(t) < ms {
            let now = get(FRAME_OUT);
            p.live[i].0 += (now + FRAME_SLOTS - last) % FRAME_SLOTS;
            last = now;
        }
        let now = net().blocks;
        (p.live[i].1, p.live[i].2) = ((now.0 - blocks.0) as u16, (now.1 - blocks.1) as u16);
    }
    p.ready = true;
    p
}

/// How the call is going.
pub(super) fn calling(c: &cc::Call) {
    let now = match c.phase {
        Phase::Waiting | Phase::Dialling | Phase::Proceeding => CallState::Dialling,
        Phase::Ringing => CallState::Ringing,
        Phase::Incoming => CallState::Incoming,
        Phase::Answering | Phase::Active => CallState::Active,
        Phase::Ending => CallState::Ending,
        Phase::Over => CallState::Over,
    };
    let call = &mut state().call;
    if now == CallState::Incoming && call.state != now {
        *call = PhoneCall { incoming: true, ..described(c.number.as_ref()) };
        // orders meant for a call before this one
        while order().is_some() {}
    }
    if now == CallState::Active {
        if call.state != now {
            unsafe { TALK = millis() };
        }
        call.seconds = millis().wrapping_sub(unsafe { TALK }) / 1000;
    }
    (call.state, call.cause, call.volume, call.speaker) = (now, c.cause, volume() as u8, unsafe { SPEAKER });
    let last = &mut state().trail[0];
    last.call |= 1 << now as u8;
    last.cause = c.cause;
}

pub fn message() -> Option<Tpdu> {
    masked(|| {
        // SAFETY: masked
        let (list, count) = unsafe { (&mut *(&raw mut IN), &mut *(&raw mut IN_COUNT)) };
        let first = (*count > 0).then_some(list[0])?;
        list.rotate_left(1);
        *count -= 1;
        Some(first)
    })
}

// What the connection code calls. Outside the job these do nothing.

/// The user wants an end; searching and listening stop at once.
pub(super) fn stopping() -> bool {
    task::inside() && unsafe { core::ptr::read_volatile(&raw const STOP) && !LEAVING }
}
pub(super) fn level(v: u8) {
    if task::inside() {
        state().level = v;
    }
}
pub(super) fn block(good: bool) {
    if task::inside() {
        let b = &mut state().blocks;
        *(if good { &mut b.0 } else { &mut b.1 }) += 1;
    }
}
pub(super) fn lost(found: bool) {
    if task::inside() {
        let l = &mut state().lost;
        *l = (l.0.saturating_add(1), l.1.saturating_add(found as u16));
    }
}
pub(super) fn way(i: usize) {
    if task::inside() {
        state().ways[i] = state().ways[i].saturating_add(1);
    }
}
pub(super) fn gap() {
    if task::inside() {
        let g = &mut state().gaps;
        *g = g.saturating_add(1);
    }
}
/// Keep a message for the main program; false = no room, the network keeps it.
pub(super) fn keep(tpdu: &[u8]) -> bool {
    // SAFETY: in the job
    let (list, count) = unsafe { (&mut *(&raw mut IN), &mut *(&raw mut IN_COUNT)) };
    if *count == INBOX || tpdu.len() > 176 {
        return false;
    }
    let m = &mut list[*count];
    m.bytes[..tpdu.len()].copy_from_slice(tpdu);
    m.len = tpdu.len() as u8;
    *count += 1;
    state().messages += 1;
    true
}

fn run() {
    let mut card = SimProbe::default();
    // SAFETY: in the job
    let (slot, (pin, n)) = unsafe { (SLOT, PIN) };
    let known = unsafe { ANSWERED };
    let first = known.unwrap_or(slot);
    let mut found = None;
    for s in [first, first ^ 1] {
        // a PIN is only for the card it was typed for: a wrong one uses up a try
        let pin = if s == first { core::str::from_utf8(&pin[..n]).unwrap_or("") } else { "" };
        found = crate::sim::identify(s as usize, pin, &mut card);
        if card.state != sc_hal::sim::SimState::NoAnswer {
            unsafe { ANSWERED = Some(s) };
            break;
        }
    }
    unsafe { PIN = ([0; 8], 0) };
    state().card = card.state;
    // the card told the number before the PIN was tried
    state().pin_tries = card.tries.saturating_sub((card.state == SimState::PinWrong) as u8);
    let Some((mut sim, imsi)) = found else { return set(NetState::NoCard) };
    let centre = attach::centre(&mut sim);
    session(|p| serve(p, &mut sim, imsi, centre.as_ref()));
    if state().state == NetState::Starting {
        set(NetState::Broken);
    }
    hung_up();
    no_dialogue();
    unsafe { DUE = None };
}

/// There is no connection, so there is no call.
pub fn traffic(t: sc_hal::dsp::Traffic) {
    state().traffic = t;
}

fn hung_up() {
    let call = &mut state().call;
    if call.alive() {
        call.state = CallState::Over;
    }
}

fn due_in(ms: u32) {
    // SAFETY: in the job
    unsafe { DUE = Some((millis(), ms)) }
}
fn is_due() -> bool {
    // SAFETY: in the job
    unsafe { DUE }.is_some_and(|(t, ms)| millis().wrapping_sub(t) >= ms)
}
fn to_call() -> bool {
    // SAFETY: in the job
    unsafe { (*(&raw const DIAL)).is_some() }
}
fn to_ask() -> bool {
    codes().asks > 0
}
fn to_send() -> bool {
    // SAFETY: in the job
    unsafe { OUT_FULL }
}

/// The rest of a text is dropped with the part that failed. If parts of it went out before, it is not simply unsent.
fn not_sent(how: Sending) {
    // SAFETY: in the job
    let part = unsafe {
        OUT_FULL = false;
        PART
    };
    state().sending = if part > 1 { Sending::Unsure } else { how };
}

/// Time to try the packet network: some seconds after the phone got into its own, when the cell has one.
fn to_attach() -> bool {
    let n = state();
    // SAFETY: in the job
    let wait = if n.data.tries == 0 { DATA_AGAIN / 4 } else { DATA_AGAIN };
    let wanted = unsafe { core::ptr::read_volatile(&raw const INTERNET) } || line::wanted();
    let again = !n.data.attached && n.data.tries < DATA_TRIES;
    // a connection costs money: not over a weak cell
    let wanted = wanted && n.level >= GOOD_LEVEL;
    // right after a connection that went well, the next one need not wait
    let wait = if wanted && line::wanted() && n.data.attached { 0 } else if wanted { DATA_AGAIN / 4 } else { wait };
    n.packet[1] != 0 && (wanted || again) && millis().wrapping_sub(unsafe { DATA_AT }) > wait
}

/// The figures of one stay on a cell start from nothing, the cell stays known.
fn fresh(p: &mut DspProbe) {
    *p = DspProbe { state: p.state, ready: p.ready, system: p.system, frame_next: p.frame_next, ..DspProbe::default() };
}

/// Start the DSP anew: no timing advance, no cipher, frames from the beginning. Then find the cell again.
fn renew(p: &mut DspProbe, cell: &mut Option<Found>, number: &mut u32) -> bool {
    fresh(p);
    if !restart(p) {
        return false;
    }
    *number = p.frame_next;
    if let Some(c) = cell {
        // without it the whole band is searched, and a call is missed meanwhile
        match look(p, number, c.radio, 12) {
            Some(sync) => (c.sync, c.offset) = (sync, network_offset(&sync)),
            None => *cell = None,
        }
    }
    true
}

fn serve(p: &mut DspProbe, sim: &mut Card, imsi: sc_gsm::bcd::Digits, centre: Option<&sc_gsm::tpdu::Address>) {
    let mut phone = attach::phone(imsi);
    let mut key = [0; 8];
    let mut number = p.frame_next;
    let mut cell: Option<Found> = None;
    let mut tries = Tries::default();
    // not in the network since it was switched on
    let mut first = true;
    let mut called = false;
    // registrations in a row that ended on the channel of this cell
    let mut fails = 0;
    due_in(0);
    loop {
        if unsafe { core::ptr::read_volatile(&raw const STOP) } {
            leave(p, sim, phone, key, cell, &mut number, first);
            return set(NetState::Off);
        }
        if still() == Still::Asked && !called {
            super::hold();
            unsafe { core::ptr::write_volatile(&raw mut STILL, Still::Held) };
            let t = millis();
            while still() == Still::Used || still() == Still::Held && millis().wrapping_sub(t) < STILL_MS {
                rest();
            }
            unsafe { core::ptr::write_volatile(&raw mut STILL, Still::No) };
            if !renew(p, &mut cell, &mut number) {
                return set(NetState::Broken);
            }
            continue;
        }
        let Some(c) = cell.as_mut() else {
            set(NetState::Searching);
            state().searches += 1;
            fresh(p);
            let mut a = Attach::default();
            cell = attach::home(p, &mut a, imsi.as_str(), &mut number);
            let open = Access::from_type3(&p.system[2]).is_some_and(|x| x.allows(0x3ff) && x.closed & 0x3ff == 0);
            if let Some(c) = cell.as_ref().filter(|_| open) {
                let n = state();
                n.channel = attach::arfcn(c.radio & 0x3ff);
                if let Some(s) = a.home.and_then(|i| a.cells.get(i as usize)) {
                    (n.level, n.network) = (s.1, (s.2, s.3));
                }
                continue;
            }
            cell = None;
            if stopping() {
                continue;
            }
            set(NetState::NoNetwork);
            let t = millis();
            while millis().wrapping_sub(t) < SEARCH_AGAIN && !stopping() && still() == Still::No {
                rest();
            }
            if !renew(p, &mut cell, &mut number) {
                return set(NetState::Broken);
            }
            continue;
        };
        let Some(access) = Access::from_type3(&p.system[2]) else {
            cell = None;
            continue;
        };
        let here = phone.area.is_some_and(|a| a == p.system[2][5..10]);
        if !first && !here && unsafe { DUE }.is_none_or(|(_, ms)| ms > 15_000) {
            due_in(0);
        }
        let (why, talk) = if called {
            (Why::Paged, Talk::Short(None))
        } else if let Some(to) = unsafe { (*(&raw mut DIAL)).take() } {
            // given up before it began, or no longer in the network
            if !here || matches!(order(), Some(Order::HangUp)) {
                hung_up();
                continue;
            }
            (Why::Call, Talk::Call(to))
        } else if to_ask() && here {
            let Some(d) = code() else {
                no_dialogue();
                continue;
            };
            (Why::Services, Talk::Services(d))
        } else if is_due() {
            let reason = match (first, here) {
                (true, _) => Reason::SwitchedOn,
                (_, true) => Reason::Periodic,
                _ => Reason::Moved,
            };
            (Why::Register, Talk::Register(reason))
        } else if to_send() && here {
            // SAFETY: in the job, and `send` leaves it alone while it is full
            let out = unsafe { &*(&raw const OUT) };
            let string = |b| core::str::from_utf8(b).unwrap_or("");
            let (to, text) = (string(&out.to[..out.to_len as usize]), string(&out.text[..out.len as usize]));
            let parts = sc_gsm::tpdu::plan(text).map_or(1, |p| p.parts);
            // SAFETY: in the job. No part is sent twice, whatever happens now.
            let (part, reference, whole) = unsafe {
                REFERENCE = REFERENCE.wrapping_add(1);
                PART += 1;
                if PART == 1 {
                    WHOLE = REFERENCE;
                }
                OUT_FULL = PART < parts;
                (PART, REFERENCE, WHOLE)
            };
            match centre.and_then(|c| attach::message(c, to, text, part, reference, whole)) {
                Some(m) => (Why::Short, Talk::Short(Some((m, reference)))),
                None => {
                    not_sent(Sending::Failed);
                    continue;
                }
            }
        } else if here && !first && to_attach() {
            fresh(p);
            let n = state();
            // SAFETY: in the job
            let internet = n.level >= GOOD_LEVEL && unsafe { core::mem::take(&mut *(&raw mut INTERNET)) };
            let before = n.data.way;
            n.data = packet::attach(p, sim, &phone, c, &mut number, access, &n.packet, n.data.tries, internet);
            if n.data.way.step == 0 {
                // the connection was not even asked for: again after the next attach
                n.data.way = before;
                // SAFETY: in the job
                unsafe { INTERNET |= internet && n.data.tries < 2 * DATA_TRIES };
            }
            // sent away before anything was open: the network wants us to come in anew, and that at once
            let sent_away = n.data.way.step == 1 && n.data.way.end == 8;
            let anew = internet && sent_away && n.data.tries < 2 * DATA_TRIES;
            // SAFETY: in the job
            unsafe {
                INTERNET |= anew;
                DATA_AT = if anew || packet::forgotten() || sent_away && line::wanted() { millis().wrapping_sub(DATA_AGAIN) } else { millis() };
            }
            if !renew(p, &mut cell, &mut number) {
                return set(NetState::Broken);
            }
            continue;
        } else {
            set(if here { NetState::Home } else { NetState::Waiting });
            if number > LAST_FRAME || unsafe { core::ptr::read_volatile(&raw const USED) } {
                unsafe { core::ptr::write_volatile(&raw mut USED, false) };
                if !renew(p, &mut cell, &mut number) {
                    return set(NetState::Broken);
                }
                continue;
            }
            fresh(p);
            p.follow = true;
            let lost = state().lost;
            attach::common_blocks(p, c, &mut number, WAIT_FRAMES, |p, b, _| {
                if b[1] == 6 && matches!(b[2], 0x19 | 0x1b) {
                    p.system[b[2] as usize - 0x19] = *b;
                }
                if b[1] == 6 && b[2] == 0 {
                    state().packet = *b;
                }
                called = here && sc_gsm::rr::paged(b, &phone);
                let moved = here && b[1] == 6 && b[2] == 0x1b && phone.area.is_some_and(|a| a != b[5..10]);
                let ready = is_due() || here && (to_send() || to_ask() || !first && to_attach());
                called || moved || unsafe { core::ptr::read_volatile(&raw const USED) } || still() == Still::Asked || here && to_call() || ready
            }, |_, _, _| false);
            let now = state().lost;
            if now.0 - now.1 > lost.0 - lost.1 || p.stay.1 > p.stay.0 {
                cell = None;
                // the DSP may be what stopped: a search with it finds nothing
                if !renew(p, &mut cell, &mut number) {
                    return set(NetState::Broken);
                }
            }
            continue;
        };
        called = false;
        let register = why == Why::Register;
        match why {
            Why::Register => {
                set(NetState::Registering);
                state().reports.0 += 1;
            }
            Why::Paged => state().calls += 1,
            _ => {}
        }
        let (outcome, wait) = connect(p, sim, &mut phone, &mut key, c, &mut number, access, why, talk);
        // a call that comes while ours waits for a channel, or a line that broke
        hung_up();
        codes().open = false;
        if codes().asks == 0 {
            no_dialogue();
        }
        fails = if register && outcome == Outcome::Failed && state().trail[0].stage.0 == 4 { fails + 1 } else { 0 };
        let shun = fails == 2;
        if shun {
            fails = 0;
            let (bad, all) = (c.radio & 0x3ff, unsafe { &mut *(&raw mut attach::SHUNNED) });
            if !all.contains(&bad) {
                all.rotate_right(1);
                all[0] = bad;
            }
        }
        let next = match (register, outcome) {
            (false, Outcome::Refused(cause)) if why == Why::Short => {
                not_sent(Sending::Refused(cause));
                // the network does not know us any more (GSM 04.08, 10.5.3.6)
                (cause == 4).then_some(Next::Again(0))
            }
            (false, Outcome::Failed | Outcome::Refused(_)) => {
                if why == Why::Short {
                    not_sent(Sending::Failed);
                }
                None
            }
            (false, o) => {
                match o {
                    // the next part gets a contact of its own
                    Outcome::Sent if to_send() => {}
                    Outcome::Sent => state().sending = Sending::Sent,
                    Outcome::Unsure if why == Why::Short => not_sent(Sending::Unsure),
                    _ => {}
                }
                // any contact counts as a report
                Some(Next::Rest(access.again))
            }
            (true, o) => {
                if o == Outcome::Registered {
                    state().reports.1 += 1;
                    if first {
                        unsafe { (SINCE, DATA_AT) = (millis(), millis()) };
                    }
                    first = false;
                }
                Some(tries.next(o, &access))
            }
        };
        match next {
            None => {}
            Some(Next::Rest(None)) => unsafe { DUE = None },
            Some(Next::Rest(Some(s)) | Next::Again(s)) => due_in(s.max(wait) * 1000),
            Some(Next::Never | Next::OtherArea | Next::OtherNetwork) => {
                let Outcome::Refused(cause) = outcome else { return };
                return set(NetState::Refused(cause));
            }
        }
        if !renew(p, &mut cell, &mut number) {
            return set(NetState::Broken);
        }
        if shun {
            cell = None;
        }
    }
}

/// One connection, and the seconds the network told us to wait before the next.
#[allow(clippy::too_many_arguments)]
fn connect(p: &mut DspProbe, sim: &mut Card, phone: &mut Phone, key: &mut [u8; 8], cell: &mut Found, number: &mut u32, access: Access, why: Why, talk: Talk) -> (Outcome, u32) {
    let trail = &mut state().trail;
    trail.rotate_right(1);
    trail[0] = sc_hal::dsp::Contact { at: millis() / 1000, paged: why == Why::Paged, ..Default::default() };
    let mut a = Attach::default();
    // a call must be answered at once
    if why != Why::Paged && !attach::clear(p, &mut a, cell, number) {
        failed(p, &a, 1);
        return (Outcome::Failed, 0);
    }
    p.asked = Default::default();
    // SAFETY: in the job; `Tries` keeps the connections apart
    unsafe { ASKED = 0 };
    let channel = attach::request(p, cell, access, why, number);
    let wait = p.asked.wait.map_or(0, |s| s as u32);
    let Some(channel) = channel else {
        failed(p, &a, 2);
        return (Outcome::Failed, wait);
    };
    let Some(mut line) = Line::new(p, &mut a, *phone, *key, channel, &access, cell, *number, talk) else {
        failed(p, &a, 3);
        return (Outcome::Failed, 0);
    };
    let outcome = line.run(sim);
    line.voice.stop();
    (*phone, *key, *number) = (line.phone, line.key, line.number);
    // the tests go on with the same identity
    unsafe { attach::REGISTERED = phone.area.is_some().then_some((*phone, *key)) };
    // whatever is still queued is empty
    until(60, || queued() == 0);
    if outcome == Outcome::Failed {
        failed(p, &a, 4);
    }
    (outcome, 0)
}

fn failed(p: &DspProbe, a: &Attach, stage: u8) {
    (state().trail[0].failed, state().trail[0].stage) = (true, (stage, p.asked.sent as u8, p.asked.answered as u8));
    let f = &mut state().failed;
    let blocks = if stage == 1 { (a.air.0, a.air.1) } else { a.main };
    *f = LastFailure { count: f.count.saturating_add(1), stage, requests: (p.asked.sent as u8, p.asked.answered as u8), blocks, talk: a.talk, start: a.start, channel: a.channel };
}

/// Tell the network that the phone goes, if it wants to know. Tried once.
fn leave(p: &mut DspProbe, sim: &mut Card, mut phone: Phone, mut key: [u8; 8], cell: Option<Found>, number: &mut u32, first: bool) {
    set(NetState::Leaving);
    let access = Access::from_type3(&p.system[2]).filter(|a| a.farewell);
    if let (Some(mut cell), Some(access), false, true) = (cell, access, first, phone.area.is_some()) {
        unsafe { LEAVING = true };
        let (end, _) = connect(p, sim, &mut phone, &mut key, &mut cell, number, access, Why::Leave, Talk::Leave);
        state().left = end == Outcome::Left;
    }
    unsafe { attach::REGISTERED = None };
}
