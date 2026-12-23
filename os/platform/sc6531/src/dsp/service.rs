//! The phone stays in its network while the rest of the system runs: registers, listens to its cell, answers the network's calls,
//! reports its place when due, sends what it is given and takes leave at the end. **Transmits.** Runs as the background job (`task`);
//! what both sides use is touched by the main program only with interrupts masked.
//!
//! It stays with one cell until that is lost; it does not look for a better one meanwhile.
use super::attach::{self, Found, Line, Talk, WAIT_FRAMES};
use super::*;
use crate::{irq::masked, task};
use sc_gsm::cc::{self, Phase};
use sc_gsm::mm::{Phone, Reason};
use sc_gsm::register::{Next, Outcome, Tries};
use sc_gsm::tpdu::Address;
use sc_hal::dsp::{Attach, CallState, LastFailure, Net, NetState, Order, PhoneCall, Sending, Tpdu};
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
    call: PhoneCall { state: CallState::None, incoming: false, number: [0; 21], len: 0, seconds: 0, cause: 0, volume: 1 },
    voice: 0, sound: [0; 4], packet: [0; 23], exchange: [0; 3], heard: [[0; 20]; 8],
    trail: [sc_hal::dsp::Contact { at: 0, paged: false, failed: false, stage: (0, 0, 0), call: 0, cause: 0 }; 4],
    traffic: sc_hal::dsp::Traffic {
        slot: 0, training: 0, hops: false, radio: 0, mode: 0, cipher: (0, false), frames: 0, kinds: [(0, 0, 0); 5], sent: (0, 0),
        linked: false, back: false, deaf: false, power: 0, advance: 0, talk: [[0; 32]; 2],
        answered: 0, lasted: 0, orders: 0, refused: 0, why: 0, release: 0, blocks: [(0, 0); 2], messages: [(0, 0); 8], course: [0; 24],
    },
    events: [(0, 0); 4],
    stopped: (0, 0),
};
/// The number to call, once.
static mut DIAL: Option<Address> = None;
static mut ORDER: Option<Order> = None;
/// Since when they talk.
static mut TALK: u32 = 0;
static mut STOP: bool = false;
/// Taking leave: the stop must not end that.
static mut LEAVING: bool = false;
static mut SLOT: u8 = 0;
static mut PIN: ([u8; 8], usize) = ([0; 8], 0);
/// When the phone got into the network.
static mut SINCE: u32 = 0;
/// When something is due: from, ms.
static mut DUE: Option<(u32, u32)> = None;
static mut OUT: Out = Out { to: [0; 24], to_len: 0, text: [0; TEXT], len: 0 };
static mut OUT_FULL: bool = false;
static mut REFERENCE: u8 = 0;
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
        (DIAL, ORDER) = (None, None);
        PIN.0[..pin.len()].copy_from_slice(pin.as_bytes());
        PIN.1 = pin.len();
    }
    let ok = task::start(run);
    if !ok {
        set(NetState::Broken);
    }
    ok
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
        if n.state != NetState::Home || *full || n.sending == Sending::Waiting || to.len() > out.to.len() || text.len() > TEXT {
            return false;
        }
        out.to[..to.len()].copy_from_slice(to.as_bytes());
        out.text[..text.len()].copy_from_slice(text.as_bytes());
        (out.to_len, out.len, *full) = (to.len() as u8, text.len() as u16, true);
        n.sending = Sending::Waiting;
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
        if n.state != NetState::Home || n.call.alive() {
            return false;
        }
        n.call = PhoneCall { state: CallState::Dialling, ..described(Some(&number)) };
        // SAFETY: masked
        unsafe { (DIAL, ORDER) = (Some(number), None) };
        true
    })
}

pub fn command(order: Order) {
    // SAFETY: masked
    masked(|| unsafe {
        if state().call.alive() {
            ORDER = Some(order);
        }
    })
}

fn described(number: Option<&Address>) -> PhoneCall {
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
    // SAFETY: in the job
    unsafe { (*(&raw mut ORDER)).take() }
}

/// The loudness of a call for the DSP, 1 = quietest. The user makes it louder, step by step.
static mut VOLUME: u16 = 1;
/// Stock's range: the table has nine gains, the last is 0 dB.
const LOUDEST: u16 = 9;

