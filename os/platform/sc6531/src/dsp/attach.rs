//! Connections with the card's own network: find one of its cells, ask for a channel, hold the connection there until
//! the network has answered. Registers, sends a short message or takes one. **All but `Job::Listen` transmit**, at most
//! `LIMIT` or `SEND_LIMIT` times in one start of the phone.
//!
//! Records, data and commands are the stock firmware's (docs/GSM.md, E-035 to E-067).
use super::*;
use sc_gsm::cc::Call;
use sc_gsm::channel::{Channels, Sequence, Use, dsp_number};
use sc_gsm::mm::{Phone, Reason};
use sc_gsm::register::{CARRIED, Connection, Outcome, Step};
use sc_gsm::relay::{self, Rp};
use sc_gsm::rr::{Assignment, Channel};
use sc_gsm::ss::Dialogue;
use sc_gsm::system::Cell;
use sc_gsm::tpdu::Address;
use sc_hal::dsp::{Attach, AttachResult, Job, Order, Traffic};
use sc_hal::sim::SimProbe;

const LIMIT: u8 = 5;
static mut TRIED: u8 = 0;
static mut ANSWERED: u8 = 0;
const SEND_LIMIT: u8 = 3;
static mut SENT: u8 = 0;
/// Channel requests of all connections together.
const ASK_CAP: u8 = 40;
/// Who we are to the network since the last registration, and the cipher key. Only here, never stored.
pub(super) static mut REGISTERED: Option<(Phone, [u8; 8])> = None;
/// Frames to wait for a call of the network, about a minute.
pub(super) const WAIT_FRAMES: u32 = 13_000;
/// Frames between two checks of the cell's timing, and between two of its level.
const CHECK_EVERY: u32 = 204;
const LEVEL_EVERY: u32 = 102;
/// Bad blocks in a row after which the cell counts as lost, about a second.
const LOST: u8 = 40;
/// `Job::Listen` checks the timing every other time, to compare.
static mut FOLLOW: bool = false;
/// Rounds of `clear`, half a second each.
const ROUNDS: u8 = 20;
/// Channels where the card's network was heard since the phone started: looked at first.
static mut KNOWN: [u16; 8] = [0; 8];
/// Cells of ours whose channels came to nothing twice, the latest first: looked at last. With only one kept, two such
/// cells took turns and the phone never got to a third.
pub(super) static mut SHUNNED: [u16; 4] = [0; 4];
/// Channels searched, strongest first: up to two minutes when all are.
const LOOK_AT: usize = 240;
/// Prefer usable GSM 900 cells while registration on DCS 1800 is unreliable (docs/GSM.md E-130).
const PREFERRED_LEVEL: u16 = 28 * 16;
/// System Information 1 and 3 come at least every 8 multiframes.
const READ_FRAMES: u32 = 51 * 10;
/// The cells of the card's network may be far: one careful request, then as strong as the cell allows, like any phone.
const LEVELS: [u8; ASK_LIMIT as usize] = [5, 0, 0, 0, 0];
/// Longest stay on the given channel; the procedure's own clocks end it earlier.
const LINE_MS: u32 = 70_000;
/// The DSP takes a frame every 4.6 ms.
const STOPPED_MS: u32 = 1000;
/// Two places for a new timing advance. Stock 0x36a7e.
pub(super) const TIMING: usize = 0x3e4 / 2;
/// What a traffic channel carries. Stock 0x37a06.
pub(super) const MODE: usize = 0x3e8 / 2;
/// Where ciphering starts. Stock 0x36362.
const CIPHER_FROM: usize = 0x3f0 / 2;
/// Bit of a record's word 1: ciphering starts here.
const CIPHER_HERE: u16 = 0x100;
/// Refusal of a short message: no room, the network keeps it (GSM 04.11, 8.2.5.4).
const NO_ROOM: u8 = 22;
/// NV record with the IMEI of slot 1.
const IMEI: u16 = 5;

pub(super) struct Found {
    pub radio: u16,
    pub sync: [u16; 11],
    pub offset: u32,
}

/// What a connection is for.
pub(super) enum Talk {
    Register(Reason),
    Leave,
    /// Our short message with its reference; None = the network called.
    Short(Option<(relay::Message, u8)>),
    Call(Address),
    /// A code of the user.
    Services(Dialogue),
}

