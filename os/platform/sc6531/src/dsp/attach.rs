//! Connections with the card's own network: find one of its cells, ask for a channel, hold the connection there until
//! the network has answered. Registers, sends a short message or takes one. **All but `Job::Listen` transmit**, at most
//! `LIMIT` or `SEND_LIMIT` times in one start of the phone.
//!
//! Records, data and commands are the stock firmware's (docs/GSM.md, E-035 to E-067).
use super::*;
use sc_gsm::channel::{Channels, Sequence, Use, dsp_number};
use sc_gsm::mm::{Phone, Reason};
use sc_gsm::register::{Connection, Outcome, Step};
use sc_gsm::relay::{self, Rp};
use sc_gsm::rr::Channel;
use sc_gsm::system::Cell;
use sc_hal::dsp::{Attach, AttachResult, Job};
use sc_hal::sim::SimProbe;

const LIMIT: u8 = 5;
static mut TRIED: u8 = 0;
static mut ANSWERED: u8 = 0;
const SEND_LIMIT: u8 = 3;
static mut SENT: u8 = 0;
/// Channel requests of all connections together.
const ASK_CAP: u8 = 40;
/// Who we are to the network since the last registration, and the cipher key. Only here, never stored.
static mut REGISTERED: Option<(Phone, [u8; 8])> = None;
/// Frames to wait for a call of the network, about a minute.
const WAIT_FRAMES: u32 = 13_000;
/// Rounds of `clear`, half a second each.
const ROUNDS: u8 = 20;
/// Channels where the card's network was heard since the phone started: looked at first.
static mut KNOWN: [u16; 8] = [0; 8];
/// Channels searched, strongest first: up to two minutes when all are.
const LOOK_AT: usize = 240;
/// System Information 1 and 3 come at least every 8 multiframes.
const READ_FRAMES: u32 = 51 * 10;
/// The cells of the card's network may be far: one careful request, then as strong as the cell allows, like any phone.
const LEVELS: [u8; ASK_LIMIT as usize] = [5, 0, 0, 0, 0];
/// Longest stay on the given channel; the procedure's own clocks end it earlier.
const LINE_MS: u32 = 70_000;
/// Two places for a new timing advance. Stock 0x36a7e.
const TIMING: usize = 0x3e4 / 2;
/// Where ciphering starts. Stock 0x36362.
const CIPHER_FROM: usize = 0x3f0 / 2;
/// Bit of a record's word 1: ciphering starts here.
const CIPHER_HERE: u16 = 0x100;
/// Refusal of a short message: no room, the network keeps it (GSM 04.11, 8.2.5.4).
const NO_ROOM: u8 = 22;
/// NV record with the IMEI of slot 1.
const IMEI: u16 = 5;

struct Found {
    radio: u16,
    sync: [u16; 11],
    offset: u32,
}