pub(super) fn volume() -> u16 {
    unsafe { VOLUME }
}
pub(super) fn louder(up: bool) {
    // SAFETY: in the job
    unsafe { VOLUME = if up { (VOLUME + 1).min(LOUDEST) } else { (VOLUME - 1).max(1) } }
    state().call.volume = volume() as u8;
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
                codec::follow(false);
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
        // an order meant for a call before this one
        order();
    }
    if now == CallState::Active {
        if call.state != now {
            unsafe { TALK = millis() };
        }
        call.seconds = millis().wrapping_sub(unsafe { TALK }) / 1000;
    }
    (call.state, call.cause, call.volume) = (now, c.cause, volume() as u8);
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
    let found = crate::sim::identify(slot as usize, core::str::from_utf8(&pin[..n]).unwrap_or(""), &mut card);
    unsafe { PIN = ([0; 8], 0) };
    state().card = card.state;
    let Some((mut sim, imsi)) = found else { return set(NetState::NoCard) };
    set(NetState::Broken);
    let centre = attach::centre(&mut sim);
    session(|p| serve(p, &mut sim, imsi, centre.as_ref()));
    hung_up();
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
fn to_send() -> bool {
    // SAFETY: in the job
    unsafe { OUT_FULL }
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
            while millis().wrapping_sub(t) < SEARCH_AGAIN && !stopping() {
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
        let speaker = crate::audio::speaker_enabled();
        let (why, talk) = if called {
            (Why::Paged, Talk::Short(None))
        } else if let Some(to) = unsafe { (*(&raw mut DIAL)).take() } {
            // given up before it began, or no longer in the network
            if !here || matches!(order(), Some(Order::HangUp)) {
                hung_up();
                continue;
            }
            (Why::Call, Talk::Call(to))
        } else if is_due() && !speaker {
            let reason = match (first, here) {
                (true, _) => Reason::SwitchedOn,
                (_, true) => Reason::Periodic,
                _ => Reason::Moved,
            };
            (Why::Register, Talk::Register(reason))
        } else if to_send() && here && !speaker {
            // SAFETY: in the job. It is never sent twice, whatever happens now.
            let (out, reference) = unsafe {
                REFERENCE = REFERENCE.wrapping_add(1);
                OUT_FULL = false;
                (&*(&raw const OUT), REFERENCE)
            };
            let text = |b| core::str::from_utf8(b).unwrap_or("");
            match centre.and_then(|c| attach::message(c, text(&out.to[..out.to_len as usize]), text(&out.text[..out.len as usize]), reference)) {
                Some(m) => (Why::Short, Talk::Short(Some((m, reference)))),
                None => {
                    state().sending = Sending::Failed;
                    continue;
                }
            }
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
                let ready = is_due() || here && to_send();
                called || moved || unsafe { core::ptr::read_volatile(&raw const USED) } || here && to_call() || ready && !crate::audio::speaker_enabled()
            }, |_, _, _| false);
            let now = state().lost;
            if now.0 - now.1 > lost.0 - lost.1 || p.stay.1 > p.stay.0 {
                cell = None;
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
        fails = if register && outcome == Outcome::Failed && state().trail[0].stage.0 == 4 { fails + 1 } else { 0 };
        let shun = fails == 2;
        if shun {
            fails = 0;
            unsafe { attach::SHUNNED = c.radio & 0x3ff };
        }
        let next = match (register, outcome) {
            (false, Outcome::Refused(cause)) if why == Why::Short => {
                state().sending = Sending::Refused(cause);
                // the network does not know us any more (GSM 04.08, 10.5.3.6)
                (cause == 4).then_some(Next::Again(0))
            }
            (false, Outcome::Failed | Outcome::Refused(_)) => {
                if why == Why::Short {
                    state().sending = Sending::Failed;
                }
                None
            }
            (false, o) => {
                match o {
                    Outcome::Sent => state().sending = Sending::Sent,
                    Outcome::Unsure if why == Why::Short => state().sending = Sending::Unsure,
                    _ => {}
                }
                // any contact counts as a report
                Some(Next::Rest(access.again))
            }
            (true, o) => {
                if o == Outcome::Registered {
                    state().reports.1 += 1;
                    if first {
                        unsafe { SINCE = millis() };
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