/// Find the network of the card in `slot`, then do the `job` there, once.
pub fn attach(slot: usize, pin: &str, job: Job) -> Attach {
    let mut card = SimProbe::default();
    let Some((mut sim, imsi)) = crate::sim::identify(slot, pin, &mut card) else {
        return Attach { card, ..Attach::default() };
    };
    let mut a = Attach { card, ..Attach::default() };
    // SAFETY: one thread, never touched by an interrupt
    let known = unsafe { REGISTERED }.filter(|(p, _)| p.imsi == imsi);
    let mut talk = Talk::Register(Reason::SwitchedOn);
    if let Job::Send { to, text } = job {
        // before anything is sent, so that a message that cannot go costs nothing
        // SAFETY: as above
        let reference = unsafe { SENT } + 1;
        let Some(m) = centre(&mut sim).and_then(|c| message(&c, to, text, 1, reference, reference)) else {
            a.result = AttachResult::BadMessage;
            return a;
        };
        talk = Talk::Short(Some((m, reference)));
    }
    let p = session(|p| {
        let mut number = p.frame_next;
        let Some(mut cell) = home(p, &mut a, imsi.as_str(), &mut number) else { return };
        let access = Access::from_type3(&p.system[2]);
        let Some(access) = access.filter(|x| x.allows(0x3ff) && x.closed & 0x3ff == 0) else {
            a.closed = true;
            return;
        };
        if job == Job::Listen {
            // SAFETY: as above
            p.follow = unsafe {
                FOLLOW = !FOLLOW;
                !FOLLOW
            };
            p.stay = (0, 0);
            common_blocks(p, &mut cell, &mut number, WAIT_FRAMES, |_, _, _| false, |_, _, _| false);
            return;
        }
        if crate::audio::speaker_enabled() {
            return;
        }
        let (phone, key) = if job == Job::Register {
            (phone(imsi), [0; 8])
        } else {
            let here = &p.system[2][5..10];
            let Some(k) = known.filter(|(p, _)| p.area.is_some_and(|area| area == here)) else {
                a.result = AttachResult::Unknown;
                return;
            };
            k
        };
        let why = match job {
            Job::Send { .. } => Why::Short,
            Job::Receive => Why::Paged,
            _ => Why::Register,
        };
        if why == Why::Paged {
            let mut called = false;
            p.follow = true;
            common_blocks(p, &mut cell, &mut number, WAIT_FRAMES, |_, b, _| {
                called = sc_gsm::rr::paged(b, &phone);
                called
            }, |_, _, _| false);
            if !called {
                a.result = AttachResult::Silence;
                return;
            }
            talk = Talk::Short(None);
        }
        // a call must be answered at once
        if why != Why::Paged && !clear(p, &mut a, &mut cell, &mut number) {
            a.result = AttachResult::Weak;
            return;
        }
        // counted before anything else, so that no failure leads to more
        // SAFETY: as above
        let (count, limit) = unsafe {
            match why {
                Why::Register | Why::Leave => (&mut *(&raw mut TRIED), LIMIT),
                // calls are made by the service only, never by this job
                Why::Call | Why::Services | Why::Data => return,
                Why::Short => (&mut *(&raw mut SENT), SEND_LIMIT),
                Why::Paged => (&mut *(&raw mut ANSWERED), LIMIT),
            }
        };
        if *count >= limit {
            return;
        }
        *count += 1;
        let Some(channel) = request(p, &mut cell, access, why, &mut number) else { return };
        let Some(mut line) = Line::new(p, &mut a, phone, key, channel, &access, &cell, number, talk) else { return };
        line.run(&mut sim);
        let (phone, key) = (line.phone, line.key);
        // SAFETY: as above
        unsafe { REGISTERED = phone.area.is_some().then_some((phone, key)) };
        // whatever is still queued is empty
        until(60, || queued() == 0);
    });
    a.dsp = p;
    a
}

/// The phone with this card, not known to the network yet.
pub(super) fn phone(imsi: sc_gsm::bcd::Digits) -> Phone {
    let mut phone = Phone::new(imsi);
    // given to the network only when it asks
    phone.imei = nv(IMEI).and_then(|r| r.get(..8)).map(|b| sc_gsm::bcd::Digits::unpack_from(b, 1)).filter(|d| d.len() == 15);
    // the same without its check digit, then the version of the software: ours, the first
    phone.imei_version = phone.imei.and_then(|d| {
        let mut v = *b"0000000000000001";
        v[..14].copy_from_slice(&d.as_str().as_bytes()[..14]);
        sc_gsm::bcd::Digits::new(core::str::from_utf8(&v).ok()?)
    });
    phone
}

/// Wait until about two multiframes in a row are read without trouble.
pub(super) fn clear(p: &mut DspProbe, a: &mut Attach, cell: &mut Found, number: &mut u32) -> bool {
    for round in 1..=ROUNDS {
        p.stay = (0, 0);
        common_blocks(p, cell, number, 2 * 51, |_, _, _| false, |_, _, _| false);
        a.air = (p.stay.0, p.stay.1, round);
        if p.stay.1 <= 1 && p.stay.0 >= 10 {
            p.stay = (0, 0);
            return true;
        }
    }
    false
}

/// What a block of the main channel is, as `Attach::talk` shows it.
fn letter(b: &[u8; 23]) -> u8 {
    let c = match b[1] {
        3 if b[2] >> 2 == 0 => b'.',
        c if c & 1 == 0 => b'I',
        c if c & 3 == 1 => match c & 15 {
            1 => b'R',
            5 => b'N',
            _ => b'J',
        },
        c => match c & !0x10 {
            0x2f => b'S',
            0x63 => b'U',
            0x43 => b'D',
            0x0f => b'M',
            _ => b'?',
        },
    };
    if b[0] >> 2 & 7 == 3 { c.to_ascii_lowercase() } else { c }
}

/// The short message service centre, from the card. That takes too long while the DSP waits for its next frames.
pub(super) fn centre(sim: &mut sc_gsm::sim::Sim<crate::sim::Controller>) -> Option<sc_gsm::tpdu::Address> {
    use sc_gsm::sim::file;
    sim.select_dir(file::DF_TELECOM).ok()?;
    let centre = sim.sms_centre().ok()?;
    sim.select_dir(file::DF_GSM).ok()?;
    centre
}

/// The relay message for part `part` (from 1) of a text; `whole` is the same for all its parts.
pub(super) fn message(centre: &sc_gsm::tpdu::Address, to: &str, text: &str, part: u8, reference: u8, whole: u8) -> Option<relay::Message> {
    use sc_gsm::tpdu;
    let plan = tpdu::plan(text)?;
    let m = tpdu::submit(&tpdu::Address::new(to)?, text, &plan, part, reference, whole, false)?;
    relay::send(0, reference, centre, m.bytes())
}