/// What a connection is for.
enum Talk {
    Register,
    /// Our short message with its reference; None = the network called.
    Short(Option<(relay::Message, u8)>),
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
    let mut talk = Talk::Register;
    if let Job::Send { to, text } = job {
        // before anything is sent, so that a message that cannot go costs nothing
        // SAFETY: as above
        let reference = unsafe { SENT } + 1;
        let Some(m) = message(&mut sim, to, text, reference) else {
            a.result = AttachResult::BadMessage;
            return a;
        };
        talk = Talk::Short(Some((m, reference)));
    }
    let p = session(|p| {
        let mut number = p.frame_next;
        let Some(cell) = home(p, &mut a, imsi.as_str(), &mut number) else { return };
        let access = Access::from_type3(&p.system[2]);
        let Some(access) = access.filter(|x| x.allows(0x3ff) && x.closed & 0x3ff == 0) else {
            a.closed = true;
            return;
        };
        if job == Job::Listen || crate::audio::speaker_enabled() {
            return;
        }
        let (phone, key) = if job == Job::Register {
            let mut phone = Phone::new(imsi);
            // given to the network only when it asks
            phone.imei = nv(IMEI).and_then(|r| r.get(..8)).map(|b| sc_gsm::bcd::Digits::unpack_from(b, 1)).filter(|d| d.len() == 15);
            // the same without its check digit, then the version of the software: ours, the first
            phone.imei_version = phone.imei.and_then(|d| {
                let mut v = *b"0000000000000001";
                v[..14].copy_from_slice(&d.as_str().as_bytes()[..14]);
                sc_gsm::bcd::Digits::new(core::str::from_utf8(&v).ok()?)
            });
            (phone, [0; 8])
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
            common_blocks(p, &cell, &mut number, WAIT_FRAMES, |_, b, _| {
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
        if why != Why::Paged && !clear(p, &mut a, &cell, &mut number) {
            a.result = AttachResult::Weak;
            return;
        }
        // counted before anything else, so that no failure leads to more
        // SAFETY: as above
        let (count, limit) = unsafe {
            match why {
                Why::Register => (&mut *(&raw mut TRIED), LIMIT),
                Why::Short => (&mut *(&raw mut SENT), SEND_LIMIT),
                Why::Paged => (&mut *(&raw mut ANSWERED), LIMIT),
            }
        };
        if *count >= limit {
            return;
        }
        *count += 1;
        let Some(channel) = request(p, &cell, access, why, &mut number) else { return };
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

/// Wait until about two multiframes in a row are read without trouble.
fn clear(p: &mut DspProbe, a: &mut Attach, cell: &Found, number: &mut u32) -> bool {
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

/// The relay message for one short message; the service centre comes from the card.
fn message(sim: &mut sc_gsm::sim::Sim<crate::sim::Controller>, to: &str, text: &str, reference: u8) -> Option<relay::Message> {
    use sc_gsm::{sim::file, tpdu};
    sim.select_dir(file::DF_TELECOM).ok()?;
    let centre = sim.sms_centre().ok()??;
    sim.select_dir(file::DF_GSM).ok()?;
    let plan = tpdu::plan(text).filter(|p| p.parts == 1)?;
    let m = tpdu::submit(&tpdu::Address::new(to)?, text, &plan, 1, reference, 0, false)?;
    relay::send(0, reference, &centre, m.bytes())
}

/// Go through the strongest channels until a cell belongs to the network in `imsi`.
fn home(p: &mut DspProbe, a: &mut Attach, imsi: &str, number: &mut u32) -> Option<Found> {
    let mut strongest = [(0, 0); LOOK_AT];
    levels(p, &mut strongest);
    *number = p.frame_next;
    // SAFETY: one thread, never touched by an interrupt
    let known = unsafe { KNOWN };
    let mut seen = 0;
    let first = strongest.iter().filter(|s| known.contains(&s.0));
    let rest = strongest.iter().filter(|s| !known.contains(&s.0) && !drowned(&strongest, s));
    for &(channel, level) in first.chain(rest).filter(|s| s.0 != 0) {
        feed_watchdog();
        a.looked += 1;
        a.weakest = (level >> 4) as u8;
        let radio = tune(channel, level);
        let Some(sync) = look(p, number, radio, if known.contains(&channel) { 4 } else { 2 }) else { continue };
        let cell = Found { radio, sync, offset: network_offset(&sync) };
        p.system = Default::default();
        common_blocks(p, &cell, number, READ_FRAMES, |p, b, _| {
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

fn feed_watchdog() {
    if crate::watchdog::enabled() {
        crate::watchdog::feed();
    }
}

fn arfcn(number: u16) -> u16 {
    match number {
        125..=498 => number + 387,
        499..=547 => number + 476,
        _ => number,
    }
}

/// Read the broadcast and common channels for `frames` frames or until `block` returns true. `free` may queue a
/// record of its own for a frame without a block (our number, the network's); false = it did not.
fn common_blocks(p: &mut DspProbe, cell: &Found, number: &mut u32, frames: u32, mut block: impl FnMut(&mut DspProbe, &[u8; 23], u32) -> bool, mut free: impl FnMut(&mut DspProbe, u32, u32) -> bool) {
    let mut r = record(NORMAL, 0, 0);
    r[4] = (cell.sync[9] >> 10 & 7) << 8;
    r[6] = cell.radio;
    r[10] = 0x1ff;
    let (start, t) = (*number, millis());
    let mut part = 4;
    while number.wrapping_sub(start) < frames && millis().wrapping_sub(t) < frames * 5 + 200 {
        feed_watchdog();
        if let Some(e) = event() {
            note(p, e);
        }
        if let Some((kind, good, ours, b)) = answer() {
            if kind == BROADCAST {
                let count = if good { &mut p.stay.0 } else { &mut p.stay.1 };
                *count += 1;
                if good && block(p, &b, (ours + cell.offset) % HYPERFRAME) {
                    return;
                }
            }
        }
        if queued() >= 4 {
            continue;
        }
        let frame = (*number + cell.offset) % HYPERFRAME;
        if part == 4 && matches!(frame % 51 % 10, 2 | 6) && frame % 51 < 50 {
            part = 0;
        }
        if part < 4 {
            r[1] = ((*number >> 16) as u16) << 9 | BROADCAST << 4 | part;
            r[2] = *number as u16;
            push(&r, &[0xffff; 3]);
            part += 1;
        } else if !free(p, *number, frame) {
            queue(IDLE, *number, 0);
        }
        *number += 1;
    }
}

/// The next received block: kind, good, our number of its last frame, data.
fn answer() -> Option<(u16, bool, u32, [u8; 23])> {
    let w = burst::<21>()?;
    let block = core::array::from_fn(|i| w[9 + i / 2].to_be_bytes()[i % 2]);
    Some((w[0], w[1] == 0, w[2] as u32 | (w[3] as u32 & 0xff) << 16, block))
}

/// Ask for a channel, as often as the cell allows.
fn request(p: &mut DspProbe, cell: &Found, access: Access, why: Why, number: &mut u32) -> Option<Channel> {
    // both ends of `common_blocks` need it
    let requests = core::cell::RefCell::new(Requests::new(access, LEVELS, why, ASK_CAP));
    let mut given = None;
    let frames = ASK_EVERY * (access.tries.min(ASK_LIMIT) as u32 + 1);
    common_blocks(p, cell, number, frames, |p, b, _| {
        given = requests.borrow().answer(p, b);
        p.asked.answered != 0
    }, |p, ours, frame| {
        let mut q = requests.borrow_mut();
        let now = frame % 51 == 20 && ours >= q.next && p.asked.answered == 0 && p.asked.sent < access.tries;
        now && q.send(p, ours, frame, cell.radio & 0x3ff, &cell.sync)
    });
    given
}

/// The connection on the channel the network gave.
struct Line<'a> {
    p: &'a mut DspProbe,
    a: &'a mut Attach,
    phone: Phone,
    connection: Connection,
    sequence: Sequence,
    offset: u32,
    gain: u8,
    band: u16,
    number: u32,
    /// Where nothing is cut in the middle, both directions start.
    live: bool,
    /// The data of the block to be sent next is with the DSP.
    ready: bool,
    step: Option<Step>,
    key: [u8; 8],
    power: u8,
    /// Level and timing the DSP has, None = none yet, and the place for the next.
    power_set: Option<u8>,
    timing_set: Option<u8>,
    places: (u8, u8),
    /// The last block was not the end of its message.
    more: bool,
}

impl<'a> Line<'a> {
    fn new(p: &'a mut DspProbe, a: &'a mut Attach, mut phone: Phone, key: [u8; 8], channel: Channel, access: &Access, cell: &Found, number: u32, talk: Talk) -> Option<Self> {
        let channels = Channels::from_type1(&p.system[0]).or(Channels::parse(&[0; 16]))?;
        let sequence = Sequence::new(&channel.hop, &channels)?;
        // every frequency must be one the DSP has
        if (0..1326).any(|f| dsp_number(sequence.channel(&channel.hop, f)).is_none()) {
            return None;
        }
        a.hops = if matches!(channel.hop, Hop::Fixed(_)) { 1 } else { channels.count().min(255) as u8 };
        let frame = (number + cell.offset) % HYPERFRAME;
        let connection = match talk {
            Talk::Register => Connection::new(channel, access, &phone.location_update(Reason::SwitchedOn), frame),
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
            gain: (cell.radio >> 10) as u8,
            live: false,
            ready: false,
            step: None,
            key,
            power_set: None,
            timing_set: None,
            places: (last_place ^ 1, 1),
            more: false,
        })
    }

    fn run(&mut self, sim: &mut sc_gsm::sim::Sim<crate::sim::Controller>) {
        let (t, start) = (millis(), self.number);
        let mut left = false;
        while millis().wrapping_sub(t) < LINE_MS {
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
                Some(Step::Done(o)) => {
                    self.a.result = match o {
                        Outcome::Registered => AttachResult::Registered,
                        Outcome::Refused(cause) => AttachResult::Refused(cause),
                        Outcome::Failed => AttachResult::Failed,
                        Outcome::Sent => AttachResult::Sent,
                        Outcome::Unsure => AttachResult::Unsure,
                        Outcome::Received if left => AttachResult::Left,
                        Outcome::Received => AttachResult::Received,
                    };
                    break;
                }
                _ => {}
            }
        }
        self.a.frames = self.number - start;
        (self.a.power, self.a.advance) = (self.power, self.connection.channel.advance);
    }

    /// Keep the text of the message that came, behind that of an earlier one. False if it cannot be read or shown as a whole:
    /// then the network keeps it.
    fn taken(&mut self) -> bool {
        use sc_gsm::tpdu::{Alphabet, Deliver, Sender};
        let Some(Rp::Data { tpdu, .. }) = self.connection.arrived() else { return false };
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
            note(self.p, e);
        }
        if let Some((kind, good, ours, b)) = answer() {
            self.block(kind, good, (ours + self.offset) % HYPERFRAME, &b);
        }
        // after the end nothing more goes out
        if matches!(self.step, Some(Step::Done(_))) || queued() >= 5 {
            return;
        }
        if queued() == 0 {
            self.a.gaps += 1;
        }
        self.frame();
        self.number += 1;
    }

    fn block(&mut self, kind: u16, good: bool, frame: u32, b: &[u8; 23]) {
        if kind == Use::Slow as u16 {
            let count = if good { &mut self.a.slow.0 } else { &mut self.a.slow.1 };
            *count += 1;
            self.connection.slow(good.then_some(b));
        } else if kind == Use::Main as u16 {
            let count = if good { &mut self.a.main.0 } else { &mut self.a.main.1 };
            *count += 1;
            self.a.talk[0].rotate_left(1);
            self.a.talk[0][31] = if good { letter(b) } else { b'x' };
            if !good {
                return;
            }
            self.hear(b);
            match self.connection.receive(&mut self.phone, frame, b) {
                Step::Nothing => {}
                Step::Cipher(Some(n)) => {
                    self.cipher(n);
                    self.a.cipher = n;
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
        if let s @ Step::Done(_) = self.connection.tick(frame) {
            self.step = Some(s);
        }
        let channel = self.connection.channel;
        let (down, up) = (channel.down(frame), channel.up(frame));
        self.live |= up.is_none() && down.is_none_or(|d| d.1 == 0);
        let transmit = match up {
            Some(_) => self.ready,
            None => false,
        };
        let radio = dsp_number(self.sequence.channel(&channel.hop, frame)).unwrap_or(0);
        let r = channel.record(frame, self.number, radio, self.gain, 0, transmit).filter(|_| self.live);
        match r {
            Some(mut r) => {
                if transmit && up.is_some_and(|u| u.1 == 0) {
                    r[5] |= self.settings();
                }
                push(&r, &[0xffff; 3]);
            }
            None => {
                queue(IDLE, self.number, 0);
            }
        }
        if up.is_some_and(|u| u.1 == 3) {
            self.ready = false;
        }
        // as stock does, the data goes to the DSP one frame ahead of its first burst
        let next = (frame + 1) % HYPERFRAME;
        if let Some((on, 0)) = channel.up(next).filter(|_| self.live && self.step.is_none()) {
            let data = match on {
                Use::Main => {
                    let b = self.connection.block(next);
                    self.a.talk[1].rotate_left(1);
                    self.a.talk[1][31] = letter(&b);
                    b
                }
                Use::Slow => self.connection.report(self.power, None),
            };
            self.ready = hand_over(&uplink::block(on, &data));
            if self.ready {
                let count = if on == Use::Main { &mut self.a.sent.0 } else { &mut self.a.sent.1 };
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