/// Go through the strongest channels until a cell belongs to the network in `imsi`.
pub(super) fn home(p: &mut DspProbe, a: &mut Attach, imsi: &str, number: &mut u32) -> Option<Found> {
    let mut strongest = [(0, 0); LOOK_AT];
    p.frame_next = *number;
    levels(p, &mut strongest);
    *number = p.frame_next;
    // SAFETY: one thread, never touched by an interrupt
    let (known, shunned) = unsafe { (KNOWN, SHUNNED) };
    let mut seen = 0;
    let first = strongest.iter().filter(|s| known.contains(&s.0));
    let rest = strongest.iter().filter(|s| !known.contains(&s.0) && !drowned(&strongest, s));
    let candidates = first.chain(rest).filter(|s| !shunned.contains(&s.0));
    let preferred = |&&(channel, level): &&(u16, u16)| {
        level >= PREFERRED_LEVEL && matches!(channel, 1..=124 | 499..=547)
    };
    let last = strongest.iter().filter(|s| shunned.contains(&s.0));
    let ordered = candidates.clone().filter(preferred).chain(candidates.filter(|s| !preferred(s))).chain(last);
    for &(channel, level) in ordered.filter(|s| s.0 != 0) {
        feed_watchdog();
        if service::stopping() {
            return None;
        }
        a.looked += 1;
        a.weakest = (level >> 4) as u8;
        let radio = tune(channel, level);
        let Some(sync) = look(p, number, radio, if known.contains(&channel) { 4 } else { 2 }) else { continue };
        let mut cell = Found { radio, sync, offset: network_offset(&sync) };
        p.system = Default::default();
        common_blocks(p, &mut cell, number, READ_FRAMES, |p, b, _| {
            if b[1] == 6 {
                if let Some(s) = b[2].checked_sub(0x19).and_then(|i| p.system.get_mut(i as usize)) {
                    *s = *b;
                }
            }
            // another network's cell needs no closer look
            Cell::from_type3(&p.system[2]).is_some_and(|c| p.system[0][2] != 0 || !is_home(&c, imsi))
        }, |_, _, _| false);
        let Some(c) = Cell::from_type3(&p.system[2]) else { continue };
        a.found += 1;
        // the strongest of each network; the last place is for the latest
        if a.cells[..seen].iter().any(|s| (s.2, s.3) == (c.country, c.network)) {
            continue;
        }
        seen = seen.min(a.cells.len() - 1);
        a.cells[seen] = (arfcn(channel), (level >> 4) as u8, c.country, c.network);
        if is_home(&c, imsi) {
            a.home = Some(seen as u8);
            if let Some(i) = known.iter().position(|&k| k == 0 || k == channel) {
                // SAFETY: as above
                unsafe { KNOWN[i] = channel };
            }
            return Some(cell);
        }
        seen += 1;
    }
    None
}

/// A neighbour more than 9 dB stronger leaves nothing to read (GSM 05.05, 6.3).
fn drowned(all: &[(u16, u16)], s: &(u16, u16)) -> bool {
    all.iter().any(|n| n.0.abs_diff(s.0) == 1 && n.1 > s.1 + 9 * 16)
}

fn is_home(c: &Cell, imsi: &str) -> bool {
    let digit = |at: usize, n: usize| imsi.get(at..at + n).and_then(|s| s.parse().ok());
    digit(0, 3) == Some(c.country) && digit(3, if c.long_network { 3 } else { 2 }) == Some(c.network)
}

pub(super) fn feed_watchdog() {
    // in the background it watches over the main program
    if crate::watchdog::enabled() && !crate::task::inside() {
        crate::watchdog::feed();
    }
}

pub(super) fn arfcn(number: u16) -> u16 {
    match number {
        125..=498 => number + 387,
        499..=547 => number + 476,
        _ => number,
    }
}

/// Read the broadcast and common channels for `frames` frames or until `block` returns true. `free` may queue a
/// record of its own for a frame without a block (our number, the network's); false = it did not.
pub(super) fn common_blocks(p: &mut DspProbe, cell: &mut Found, number: &mut u32, frames: u32, mut block: impl FnMut(&mut DspProbe, &[u8; 23], u32) -> bool, mut free: impl FnMut(&mut DspProbe, u32, u32) -> bool) {
    let mut r = record(NORMAL, 0, 0);
    r[4] = (cell.sync[9] >> 10 & 7) << 8;
    r[6] = cell.radio;
    r[10] = 0x1ff;
    let (mut start, mut t) = (*number, millis());
    let mut frames = frames;
    let mut level = 0;
    let mut done = 0;
    let long = frames >= WAIT_FRAMES;
    let (mut check, mut measure) = (start + CHECK_EVERY, start + LEVEL_EVERY);
    let gains = gains().unwrap_or([0, 15, 30]);
    let mut gain = gains[1];
    let mut part = 4;
    let mut lost = 0;
    // where to begin when the cell is lost: a way that led to nothing readable is not tried again
    let mut begin = 0;
    p.first_sync = [cell.sync[5], cell.sync[6], cell.sync[7], cell.sync[8]];
    while number.wrapping_sub(start) < frames && millis().wrapping_sub(t) < frames * 5 + 200 && !service::stopping() {
        feed_watchdog();
        let e = event();
        service::try_sound(e);
        if let Some(e) = e {
            service::heard(e);
            note(p, e);
        }
        let at = ((done + number.wrapping_sub(start)) / (WAIT_FRAMES / 6 + 1)) as usize % 6;
        while let Some([channel, value, _, state]) = level_answer() {
            if channel != cell.radio & 0x3ff {
                continue;
            }
            let w = &mut p.watch[at];
            w.states[(state as usize).min(3)] += 1;
            gain = other_gain(&gains, gain, state).unwrap_or(gain);
            if state == 1 {
                level = value;
                let v = (value.wrapping_add(8) >> 4).min(63) as u8;
                service::level(v);
                // the cell may get weaker or stronger while we stay
                let fit = tune(channel, value);
                if (fit >> 10).abs_diff(r[6] >> 10) >= 3 {
                    (r[6], cell.radio) = (fit, fit);
                }
                w.level = if w.level == (0, 0) { (v, v) } else { (w.level.0.min(v), w.level.1.max(v)) };
            }
        }
        if let Some((w, b)) = answer_words() {
            let (kind, good, ours) = (w[0], w[1] == 0, w[2] as u32 | (w[3] as u32 & 0xff) << 16);
            if kind == SYNC {
                let s = &mut p.watch[at];
                if good {
                    s.sync.0 += 1;
                    s.words = [w[5], w[6], w[8]];
                    s.timing = w[7] as i16;
                } else {
                    s.sync.1 += 1;
                }
            }
            if kind == BROADCAST {
                let s = &mut p.watch[at];
                *(if good { &mut s.good } else { &mut s.bad }) += 1;
                s.gain = (r[6] >> 10) as u8;
                service::block(good);
                lost = if good { 0u8 } else { lost.saturating_add(1) };
                if good {
                    begin = 0;
                }
                let count = if good { &mut p.stay.0 } else { &mut p.stay.1 };
                *count += 1;
                if good && block(p, &b, (ours + cell.offset) % HYPERFRAME) {
                    return;
                }
            }
        }
        if long && part == 4 && lost >= LOST {
            // nothing comes any more: find the cell's bursts again
            lost = 0;
            p.again.0 += 1;
            let channel = cell.radio & 0x3ff;
            let fresh = if level != 0 { tune(channel, level) } else { r[6] };
            let mut found = None;
            for way in begin..4 {
                feed_watchdog();
                if way == 3 {
                    // the frames are counted from the start again
                    let gone = number.wrapping_sub(start);
                    if gone >= frames || !restart(p) {
                        return;
                    }
                    done += gone;
                    *number = p.frame_next;
                    (start, t, frames) = (*number, millis(), frames - gone);
                    (check, measure) = (start + CHECK_EVERY, start + LEVEL_EVERY);
                }
                found = look_as(p, number, if way < 2 { r[6] } else { fresh }, 2, (way == 1) as u16);
                if found.is_some() {
                    p.ways[way] += 1;
                    service::way(way);
                    begin = (way + 1).min(3);
                    if way >= 2 {
                        (r[6], cell.radio) = (fresh, fresh);
                    }
                    break;
                }
            }
            if let Some(sync) = found {
                // the same cell, or one that hides it
                if sync[9] >> 10 & 0x3f == cell.sync[9] >> 10 & 0x3f {
                    p.again.1 += 1;
                }
                (cell.sync, cell.offset) = (sync, network_offset(&sync));
                r[4] = (sync[9] >> 10 & 7) << 8;
            }
            service::lost(found.is_some());
            if crate::task::inside() && found.is_none() {
                return;
            }
            continue;
        }
        if queued() >= 4 {
            rest();
            continue;
        }
        if queued() == 0 && *number > start + 8 {
            service::gap();
        }
        let frame = (*number + cell.offset) % HYPERFRAME;
        // a try of the speech channel leaves only the first block of 51 frames, to see how well we still hear
        let speech = service::try_speech();
        if part == 4 && if speech { frame % 51 == 2 } else { matches!(frame % 51 % 10, 2 | 6) && frame % 51 < 50 } {
            part = 0;
        }
        if part < 4 {
            r[1] = ((*number >> 16) as u16) << 9 | BROADCAST << 4 | part;
            r[2] = *number as u16;
            push(&r, &[0xffff; 3]);
            part += 1;
        } else if speech && service::speech_record(*number, frame, &r) {
        } else if long && p.follow && frame % 51 == 11 && *number >= check {
            // the DSP keeps its timing by these, stock 0x591e6
            check = *number + CHECK_EVERY;
            let mut c = record(CHECK, *number, 0);
            c[1] |= SYNC << 4;
            c[4] = 0xff;
            c[6] = r[6];
            c[10] = 0x1ff;
            push(&c, &[0xffff; 3]);
        } else if long && frame % 51 == 10 && *number >= measure {
            measure = *number + LEVEL_EVERY;
            queue_channels(MEASURE, *number, 0, &[(gain as u16) << 10 | cell.radio & 0x3ff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]);
        } else if !free(p, *number, frame) {
            queue(IDLE, *number, 0);
        }
        *number += 1;
    }
}

/// The next received block: kind, good, our number of its last frame, data.
fn answer() -> Option<(u16, bool, u32, [u8; 23])> {
    let (w, block) = answer_words()?;
    Some((w[0], w[1] == 0, w[2] as u32 | (w[3] as u32 & 0xff) << 16, block))
}

/// The receive gain on a channel of our own. The cell may send weaker there than on its first channel, by which the
/// gain was chosen: when nothing can be read, others are tried in turn.
pub(super) struct Gain {
    first: u8,
    pub now: u8,
    bad: u8,
    tried: u8,
    /// The last 8 blocks, a bit set for each bad one.
    past: u8,
}

impl Gain {
    /// Lower is more gain (docs/GSM.md E-042).
    const TRY: [i8; 5] = [0, -4, -8, 4, -12];

    pub fn new(radio: u16) -> Self {
        let first = (radio >> 10) as u8;
        Self { first, now: first, bad: 0, tried: 0, past: 0 }
    }

    /// What we tell the cell: the level measured on its first channel, and the quality by the blocks lost. The DSP is
    /// not known to give either for a channel of our own. Cells that got "not measured" went silent for us after 2 s.
    fn report(&self) -> (u8, u8) {
        (self.first + super::GAIN_BELOW as u8, [0, 3, 5, 7][self.past.count_ones().min(3) as usize])
    }

    pub fn heard(&mut self, good: bool) {
        self.past = self.past << 1 | !good as u8;
        self.bad = if good { 0 } else { self.bad + 1 };
        if self.bad == 3 {
            self.bad = 0;
            self.tried = (self.tried + 1) % Self::TRY.len() as u8;
            self.now = self.first.saturating_add_signed(Self::TRY[self.tried as usize]).min(super::GAIN_MAX as u8);
        }
    }
}

/// The same with all its words.
fn answer_words() -> Option<([u16; 21], [u8; 23])> {
    let w = burst::<21>()?;
    Some((w, core::array::from_fn(|i| w[9 + i / 2].to_be_bytes()[i % 2])))
}

/// Ask for a channel, as often as the cell allows.
pub(super) fn request(p: &mut DspProbe, cell: &mut Found, access: Access, why: Why, number: &mut u32) -> Option<Channel> {
    // both ends of `common_blocks` need it
    let (channel, sync) = (cell.radio & 0x3ff, cell.sync);
    let requests = core::cell::RefCell::new(Requests::new(access, LEVELS, why, ASK_CAP));
    let mut given = None;
    let frames = ASK_EVERY * (access.tries.min(ASK_LIMIT) as u32 + 1);
    common_blocks(p, cell, number, frames, |p, b, _| {
        given = requests.borrow().answer(p, b);
        p.asked.answered != 0
    }, |p, ours, frame| {
        let mut q = requests.borrow_mut();
        let now = frame % 51 == 20 && ours >= q.next && p.asked.answered == 0 && p.asked.sent < access.tries;
        now && q.send(p, ours, frame, channel, &sync)
    });
    given
}

/// The connection on the channel the network gave.
pub(super) struct Line<'a> {
    p: &'a mut DspProbe,
    a: &'a mut Attach,
    pub phone: Phone,
    connection: Connection,
    sequence: Sequence,
    offset: u32,
    gain: Gain,
    band: u16,
    pub number: u32,
    /// Where nothing is cut in the middle, both directions start.
    live: bool,
    /// The data of the block to be sent next is with the DSP, on the main and on the slow channel: beside speech a block of
    /// the slow one takes 104 frames, with many others in between.
    ready: bool,
    slow_ready: bool,
    /// A block of the slow channel has begun since we came here. Stock 0x5b89a.
    slow_live: bool,
    step: Option<Step>,
    pub key: [u8; 8],
    /// The algorithm in use, 0 = none.
    algorithm: u8,
    /// The DSP has to be told what the channel carries.
    mode: bool,
    /// The frequencies of the channel before this one.
    before: Option<Sequence>,
    power: u8,
    /// Level and timing the DSP has, None = none yet, and the place for the next.
    power_set: Option<u8>,
    timing_set: Option<u8>,
    places: (u8, u8),
    /// The last block was not the end of its message.
    more: bool,
    /// The first frame of the connection.
    began: u32,
    /// When there was last room for a frame, and how far the sound was.
    moved: (u32, u8),
    /// Figures of a call, for the test page.
    traffic: Traffic,
    pub voice: super::voice::Voice,
}

impl<'a> Line<'a> {
    pub fn new(p: &'a mut DspProbe, a: &'a mut Attach, mut phone: Phone, key: [u8; 8], channel: Channel, access: &Access, cell: &Found, number: u32, talk: Talk) -> Option<Self> {
        let channels = Channels::from_type1(&p.system[0]).or(Channels::parse(&[0; 16]))?;
        let sequence = Sequence::new(&channel.hop, &channels).filter(|s| known(s, &channel))?;
        a.hops = if matches!(channel.hop, Hop::Fixed(_)) { 1 } else { channels.count().min(255) as u8 };
        let (offset, order) = if let Hop::Hopping { offset, sequence, .. } = channel.hop { (offset, sequence) } else { (0, 0) };
        a.channel = [channel.kind, channel.slot, channel.training, sequence.count() as u8, order, offset, a.hops, p.system[0][3]];
        let frame = (number + cell.offset) % HYPERFRAME;
        let connection = match talk {
            Talk::Register(reason) => Connection::new(channel, access, &phone.location_update(reason), frame),
            Talk::Leave => Connection::leave(channel, access, &phone.leaving(), frame),
            Talk::Call(number) => Connection::call(channel, access, &phone.call(), frame, Call::to(number)),
            Talk::Services(d) => Connection::services(channel, access, &phone.services(), frame, d),
            Talk::Short(out) => {
                let first = if out.is_some() { phone.short_message() } else { phone.paging_answer() };
                Connection::short(channel, access, &first, frame, out)
            }
        };
        let band = sequence.channel(&channel.hop, 0);
        // the answered request was loud enough; a little more, because the whole block has to arrive
        let used = p.asked.levels[(p.asked.answered as usize).clamp(1, 5) - 1];
        // the first request put its level in place 1, the next in 0, and so on
        let last_place = p.asked.sent & 1;
        Some(Line {
            connection,
            power: uplink::level(band, access.power, used.saturating_sub(5)),
            p, a, phone, sequence, band, number,
            offset: cell.offset,
            gain: Gain::new(cell.radio),
            live: false,
            ready: false,
            slow_ready: false,
            slow_live: false,
            began: 0,
            moved: (millis(), 0),
            step: None,
            key,
            algorithm: 0,
            mode: false,
            before: None,
            power_set: None,
            timing_set: None,
            places: (last_place ^ 1, 1),
            more: false,
            traffic: Traffic { release: 0xff, ..Default::default() },
            voice: Default::default(),
        })
    }

    /// Hold the connection to its end.
    pub fn run(&mut self, sim: &mut sc_gsm::sim::Sim<crate::sim::Controller>) -> Outcome {
        let (t, start) = (millis(), self.number);
        self.began = start;
        let mut end = None;
        let mut left = false;
        while millis().wrapping_sub(t) < LINE_MS || (self.connection.call.is_some() || self.connection.dialogue.is_some()) && self.number < HYPERFRAME - 1000 {
            self.turn();
            match self.step.take() {
                Some(Step::Authenticate { key, random }) => {
                    let Ok((answer, cipher_key)) = crate::sim::authenticate(sim, &random, &mut || self.turn()) else { break };
                    self.key = cipher_key;
                    self.a.proved = true;
                    self.connection.authenticated(&mut self.phone, key, answer);
                }
                Some(Step::Arrived) => {
                    left = !self.taken();
                    self.connection.take(left.then_some(NO_ROOM));
                }
                Some(Step::Assigned(to)) => match { self.traffic.orders += 1; self.frequencies(&to) } {
                    Ok(s) => {
                        self.connection.moved(&to);
                        self.before = Some(core::mem::replace(&mut self.sequence, s));
                        self.arrive();
                        self.power = uplink::level(self.band, 0, to.power);
                        // without a word about it the DSP goes on ciphering as before
                        if let Some(c) = to.cipher {
                            self.algorithm = if c & 1 != 0 { (c >> 1 & 7) + 1 } else { 0 };
                            if self.algorithm != 0 {
                                self.cipher(self.algorithm);
                            }
                        }
                        self.traffic = Traffic {
                            slot: to.channel.slot,
                            training: to.channel.training,
                            hops: !matches!(to.channel.hop, Hop::Fixed(_)),
                            radio: self.band,
                            mode: to.mode,
                            cipher: (self.algorithm, to.cipher.is_some()),
                            ..self.traffic
                        };
                    }
                    Err(cause) => {
                        self.traffic.refused = cause;
                        self.connection.refuse(cause);
                    }
                },
                Some(Step::Back) => {
                    if let Some(s) = self.before.take() {
                        self.sequence = s;
                    }
                    self.arrive();
                    self.traffic.back = true;
                }
                Some(Step::Mode) => self.mode = true,
                Some(Step::Done(o)) => {
                    end = Some(o);
                    self.a.result = match o {
                        Outcome::Registered => AttachResult::Registered,
                        Outcome::Refused(cause) => AttachResult::Refused(cause),
                        Outcome::Failed => AttachResult::Failed,
                        Outcome::Sent => AttachResult::Sent,
                        Outcome::Unsure => AttachResult::Unsure,
                        Outcome::Received if left => AttachResult::Left,
                        Outcome::Received => AttachResult::Received,
                        // the service looks at the outcome itself
                        Outcome::Left | Outcome::Called | Outcome::Served => AttachResult::None,
                    };
                    break;
                }
                _ => {}
            }
        }
        self.a.frames = self.number - start;
        if self.connection.call.is_some() {
            let t = &mut self.traffic;
            (t.power, t.advance, t.talk) = (self.power, self.connection.channel.advance, self.a.talk);
            (t.linked, t.deaf) = (self.connection.settled(), self.connection.deaf());
            (t.lasted, t.why, t.blocks) = (tenths(start, self.number).max(1), self.connection.why, [self.a.main, self.a.slow]);
            service::traffic(*t);
        }
        if let Some(d) = &mut self.connection.dialogue {
            d.cut();
            service::dialogue(d);
        }
        (self.a.power, self.a.advance) = (self.power, self.connection.channel.advance);
        end.unwrap_or_else(|| self.connection.cut())
    }

    /// The frequencies of a new channel, or why it cannot be used (GSM 04.08, 10.5.2.31).
    fn frequencies(&self, to: &Assignment) -> Result<Sequence, u8> {
        if matches!(to.channel.kind, 2 | 3) {
            return Err(8);
        }
        if !CARRIED.contains(&to.mode) {
            return Err(9);
        }
        let s = match (&to.list, &to.cell) {
            (Some(list), _) => Sequence::through(list),
            (None, Some(cell)) => Sequence::new(&to.channel.hop, cell),
            (None, None) => Channels::from_type1(&self.p.system[0]).or(Channels::parse(&[0; 16])).and_then(|c| Sequence::new(&to.channel.hop, &c)),
        };
        s.filter(|s| known(s, &to.channel)).ok_or(10)
    }
    /// On another channel: everything the DSP keeps for it is new.
    fn arrive(&mut self) {
        self.band = self.sequence.channel(&self.connection.channel.hop, 0);
        (self.live, self.ready, self.more, self.mode) = (false, false, false, true);
        (self.slow_ready, self.slow_live) = (false, false);
        (self.power_set, self.timing_set) = (None, None);
        // no silent pauses of ours. Stock 0x54e86 on every new channel
        send([0xd, 0, 0, 0, 0]);
        service::voice(0);
    }

    /// Keep the text of the message that came, behind that of an earlier one. False if it cannot be read or shown as a whole:
    /// then the network keeps it.
    fn taken(&mut self) -> bool {
        use sc_gsm::tpdu::{Alphabet, Deliver, Sender};
        let Some(Rp::Data { tpdu, .. }) = self.connection.arrived() else { return false };
        if crate::task::inside() {
            return service::keep(tpdu);
        }
        let Some(m) = Deliver::parse(tpdu) else { return false };
        let a = &mut *self.a;
        let (mut letters, mut bytes) = (0, 0);
        m.text(&mut |c| (letters, bytes) = (letters + 1, bytes + c.len_utf8()));
        let mut n = a.text_len as usize;
        let text = a.text.as_flattened_mut();
        let before = core::str::from_utf8(&text[..n]).map_or(0, |t| t.chars().count());
        if before + letters > sc_hal::dsp::TEXT_SHOWN || n + bytes > text.len() {
            return false;
        }
        m.text(&mut |c| {
            if n + c.len_utf8() <= text.len() {
                n += c.encode_utf8(&mut text[n..]).len();
            }
        });
        a.text_len = n as u16;
        a.data_len = if m.alphabet == Alphabet::Data { m.data().len() as u8 } else { 0 };
        a.part = m.concat.map_or((1, 1), |c| (c.part, c.parts));
        n = 0;
        let sender = &mut a.sender;
        let mut add = |c: char| {
            if n + c.len_utf8() <= sender.len() {
                n += c.encode_utf8(&mut sender[n..]).len();
            }
        };
        match &m.from {
            Sender::Number(number) => {
                let digits = number.digits.as_str();
                let hidden = digits.len().saturating_sub(3);
                if hidden > 0 {
                    "...".chars().for_each(&mut add);
                }
                digits[hidden..].chars().for_each(&mut add);
            }
            name => name.write(&mut add),
        }
        a.sender_len = n as u8;
        true
    }

    /// Take what the DSP has for us and keep its queue filled. Never waits.
    fn turn(&mut self) {
        feed_watchdog();
        if let Some(e) = event() {
            self.voice.heard(e);
            service::heard(e);
            note(self.p, e);
        }
        if let Some((mut w, b)) = answer_words() {
            w[8] = letter(&b) as u16;
            super::packet::trace_block(6, &w, self.gain.now);
            let (kind, good, ours) = (w[0], w[1] == 0, w[2] as u32 | (w[3] as u32 & 0xff) << 16);
            self.gain.heard(good);
            self.block(kind, good, (ours + self.offset) % HYPERFRAME, &b);
        }
        // after the end nothing more goes out
        if matches!(self.step, Some(Step::Done(_))) {
            return;
        }
        if queued() >= 5 {
            // a DSP that stopped would keep us here for ever, deaf to the user
            if millis().wrapping_sub(self.moved.0) > STOPPED_MS {
                service::stopped(self.moved.1);
                self.step = Some(Step::Done(Outcome::Failed));
            }
            rest();
            return;
        }
        self.moved = (millis(), service::sound());
        if queued() == 0 {
            self.a.gaps += 1;
            service::gap();
        }
        if crate::task::inside() {
            let frame = (self.number + self.offset) % HYPERFRAME;
            let order = service::order().filter(|_| self.connection.call.is_some());
            if let Some(Order::Volume(up)) = order {
                service::louder(up);
            } else if let Some(Order::Speaker(on)) = order {
                service::aloud(on);
            } else if let Some(o) = order {
                let mut answered = false;
                self.connection.with_call(&mut self.phone, frame, |c, say| match o {
                    Order::Answer => {
                        answered = true;
                        c.answer(say);
                    }
                    Order::HangUp => c.hang_up(say),
                    Order::Tone(key) => c.tone(key, say),
                    Order::Volume(_) | Order::Speaker(_) => {}
                });
                if answered {
                    self.traffic.answered = tenths(self.began, self.number).max(1);
                }
            }
            if let Some(d) = &mut self.connection.dialogue {
                service::dialogue(d);
            }
            if let Some(c) = &self.connection.call {
                service::calling(c);
                let carried = self.connection.channel.speech() && matches!(self.connection.mode, 1 | 0x21);
                self.voice.turn(c.speaks() && carried, service::volume());
            }
        }
        self.frame();
        self.number += 1;
    }

    fn block(&mut self, kind: u16, good: bool, frame: u32, b: &[u8; 23]) {
        if self.connection.channel.speech() {
            let t = &mut self.traffic;
            if let Some(k) = t.kinds.iter_mut().find(|k| k.0 == kind as u8 || (k.1, k.2) == (0, 0)) {
                *k = (kind as u8, k.1 + good as u16, k.2 + !good as u16);
            }
        }
        if kind == Use::Slow as u16 {
            let count = if good { &mut self.a.slow.0 } else { &mut self.a.slow.1 };
            *count += 1;
            if self.connection.channel.speech() {
                self.traffic.course.rotate_left(1);
                self.traffic.course[23] = if good { b'A' } else { b'a' } + service::sound().min(25);
            }
            self.connection.slow(good.then_some(b));
        } else if kind == Use::Main as u16 && !self.connection.channel.speech() || matches!(kind, 4 | 0x10 | 0x11) && self.connection.channel.speech() {
            // in the place of speech only what is good was meant as a message
            if !good && kind != Use::Main as u16 {
                return;
            }
            let count = if good { &mut self.a.main.0 } else { &mut self.a.main.1 };
            *count += 1;
            self.a.talk[0].rotate_left(1);
            self.a.talk[0][31] = if good { letter(b) } else { b'x' };
            if let Some(s) = self.a.start.iter_mut().find(|s| **s == 0) {
                *s = self.a.talk[0][31];
            }
            if !good {
                return;
            }
            self.hear(b);
            match self.connection.receive(&mut self.phone, frame, b) {
                Step::Nothing => {}
                Step::Cipher(Some(n)) => {
                    self.cipher(n);
                    (self.a.cipher, self.algorithm) = (n, n);
                }
                Step::Cipher(None) => {}
                s => self.step = Some(s),
            }
        }
    }

    /// Note the kind of a message, never its contents.
    fn hear(&mut self, b: &[u8; 23]) {
        let (length, first) = (b[2] >> 2, !self.more);
        let numbered = b[1] & 1 == 0;
        if numbered {
            self.more = b[2] & 2 != 0;
        }
        let kind = if length >= 3 && first && matches!((b[3], b[4]), (6, 0x0d | 0x35) | (5, 0x18)) {
            // the end with its cause, ciphering with its settings, the kind of identity wanted
            (b[1], b[4], b[5])
        } else if length >= 2 && first {
            (b[1], b[3], b[4])
        } else { (b[1], 0, 0) };
        // an idle block, or the rest of a message
        if b[1] == 3 && length == 0 || numbered && !first {
            return;
        }
        if numbered && length >= 2 {
            self.traffic.messages.rotate_left(1);
            self.traffic.messages[7] = (b[3], b[4]);
            if (b[3], b[4]) == (6, 0x0d) {
                self.traffic.release = b[5];
            }
        }
        let used = self.a.heard.iter().position(|h| *h == (0, 0, 0)).unwrap_or(self.a.heard.len());
        if used == 0 || self.a.heard[used - 1] != kind {
            if let Some(h) = self.a.heard.get_mut(used) {
                *h = kind;
            }
        }
    }

    /// Queue the next frame.
    fn frame(&mut self) {
        let frame = (self.number + self.offset) % HYPERFRAME;
        self.connection.clock(&mut self.phone, frame);
        if let s @ (Step::Done(_) | Step::Back) = self.connection.tick(frame) {
            self.step = Some(s);
        }
        let channel = self.connection.channel;
        let (down, up) = (channel.down(frame), channel.up(frame));
        self.live |= up.is_none() && down.is_none_or(|d| d.1 == 0);
        let transmit = match up {
            // speech always goes out, whatever is in it
            Some((Use::Speech, _)) => true,
            Some((Use::Slow, _)) => self.slow_ready,
            Some(_) => self.ready,
            None => false,
        };
        self.slow_live |= matches!(down, Some((Use::Slow, 0)));
        let whole = !channel.speech() || self.slow_live || !matches!(down, Some((Use::Slow, _)));
        let radio = dsp_number(self.sequence.channel(&channel.hop, frame)).unwrap_or(0);
        let r = channel.record(frame, self.number, radio, self.gain.now, 0, transmit).filter(|_| self.live && whole);
        self.traffic.frames += channel.speech() as u32;
        match r {
            Some(mut r) => {
                // stock 0x5b4d4 changes things only at the first of 13 frames of a traffic channel
                let speech = channel.speech();
                if transmit && if speech { frame % 13 == 0 } else { up.is_some_and(|u| u.1 == 0) } {
                    r[5] |= self.settings() | if speech { 0x20 } else { 0 };
                }
                if speech && self.mode && r[0] == 4 {
                    // full rate, enhanced full rate, messages only. Stock 0x68552
                    let mode = match self.connection.mode {
                        1 => 1,
                        0x21 => 2,
                        _ => 7,
                    };
                    if put_sure(MODE, mode) {
                        r[4] |= 0x1000;
                        self.mode = false;
                    }
                }
                push(&r, &[0xffff; 3]);
            }
            None => {
                queue(IDLE, self.number, 0);
            }
        }
        match up {
            Some((Use::Slow, 3)) => self.slow_ready = false,
            Some((_, 3)) => self.ready = false,
            _ => {}
        }
        // as stock does, the data goes to the DSP one frame ahead of its first burst
        let next = (frame + 1) % HYPERFRAME;
        if let Some((on, 0)) = channel.up(next).filter(|_| self.live && self.step.is_none()) {
            let data = match on {
                Use::Speech => {
                    let Some(b) = self.connection.next(next) else { return };
                    self.a.talk[1].rotate_left(1);
                    self.a.talk[1][31] = letter(&b);
                    b
                }
                Use::Main => {
                    let b = self.connection.block(next);
                    self.a.talk[1].rotate_left(1);
                    self.a.talk[1][31] = letter(&b);
                    b
                }
                Use::Slow => self.connection.report(self.power, Some(self.gain.report())),
            };
            let given = hand_over(&uplink::block(on, &data));
            *if on == Use::Slow { &mut self.slow_ready } else { &mut self.ready } = given;
            if given {
                if channel.speech() {
                    let t = &mut self.traffic;
                    *if on == Use::Slow { &mut t.sent.1 } else { &mut t.sent.0 } += 1;
                }
                let count = if on != Use::Slow { &mut self.a.sent.0 } else { &mut self.a.sent.1 };
                *count += 1;
            }
        }
    }

    /// Word 5 of the first record of a block: a new level, one step at a time, and a new timing advance, each in the
    /// place the DSP is not using.
    fn settings(&mut self) -> u16 {
        let mut word = 0;
        if let Some(order) = self.connection.power {
            let wanted = uplink::level(self.band, 0, order);
            self.power = if self.power_set.is_none() || wanted == self.power {
                self.power
            } else if wanted > self.power {
                self.power + 1
            } else {
                self.power - 1
            };
        }
        if self.power_set != Some(self.power) && put_sure(POWER + self.places.0 as usize, self.power as u16) {
            word |= 0x200 | (self.places.0 as u16) << 10;
            self.places.0 ^= 1;
            self.power_set = Some(self.power);
        }
        let advance = self.connection.channel.advance;
        if self.timing_set != Some(advance) && put_sure(TIMING + self.places.1 as usize, advance as u16) {
            word |= 0x40 | (self.places.1 as u16) << 7;
            self.places.1 ^= 1;
            self.timing_set = Some(advance);
        }
        if word != 0 {
            super::packet::trace_settings(self.connection.power.unwrap_or(255), self.power, advance, self.connection.channel.kind);
        }
        word
    }

    /// Cipher from the first record on that the DSP has surely not taken yet. Stock 0x36362, 0x54ce2, 0x55076.
    fn cipher(&mut self, algorithm: u8) {
        let (last, out) = (get(FRAME_IN), get(FRAME_OUT));
        let ahead = (last + FRAME_SLOTS - out) % FRAME_SLOTS;
        let back = ahead.saturating_sub(3);
        let at = if back == 0 { last } else { (out + 3) % FRAME_SLOTS };
        // the number belongs to the frame before the record's
        let from = (self.number + self.offset + HYPERFRAME - 2 - back as u32) % HYPERFRAME;
        uplink::cipher_from(from).into_iter().enumerate().for_each(|(i, w)| put(CIPHER_FROM + i, w));
        let word = FRAMES + at as usize * 11 + 1;
        put(word, get(word) | CIPHER_HERE);
        uplink::cipher(algorithm, self.key).into_iter().for_each(|c| {
            send(c);
        });
    }
}

/// Between two frames, in tenths of a second.
fn tenths(from: u32, to: u32) -> u16 {
    (to.wrapping_sub(from) * 6 / 130) as u16
}

/// Every frequency must be one the DSP has.
pub(super) fn known(s: &Sequence, channel: &Channel) -> bool {
    (0..1326).all(|f| dsp_number(s.channel(&channel.hop, f)).is_some())
}
