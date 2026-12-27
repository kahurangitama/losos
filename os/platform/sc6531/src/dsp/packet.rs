//! Packet data in one slot at a time, which the network may change: asks the cell for a packet channel, sends and receives blocks there, and attaches to the packet
//! network. **Transmits.** Records, data and commands are the stock firmware's (docs/GSM.md, E-107, E-108, E-111 on).
use super::attach::{Found, TIMING, common_blocks, feed_watchdog, known};
use super::*;
use sc_gsm::channel::{Channels, Sequence, dsp_number};
use sc_gsm::gmm::{self, Event};
use sc_gsm::gprs::{self, Assignment, Flow};
use sc_gsm::mm::Phone;
use sc_gsm::rlc::{self, Change, Control, Down, Most, Radio, Receiver, Sending, To, Up};
use sc_gsm::slot::{self, Handed};
use sc_gsm::{ip, llc, sm, tcp, uplink::Packet as Do};
use sc_hal::dsp::{Data, Online, Way};

type Card = sc_gsm::sim::Sim<crate::sim::Controller>;

/// Whose turn it is, for each slot; the DSP compares. Stock 0x36ad2.
const TURNS: usize = 0x3f8 / 2;
/// Received packet block, and the event that tells what went out. Stock 0x57388, 0x64c1e.
const PACKET: u16 = 10;
const WENT_OUT: u16 = 0x1d;
/// Requests in one try to attach.
const ASK_CAP: u8 = 20;
/// Frames: longest stay on a packet channel, and without a good block there.
const LONGEST: u32 = 3000;
const SILENCE: u32 = 700;
/// Frames after which a channel where nobody calls us is given up (T3164, 5 s).
const UNNOTICED: u32 = 1083;
/// Frames to wait for the network's next message.
const PATIENCE: u32 = 1500;
/// Rounds of sending and receiving in one try.
const ROUNDS: u8 = 14;
/// The longest frame to send.
const OUT: usize = 540;
/// Slots at once, as the network is told (multislot class, TS 45.002, annex B): receiving in 4 and sending in 2, not
/// more than 5 together. Class 12 (4 and 4) works too, but this network gives it no more and an echo takes longer (E-147).
const CLASS: u8 = 10;
/// To compare them on the same cell: every other connection of a trial build as a phone of class 12. **Only for tests.**
const COMPARE: bool = cfg!(feature = "ram-trial") && option_env!("E281_COMPARE").is_some();
static mut NOW: u8 = CLASS;
/// The same with the window of TCP as it was before, 5,472 bytes (`E281_COMPARE=window`), or the class (any other value).
fn small_window() -> bool {
    // SAFETY: in the job
    COMPARE && option_env!("E281_COMPARE") == Some("window") && unsafe { OPENED } & 1 == 1
}
/// The class the network was told of last.
fn class() -> u8 {
    // SAFETY: one byte, changed only in the job between two connections
    unsafe { core::ptr::read_volatile(&raw const NOW) }
}
/// Slots to use at once.
fn most() -> Most {
    Most::of(class())
}

/// What the test of the internet may use: connections since the phone started, bytes of IP packets in each, milliseconds.
const OPENS: u8 = 20;
/// A trial build may load 200 KB, to see how a longer connection does. **Only for tests, costs data.**
const LARGE: bool = cfg!(feature = "ram-trial") && option_env!("E281_LARGE").is_some();
const MOST_BYTES: u32 = if LARGE { 320_000 } else { 20_000 };
const MOST_TIME: u32 = if LARGE { 600_000 } else { 120_000 };
const ACCESS_POINT: &str = "internet";
/// A file to measure the speed with: a public one for that, only its beginning. The server closes a request without a User-Agent unanswered.
const NAME: &str = "fsn1-speed.hetzner.com";
const REQUEST: &[u8] = if LARGE {
    b"GET /100MB.bin HTTP/1.1\r\nHost: fsn1-speed.hetzner.com\r\nUser-Agent: phone\r\nRange: bytes=0-204799\r\nConnection: close\r\n\r\n"
} else {
    b"GET /100MB.bin HTTP/1.1\r\nHost: fsn1-speed.hetzner.com\r\nUser-Agent: phone\r\nRange: bytes=0-10239\r\nConnection: close\r\n\r\n"
};
/// The file and the head of the answer, as this server sends them: for the page only.
const FILE_SIZE: u32 = if LARGE { 205_080 } else { 10_518 };
/// The most of the answer that is taken, with its head.
const FILE: u32 = if LARGE { 206_000 } else { 11_000 };
/// What one stay in the internet for the main program (`line`) may use.
const LOAD_BYTES: u32 = 1_000_000;
const LOAD_TIME: u32 = 900_000;
/// Rounds of listening after a connection, in which the next one starts without opening the way again.
const LINGER: u8 = 2;

/// For the page that shows the connection: when it began, the last word for us, the second the newest place of `rate` is for.
struct Shown {
    now: Online,
    began: u32,
    heard: u32,
    second: u32,
}
static mut SHOWN: Shown = Shown { now: Online::NONE, began: 0, heard: 0, second: 0 };
/// Without a word for us for so long the page speaks of a hole.
const HOLE_MS: u32 = 2000;

/// Only in the job.
fn shown() -> &'static mut Shown {
    // SAFETY: the job is the only writer, and the main program reads with interrupts masked
    unsafe { &mut *(&raw mut SHOWN) }
}
impl Shown {
    fn begin(&mut self) {
        let now = millis();
        self.now = Online { running: true, class: class(), total: self.now.total, count: self.now.count, ..Online::NONE };
        (self.began, self.heard, self.second) = (now, now, 0);
    }
    /// Move `rate` on to this second.
    fn turn(&mut self, now: u32) {
        let second = now.wrapping_sub(self.began) / 1000;
        let on = (second.wrapping_sub(self.second) as usize).min(Online::SECONDS);
        self.now.rate.copy_within(on.., 0);
        self.now.rate[Online::SECONDS - on..].fill(0);
        self.second = second;
    }
    fn block(&mut self, ours: bool, coding: Option<u8>, bytes: usize) {
        if !self.now.running {
            return;
        }
        let now = millis();
        self.turn(now);
        if !ours {
            self.now.others += 1;
            return;
        }
        self.now.ours += 1;
        if let Some(c) = coding {
            self.now.coding = c + 1;
            let r = &mut self.now.rate[Online::SECONDS - 1];
            *r = r.saturating_add(bytes as u16);
        }
        let quiet = now.wrapping_sub(self.heard);
        self.now.longest = self.now.longest.max(quiet);
        self.now.holes += (quiet > HOLE_MS) as u16;
        self.heard = now;
    }
    fn slots(&mut self, down: u8, up: u8) {
        (self.now.down, self.now.up) = (down, up);
    }
}

/// Another one is wanted: the page forgets the last.
pub(super) fn expect() {
    crate::irq::masked(|| {
        let now = &mut shown().now;
        if !now.running {
            *now = Online { class: class(), total: now.total, count: now.count, ..Online::NONE };
        }
    })
}

/// What the page shows now.
pub fn online() -> Online {
    crate::irq::masked(|| {
        let s = shown();
        if s.now.running {
            let now = millis();
            s.turn(now);
            s.now.ms = now.wrapping_sub(s.began);
            s.now.quiet = now.wrapping_sub(s.heard);
        }
        s.now
    })
}

static mut RECEIVER: Receiver = Receiver::new(0);
static mut INBOX: Inbox = Inbox { bytes: [0; 14_000], used: 0, list: [(0, 0, 0); 64], len: 0, fillers: 0, lost: 0 };
static mut JOINER: sm::Joiner = sm::Joiner::new();
static mut OPENED: u8 = 0;

/// No more connections until the phone starts again.
pub(super) fn spent() -> bool {
    // SAFETY: one byte, only ever counted up
    unsafe { core::ptr::read_volatile(&raw const OPENED) >= OPENS }
}

/// What a connection did, for the console of a trial build: how many words, then four for each round or packet.
#[cfg(feature = "ram-trial")]
static mut TRACE: ([[u32; 4]; 1024], usize) = ([[0; 4]; 1024], 0);

#[cfg(feature = "ram-trial")]
pub(crate) fn trace_word(i: usize) -> Option<u32> {
    // SAFETY: words, only for looking at
    let (rows, n) = unsafe { &*(&raw const TRACE) };
    if i == 0 { Some(*n as u32 * 4) } else { rows.as_flattened().get(i - 1).copied() }
}

/// What the DSP says about a block beside its data.
pub(super) fn trace_block(kind: u32, w: &[u16], gain: u8) {
    trace([
        millis(),
        kind | (w[0] as u32 & 0xff) << 8 | ((w[1] != 0) as u32) << 7 | (w[4] as u32 & 0xff) << 16 | (gain as u32) << 24,
        (w[5] as u32) << 16 | w[6] as u32,
        (w[7] as u32) << 16 | w[8] as u32,
    ]);
}

/// Our power and timing on a line change: the cell's order, what we use, the timing advance.
pub(super) fn trace_settings(order: u8, power: u8, advance: u8, kind: u8) {
    trace([millis(), 8 | (kind as u32) << 8, (order as u32) << 16 | (power as u32) << 8 | advance as u32, 0]);
}

fn trace(_row: [u32; 4]) {
    #[cfg(feature = "ram-trial")]
    // SAFETY: in the job, the only writer
    unsafe {
        // of a long connection only the course: rounds, orders, holes and the file
        if LARGE && matches!(_row[1] & 0xff, 2 | 3 | 7 | 8 | 9) {
            return;
        }
        let t = &mut *(&raw mut TRACE);
        if let Some(to) = t.0.get_mut(t.1) {
            *to = _row;
            t.1 += 1;
        }
    }
}

/// A packet by its size and, for TCP, the low halves of its numbers and its flags. Nothing of what it says.
fn trace_packet(ms: u32, came: bool, p: &[u8]) {
    let half = |at: usize| p.get(at..at + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]) as u32);
    let tcp = p.get(9) == Some(&6);
    let (numbers, flags) = if tcp { (half(26) << 16 | half(30), p.get(33).copied().unwrap_or(0) as u32) } else { (0, 0) };
    trace([ms, 2 + came as u32, (p.len() as u32) << 16 | flags, numbers]);
}

/// Frames of the network that came in one stay, whole: a window of TCP with all heads, and some more.
struct Inbox {
    bytes: [u8; 14_000],
    used: usize,
    /// Where each is, its length and when it came.
    list: [(u16, u16, u32); 64],
    len: usize,
    /// Frames that only filled the channel, and frames there was no room for.
    fillers: u16,
    lost: u16,
}
impl Inbox {
    fn clear(&mut self) {
        (self.used, self.len, self.fillers, self.lost) = (0, 0, 0, 0);
    }
    fn put(&mut self, f: &[u8]) {
        // a network with nothing to say fills the channel with these: kept, they took the room of the data after them
        if llc::filler(f) {
            self.fillers = self.fillers.saturating_add(1);
            return;
        }
        if let (Some(to), Some(l)) = (self.bytes.get_mut(self.used..self.used + f.len()), self.list.get_mut(self.len)) {
            to.copy_from_slice(f);
            *l = (self.used as u16, f.len() as u16, millis());
            self.used += f.len();
            self.len += 1;
        } else {
            self.lost = self.lost.saturating_add(1);
        }
    }
    fn frames(&self) -> impl Iterator<Item = (&[u8], u32)> {
        self.list[..self.len].iter().map(|&(at, n, t)| (&self.bytes[at as usize..][..n as usize], t))
    }
}

/// What a stay on a packet channel came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    Done,
    /// The network gave the channel to another phone, or took it back.
    Lost,
    Failed,
    /// The network lets us send while it still sends itself: on with the flow down and that one.
    Granted,
    /// The network goes on in another slot.
    Moved,
}

/// A flow down that goes on in the next stay.
#[derive(Clone, Copy)]
struct Carried {
    /// The channel to send on, if we got one, and the one to go on with when there is nothing to send.
    up: Option<Assignment>,
    down: Assignment,
    due: Dues,
    /// All slots to receive in, and gamma of each slot that may be ours.
    slots: u8,
    gammas: [u8; 8],
    /// Where to send on `up`.
    sending: Option<Sending>,
}
/// An answer that is due: its first frame in the network's count, the slot it was asked in and what to say; None = four access
/// bursts.
type Due = (u32, u8, Option<[u8; rlc::BLOCK]>);
/// With several slots the network asks again before the answer before is out.
#[derive(Clone, Copy, Default)]
struct Dues([Option<Due>; 4]);
impl Dues {
    fn none(&self) -> bool {
        self.0.iter().all(|d| d.is_none())
    }
    /// False: no room. A block of one slot has one answer.
    fn add(&mut self, due: Due) -> bool {
        let same = self.0.iter().position(|d| d.is_some_and(|d| (d.0, d.1) == (due.0, due.1)));
        let Some(i) = same.or_else(|| self.0.iter().position(|d| d.is_none())) else { return false };
        self.0[i] = Some(due);
        true
    }
}

struct Session<'a> {
    p: &'a mut DspProbe,
    cell: &'a mut Found,
    number: &'a mut u32,
    si: gprs::Packet,
    level: u8,
    me: gmm::Packet,
    /// The number of the next LLC frame.
    next: u16,
    /// Frames to send, the first one first, and their lengths; the number of the next one with user data.
    out: [[u8; OUT]; 3],
    len: [usize; 3],
    next_data: u16,
    d: Data,
    /// The record for sending, as stock has it without a flow down.
    alone: bool,
    carried: Option<Carried>,
    /// Attached earlier: the network may have forgotten it.
    old: bool,
}

/// What a stay in the packet network leaves for the next connection: attaching again takes many seconds, and nobody asks for it.
#[derive(Clone, Copy)]
struct Kept {
    me: gmm::Packet,
    next: u16,
    next_data: u16,
    alone: bool,
    area: [u8; 6],
    at: u32,
}
static mut KEPT: Option<Kept> = None;
/// The network did not know the kept stay any more.
static mut FORGOTTEN: bool = false;
/// Whether that has just happened: then attach anew at once.
pub(super) fn forgotten() -> bool {
    // SAFETY: in the job
    unsafe { core::mem::take(&mut *(&raw mut FORGOTTEN)) }
}
/// The network drops a phone it has not heard for about an hour (T3312, 54 min unless it says otherwise).
const KEEP_MS: u32 = 45 * 60_000;

/// Another card, or the network was switched off.
pub(super) fn forget() {
    // SAFETY: no job runs, or in the job
    unsafe { KEPT = None };
}

/// Try to get into the packet network, once. The phone must be in its network and the cell readable.
pub(super) fn attach(p: &mut DspProbe, sim: &mut Card, phone: &Phone, cell: &mut Found, number: &mut u32, access: Access, si: &[u8; 23], tried: u8, internet: bool) -> Data {
    let mut d = Data { tries: tried + 1, ..Data::default() };
    let Some(si) = gprs::Packet::from_type13(si) else { return d };
    // SAFETY: in the job
    unsafe { ASKED = 0 };
    if COMPARE && internet && option_env!("E281_COMPARE") != Some("window") {
        // SAFETY: as in `class`
        unsafe { NOW = if OPENED & 1 == 0 { CLASS } else { 12 } };
    }
    let mut me = gmm::Packet::new(phone.imsi, class(), millis().wrapping_mul(0x9e37_79b1) ^ *number);
    (me.imei, me.imei_version) = (phone.imei, phone.imei_version);
    d.stage = 1;
    let mut s = Session { p, cell, number, si, level: service::net().level, me, next: 0, out: [[0; OUT]; 3], len: [0; 3], next_data: 0, d, alone: tried & 1 == 1, carried: None, old: false };
    if internet || line::wanted() {
        shown().begin();
    }
    if line::wanted() {
        line::mark(1);
    }
    // SAFETY: in the job
    let kept = unsafe { (*(&raw mut KEPT)).take() };
    let area = s.here();
    if let Some(k) = kept.filter(|k| line::wanted() && area == Some(k.area) && millis().wrapping_sub(k.at) < KEEP_MS) {
        (s.me, s.next, s.next_data, s.alone, s.old) = (k.me, k.next, k.next_data, k.alone, true);
        (s.d.attached, s.d.stage) = (true, 6);
        line::old_stay();
    } else {
        let first = s.me.attach();
        s.say(&first);
        s.run(sim, access);
    }
    if s.d.attached && (s.old || s.settle(access)) && (internet || line::wanted()) {
        shown().now.count = shown().now.count.saturating_add(1);
        line::mark(2);
        s.internet(access);
        s.show_way();
        line::listen_for_orders(false);
        if s.old && s.d.way.step <= 1 && !service::stopping() {
            s.d.attached = false;
            // SAFETY: in the job
            unsafe { FORGOTTEN = true };
            line::once_more();
        }
        let refused = matches!(s.d.way.end, 3 | 4 | 6 | 7);
        line::ended(!refused);
    }
    if shown().now.running {
        // the time it took
        let _ = online();
        let now = &mut shown().now;
        (now.running, now.down, now.up, now.quiet) = (false, 0, 0, 0);
    }
    if let (true, Some(area)) = (s.d.attached, s.here()) {
        // SAFETY: in the job
        unsafe { KEPT = Some(Kept { me: s.me, next: s.next, next_data: s.next_data, alone: s.alone, area, at: millis() }) };
    }
    s.d
}

impl Session<'_> {
    fn show_way(&self) {
        let (now, w) = (&mut shown().now, &self.d.way);
        now.total = now.total.wrapping_add((w.got + w.sent).wrapping_sub(now.got + now.sent));
        (now.step, now.end, now.got, now.sent, now.file) = (w.step, w.end, w.got, w.sent, (w.file.0, FILE_SIZE));
    }
    /// Say this and nothing else.
    fn say(&mut self, m: &gmm::Message) {
        self.len = [0; 3];
        self.add(m);
    }
    fn add(&mut self, m: &gmm::Message) {
        let number = self.next;
        if self.queue(|out| llc::write(llc::SIGNALLING, number, m.bytes(), out)) {
            self.next = (self.next + 1) & 0x1ff;
        }
    }
    /// One more frame to send, if there is room.
    fn queue(&mut self, write: impl FnOnce(&mut [u8]) -> Option<usize>) -> bool {
        let Some(at) = self.len.iter().position(|&n| n == 0) else { return false };
        self.len[at] = write(&mut self.out[at]).unwrap_or(0);
        self.len[at] > 0
    }

    /// Send the first frame that waits, or wait for the network; what came is in the inbox. `None` = no channel, or
    /// one that is of no use.
    fn round(&mut self, access: Access) -> Option<End> {
        // SAFETY: in the job, no reference is kept over a round
        let came = unsafe { &mut *(&raw mut INBOX) };
        came.clear();
        let sends = self.len[0] > 0;
        let carried = self.carried.take();
        let given = match carried {
            Some(c) => Some(c.up.filter(|_| sends).unwrap_or(c.down)),
            None => self.channel(access, sends),
        };
        let Some(a) = given else {
            self.d.end = if sends { 1 } else { 2 };
            return None;
        };
        self.d.channel = (a.channel.slot, a.channel.advance, a.gamma, matches!(a.channel.hop, Hop::Hopping { .. }));
        let end = match a.flow {
            Flow::Up { flow, turn, four, coding, .. } => {
                self.d.flow = (flow, turn, coding, four);
                self.d.stage = self.d.stage.max(2);
                let (data, name) = (self.out[0], self.me.name(self.here()));
                let mut up = Up::new(&data[..self.len[0]], flow, name, self.si.countdown)?;
                let (end, sent) = self.stay(&a, Some(&mut up), carried, |f| came.put(f));
                if sent {
                    self.out.copy_within(1.., 0);
                    self.len = [self.len[1], self.len[2], 0];
                    self.d.stage = self.d.stage.max(3);
                }
                end
            }
            Flow::Down { .. } => {
                self.d.stage = self.d.stage.max(4);
                self.stay(&a, None, carried, |f| came.put(f)).0
            }
            // two steps: not known yet
            Flow::Single => {
                self.d.end = 3;
                return None;
            }
        };
        self.d.last = end as u8 + 1;
        self.d.stays[3].end = self.d.last;
        self.d.halt[0] = (queued() as u8, get(MESSAGE), get(MESSAGE + 1));
        // what was not sent is not wanted any more; the other index is the DSP's
        put_sure(SEND_IN, get(SEND_OUT));
        Some(end)
    }

    fn run(&mut self, sim: &mut Card, access: Access) {
        for _ in 0..ROUNDS {
            if service::stopping() {
                return;
            }
            if self.round(access).is_none() {
                return;
            }
            // in, once the network knows that we know
            if self.d.stage == 6 && self.len[0] == 0 {
                self.d.attached = true;
                return;
            }
            let mut came = [0u8; 160];
            // SAFETY: in the job, nothing puts anything there now
            let Some(n) = unsafe { &*(&raw const INBOX) }.frames().filter_map(|(f, _)| signalling(f, &mut came)).last() else { continue };
            self.d.heard.rotate_left(1);
            self.d.heard[3] = came[1];
            let (answer, event) = self.me.receive(&came[..n]);
            if let Some(m) = &answer {
                self.say(m);
            }
            match event {
                Event::Authenticate { key, random } => {
                    let number = &mut *self.number;
                    // the card's driver works a while before it first calls: a DSP without frames for so long takes no more
                    (0..4).for_each(|_| idle(number));
                    let Ok((sres, _)) = crate::sim::authenticate(sim, &random, &mut || idle(number)) else {
                        self.d.end = 4;
                        return;
                    };
                    self.d.stage = 5;
                    self.d.halt[1] = (queued() as u8, get(MESSAGE), get(MESSAGE + 1));
                    let m = self.me.authenticated(key, sres);
                    self.say(&m);
                }
                Event::Attached => {
                    self.d.stage = 6;
                    if answer.is_none() {
                        self.d.attached = true;
                        return;
                    }
                }
                Event::Refused(cause) => {
                    (self.d.end, self.d.cause) = (5, cause);
                    return;
                }
                Event::Detached { .. } => {
                    self.d.end = 6;
                    return;
                }
                Event::Ciphered => self.d.end = 7,
                Event::Nothing => {}
            }
        }
        self.d.end = 8;
    }

    /// What the network said after the attach.
    fn note_word(&mut self, m: &[u8]) {
        let open = m.len() > 1 && (m[0] & 15 != 8 || matches!(m[1], 4 | 5 | 0x14 | 0x20));
        self.d.words.rotate_left(1);
        self.d.words[3] = core::array::from_fn(|i| if i < 2 || open { m.get(i).copied().unwrap_or(0) } else { 0 });
    }

    /// After the attach: hear what else the network wants and answer it, until it is quiet. Whether we are still in.
    fn settle(&mut self, access: Access) -> bool {
        // SAFETY: in the job
        unsafe { ASKED = 0 };
        let mut quiet = 0;
        // whoever waits for a connection does not wait for this: `internet` answers the network just as well
        line::listen_for_orders(true);
        for _ in 0..8 {
            if service::stopping() || quiet >= 2 || line::wanted() && self.len[0] == 0 {
                break;
            }
            self.round(access);
            let mut heard = false;
            // SAFETY: in the job; only `round` changes the inbox
            for (f, _) in unsafe { &*(&raw const INBOX) }.frames() {
                let mut reply = [0; 160];
                if let Some(n) = llc::agree(f, &mut reply) {
                    heard = true;
                    self.queue(|out| out.get_mut(..n).map(|o| o.copy_from_slice(&reply[..n])).map(|_| n));
                    continue;
                }
                let Some(n) = signalling(f, &mut reply) else { continue };
                heard = true;
                self.note_word(&reply[..n]);
                let (answer, event) = self.me.receive(&reply[..n]);
                if let Some(m) = &answer {
                    self.add(m);
                }
                if let Event::Refused(_) | Event::Detached { .. } = event {
                    self.d.attached = false;
                }
            }
            quiet = if heard || self.len[0] > 0 { 0 } else { quiet + 1 };
        }
        line::listen_for_orders(false);
        self.d.attached
    }

    /// A packet of user data to the network.
    fn send_packet(&mut self, packet: &[u8]) {
        let number = self.next_data;
        let mut part = [0; 500];
        let n = sm::cut(packet, number, 0, &mut part);
        // one frame is enough for all we send
        if n == packet.len() + 4 && self.queue(|out| llc::write(llc::DATA, number & 0x1ff, &part[..n], out)) {
            self.next_data = (number + 1) & 0xfff;
            self.d.way.sent += packet.len() as u32;
            trace_packet(millis(), false, packet);
        }
    }

    /// Open the way, ask for a name, then either carry connections for the main program, or wait for echoes and load a
    /// little file; close. **May cost money.**
    fn internet(&mut self, access: Access) {
        let order = line::accept();
        let load = order.is_some();
        let (mut host, mut host_len) = order.unwrap_or(([0; line::HOST], 0));
        // SAFETY: in the job
        unsafe {
            if !load && spent() {
                return;
            }
            OPENED += !load as u8;
            ASKED = 0;
            #[cfg(feature = "ram-trial")]
            {
                TRACE.1 = 0;
            }
        }
        self.d.way = Way { step: 1, ..Way::default() };
        self.len = [0; 3];
        if let Some(m) = sm::open(ACCESS_POINT) {
            self.add(&m);
        }
        let began = millis();
        let id = (began as u16) ^ (*self.number as u16) | 1;
        let (mut us, mut server, mut far) = ([0; 4], [8, 8, 8, 8], None);
        // what is asked now: 0 to open, 1 the name, 2 and 3 echoes, 4 the file or a connection, 5 to close; 6 nothing, waiting
        // for the next order
        let (mut what, mut tries, mut asked, mut quiet, mut fails) = (0u8, 0u8, began, 0u8, 0u8);
        let mut open = false;
        let mut file = tcp::Fetch::new(us, server, 0, 0, REQUEST, FILE);
        let mut stream = tcp::Stream::new(us, server, (0, 0), 0);
        // connections so far: each has a port of its own
        let mut streams = 0u16;
        let (most_bytes, most_time) = if load { (LOAD_BYTES, LOAD_TIME) } else { (MOST_BYTES, MOST_TIME) };
        // when the file was asked for
        let mut wanted = began;
        loop {
            if service::stopping() {
                return;
            }
            let (sends, carried) = (self.len[0] > 0, self.carried.is_some());
            let round = self.round(access);
            self.show_way();
            let s = self.d.stays[3];
            let (good, bad, ours) = if round.is_some() { (s.good, s.bad, s.ours) } else { (0, 0, 0) };
            trace([
                millis(),
                (what as u32) << 8 | (class() as u32 | (small_window() as u32) << 6) << 24 | (sends as u32) << 4 | (carried as u32) << 5 | (s.up as u32) << 6 | round.map_or(0, |e| e as u32 + 1) << 16,
                (good as u32) << 16 | (bad as u32) << 8 | ours.min(255) as u32,
                (self.d.orders.0 as u32) << 24 | (self.d.orders.2 as u32) << 16 | (self.d.grants.0 as u32) << 8 | self.d.grants.1 as u32,
            ]);
            if round.is_none() && self.d.end != 2 {
                fails += 1;
                if fails >= 3 {
                    self.d.way.end = 5;
                    return;
                }
            }
            if LARGE {
                trace([millis(), 11 | (file.sure as u32) << 8 | (file.over() as u32) << 9 | file.head << 16, file.got, file.sum]);
            }
            // SAFETY: in the job
            let (fillers, lost) = unsafe { (INBOX.fillers, INBOX.lost) };
            self.d.way.other.1 = self.d.way.other.1.saturating_add(fillers);
            self.d.way.lost = self.d.way.lost.saturating_add(lost);
            if lost > 0 {
                trace([millis(), 15, lost as u32, 0]);
            }
            let mut news = false;
            // of the file in this round: when the first packet came, bytes after it, when the last one came
            let mut flow: Option<(u32, u32, u32)> = None;
            let (mut more, mut heard) = (false, false);
            // SAFETY: in the job; only `round` changes the inbox
            for (f, at) in unsafe { &*(&raw const INBOX) }.frames() {
                let mut reply = [0; 160];
                if let Some(n) = llc::agree(f, &mut reply) {
                    self.d.way.agreed += 1;
                    self.queue(|out| out.get_mut(..n).map(|o| o.copy_from_slice(&reply[..n])).map(|_| n));
                    continue;
                }
                let whole = f;
                let Some(f) = llc::read(f).filter(|f| !f.ciphered) else {
                    self.d.way.other.0 += 1;
                    self.d.way.odd.swap(0, 1);
                    self.d.way.odd[1] = (core::array::from_fn(|i| whole.get(i).copied().unwrap_or(0)), whole.len() as u16);
                    continue;
                };
                if f.to == llc::SIGNALLING {
                    self.note_word(f.data);
                    let (answer, event) = self.me.receive(f.data);
                    if let Some(m) = &answer {
                        self.add(m);
                    }
                    if matches!(event, Event::Refused(_) | Event::Detached { .. }) {
                        (self.d.way.end, self.d.attached) = (8, false);
                        // the network waits for our word on it
                        if answer.is_some() {
                            let _ = self.round(access);
                        }
                        return;
                    }
                    let (answer, event) = sm::receive(f.data);
                    if let Some(m) = &answer {
                        self.add(m);
                    }
                    match event {
                        sm::Event::Open { address, names } if what == 0 => {
                            (us, open, news) = (address, true, true);
                            line::mark(3);
                            self.d.way.names = names[0] != [0; 4];
                            if self.d.way.names {
                                server = names[0];
                            }
                            (self.d.way.step, self.d.way.ms[0]) = (2, at.wrapping_sub(asked));
                        }
                        sm::Event::Refused(cause) => {
                            (self.d.way.end, self.d.way.cause) = (3, cause);
                            return;
                        }
                        sm::Event::Closed(cause) => {
                            if what == 5 {
                                (self.d.way.step, self.d.way.end) = (6, self.d.way.end.max(1));
                                return;
                            }
                            // our answer still has to go out
                            (self.d.way.end, self.d.way.cause) = (4, cause);
                            let _ = self.round(access);
                            return;
                        }
                        _ => {}
                    }
                    continue;
                }
                // SAFETY: as above, nobody else uses it
                let Some(packet) = unsafe { &mut *(&raw mut JOINER) }.take(f.data).filter(|_| f.to == llc::DATA) else {
                    *(if f.data.first() == Some(&0x2b) { &mut self.d.way.other.1 } else { &mut self.d.way.other.2 }) += 1;
                    continue;
                };
                self.d.way.got += packet.len() as u32;
                trace_packet(at, true, packet);
                if what == 4 && load {
                    if let Some(speak) = line::take(&mut stream, packet) {
                        more |= speak;
                        heard = true;
                        continue;
                    }
                } else if what == 4 {
                    if let Some(n) = file.take(packet) {
                        more = true;
                        flow = Some(flow.map_or((at, 0, at), |(first, all, _)| (first, all + n as u32, at)));
                        (self.d.way.status, self.d.way.file) = (file.status, (file.got, at.wrapping_sub(wanted)));
                        continue;
                    }
                }
                match ip::read(packet, us) {
                    Some(ip::Came::Name { id: i, address, result }) if i == id && what == 1 => {
                        (self.d.way.name, far, news) = ((result, address.is_some()), address, true);
                        self.d.way.ms[1] = at.wrapping_sub(asked);
                        self.d.way.step = 3;
                        line::mark(4);
                    }
                    Some(ip::Came::Echo { id: i, number, .. }) if i == id && number == what as u16 => {
                        self.d.way.ms[what as usize] = at.wrapping_sub(asked);
                        (self.d.way.step, news) = (4, true);
                    }
                    Some(ip::Came::Failed(kind, code)) => self.d.way.failed = (kind, code),
                    _ => self.d.way.other.2 += 1,
                }
            }
            if let Some((first, bytes, last)) = flow.filter(|f| f.1 > 0) {
                self.d.way.flow.0 += bytes;
                self.d.way.flow.1 += last.wrapping_sub(first);
            }
            if self.len[0] > 0 {
                continue;
            }
            // too much or too long: only close, and that not for ever
            let late = millis().wrapping_sub(began);
            let much = self.d.way.sent + self.d.way.got > most_bytes;
            if what != 5 && (much || late > most_time) {
                self.d.way.end = if much { 6 } else { 7 };
                if !open {
                    return;
                }
                (what, news) = (4, true);
            } else if load && what < 4 && line::left() {
                if !open {
                    return;
                }
                (what, news) = (4, true);
            } else if load && what == 4 {
                if stream.over() || line::left() {
                    // a word to a server that said its last one keeps it from saying it again
                    if stream.connected() {
                        let mut packet = [0; 60];
                        let n = stream.stop(&mut packet);
                        self.send_packet(&packet[..n]);
                    }
                    line::ended(false);
                    line::listen_for_orders(true);
                    (what, quiet, tries) = (6, 0, 0);
                    continue;
                }
                if stream.connected() && (more || line::calls()) {
                    (quiet, tries) = (0, 0);
                    let mut packet = [0; 496];
                    let n = line::say(&stream, false, &mut packet);
                    self.send_packet(&packet[..n]);
                    continue;
                }
                if heard {
                    // only a confirmation
                    (quiet, tries) = (0, 0);
                    continue;
                }
            } else if what == 6 {
                if let Some((next, len)) = line::accept() {
                    line::listen_for_orders(false);
                    (1..=3).for_each(line::mark);
                    let same = next[..len] == host[..host_len] && far.is_some();
                    (host, host_len) = (next, len);
                    far = far.filter(|_| same);
                    if same {
                        line::mark(4);
                    }
                    // as if the step before had just been answered
                    (what, news) = (if same { 3 } else { 0 }, true);
                } else {
                    quiet += !sends as u8;
                    if quiet < LINGER {
                        continue;
                    }
                    line::listen_for_orders(false);
                    (what, news) = (4, true);
                }
            }
            if !load && what == 4 && file.over() {
                (news, self.d.way.step) = (true, 5);
            }
            if !load && what == 4 && more && !news {
                // the next word to the server at once
                (quiet, tries) = (0, 0);
                let mut packet = [0; 200];
                let n = file.say(&mut packet);
                self.send_packet(&packet[..n]);
                continue;
            }
            quiet = if news { 0 } else { quiet + 1 };
            // the network has up to 30 s to open (T3380); the rest is asked for again
            // one round to say it, at least one only to listen
            let patient = if what == 0 && !self.old { 6 } else { 2 };
            if !news && quiet < patient {
                continue;
            }
            tries = if news { 0 } else { tries + 1 };
            quiet = 0;
            let given_up = !news && tries >= if what == 4 { 6 } else if what == 0 && self.old { 1 } else { 2 };
            if what == 4 && (news || given_up) {
                let mut packet = [0; 60];
                let n = match load {
                    true if stream.connected() && !stream.over() => stream.stop(&mut packet),
                    false if file.connected() => file.stop(&mut packet),
                    _ => 0,
                };
                if n > 0 {
                    self.send_packet(&packet[..n]);
                }
                line::listen_for_orders(false);
                line::ended(given_up);
            }
            if given_up {
                match what {
                    0 | 5 => {
                        self.d.way.end = 2;
                        return;
                    }
                    _ => (what, tries) = (what + 1, 0),
                }
            } else if news {
                what += 1;
            }
            if load && what == 2 {
                // no echoes
                what = if far.is_some() { 4 } else { 5 };
            }
            asked = millis();
            if load && what == 4 && tries == 0 {
                match far {
                    Some(them) => {
                        streams += 1;
                        stream = tcp::Stream::new(us, them, (0xc000 | (id >> 2).wrapping_add(streams) & 0x3fff, 443), asked ^ (id as u32) << 16);
                    }
                    None => what = 5,
                }
            } else if what == 4 && tries == 0 {
                wanted = asked;
                match far {
                    Some(them) => {
                        file = tcp::Fetch::new(us, them, 0xc000 | id >> 2, asked ^ (id as u32) << 16, REQUEST, FILE);
                        if small_window() {
                            file.window = 5_472;
                        }
                    }
                    None => what = 5,
                }
            }
            if what == 0 {
                // the same request once more: the network takes it for the first one
                if let Some(m) = sm::open(ACCESS_POINT) {
                    self.add(&m);
                }
                continue;
            }
            let mut packet = [0; 496];
            let n = match what {
                1 => ip::ask(us, server, 0xc000 | id >> 2, id, if load { core::str::from_utf8(&host[..host_len]).unwrap_or("") } else { NAME }, &mut packet),
                4 if load => line::say(&stream, true, &mut packet),
                4 => file.say(&mut packet),
                // the second one is long
                2 | 3 => ip::ping(us, far.unwrap_or(server), id, what as u16, if what == 3 { 460 } else { 32 }, &mut packet),
                _ => 0,
            };
            if n > 0 {
                self.send_packet(&packet[..n]);
            } else {
                // closing must not fail for want of requests
                // SAFETY: in the job
                unsafe { ASKED = 0 };
                self.add(&sm::close());
            }
        }
    }

    /// The routing area we are in.
    fn here(&self) -> Option<[u8; 6]> {
        let mut a = [0; 6];
        a[..5].copy_from_slice(&self.p.system[2][5..10]);
        a[5] = self.si.routing_area;
        Some(a)
    }

    /// Wait for a packet channel, asking for one if there is something to send. Once more when the DSP was silent.
    fn channel(&mut self, access: Access, sends: bool) -> Option<Assignment> {
        self.listen(access, sends).or_else(|| {
            let (_, good, bad, ..) = self.d.last_ask;
            (good + bad == 0 && !service::stopping()).then(|| self.listen(access, sends))?
        })
    }

    /// Whether the DSP takes frames: more than its queue holds.
    fn alive(&mut self) -> bool {
        for _ in 0..8 {
            if !until(100, || queued() < 4) {
                return false;
            }
            queue(IDLE, *self.number, 0);
            *self.number += 1;
            while event().inspect(|&e| service::heard(e)).is_some() || burst::<9>().is_some() {}
        }
        true
    }

    fn listen(&mut self, access: Access, sends: bool) -> Option<Assignment> {
        if !self.alive() {
            // the DSP takes nothing any more: load it again and find the cell's frames
            self.d.restarts += 1;
            if !restart(self.p) {
                return None;
            }
            *self.number = self.p.frame_next;
            let sync = look_as(self.p, self.number, self.cell.radio, 2, 0)?;
            (self.cell.sync, self.cell.offset) = (sync, network_offset(&sync));
        }
        let name = self.me.name(self.here());
        let (radio, sync) = (self.cell.radio & 0x3ff, self.cell.sync);
        self.p.asked = Default::default();
        let requests = core::cell::RefCell::new(Requests::new(access, [5, 0, 0, 0, 0], Why::Data, ASK_CAP));
        let mut given = None;
        let shown = &mut self.d.down;
        self.d.ring = (get(SEND_IN), get(SEND_OUT), queued() as u16);
        let frames = if sends { ASK_EVERY * (access.tries.min(ASK_LIMIT) as u32 + 1) } else { PATIENCE };
        let others = &mut self.d.others;
        common_blocks(self.p, self.cell, self.number, frames, |p, b, _| {
            let q = requests.borrow();
            let sent = &q.sent[..p.asked.sent as usize];
            // the DSP may count the frame differently than we think
            let ours = sent.iter().flat_map(|&(byte, frame)| [0, 1, -1, 2, -2, 3, -3].map(|off| rr::reference(byte, (frame + HYPERFRAME).wrapping_add_signed(off) % HYPERFRAME)));
            given = ours.map(Some).chain([None]).find_map(|o| gprs::assignment(b, o)).filter(|a| !matches!(a.flow, Flow::Down { name: n, .. } if n != name));
            if matches!(given, Some(Assignment { flow: Flow::Down { .. }, .. })) {
                let rest = 12 + b[11] as usize;
                let at = |i: usize| b.get(rest + i).copied().unwrap_or(0);
                // the name ends in the middle of a byte
                *shown = ([b[3], b[4], b[5], b[6], b[10], b[11], at(4) & 15, at(5), at(6), at(7)], [[0; 4]; 12], 0);
            }
            if given.is_none() {
                q.answer(p, b);
            }
            // how many packet channels go to others: tells that we would see ours
            if given.is_none() && b[1] == 6 && b[2] == 0x3f && b[3] & 0x10 != 0 {
                *others = others.saturating_add(1);
            }
            given.is_some() || p.asked.answered != 0 || !sends && line::calls()
        }, |p, ours, frame| {
            let mut q = requests.borrow_mut();
            sends && frame % 51 == 20 && ours >= q.next && p.asked.sent < access.tries && q.send(p, ours, frame, radio, &sync)
        });
        self.d.asked += self.p.asked.sent as u8;
        self.d.wait = self.p.asked.wait;
        self.d.last_ask = (self.p.asked.sent as u8, self.p.stay.0 as u16, self.p.stay.1 as u16, get(SEND_IN), get(SEND_OUT), queued() as u16);
        self.p.stay = (0, 0);
        given
    }

    /// Stay on the packet channel until the flow is over, or until the network lets us answer during it. How it ended, and
    /// whether the network has all of `up`.
    fn stay(&mut self, a: &Assignment, up: Option<&mut Up>, carried: Option<Carried>, frame_down: impl FnMut(&[u8])) -> (End, bool) {
        let sends = up.is_some();
        let mut sent = false;
        let end = self.stay_on(a, up, carried, &mut sent, frame_down);
        (end, sends && (sent || end == End::Done))
    }

    fn stay_on(&mut self, a: &Assignment, mut up: Option<&mut Up>, carried: Option<Carried>, sent_all: &mut bool, mut frame_down: impl FnMut(&[u8])) -> End {
        // the slot and the numbers of the flows may change on the way
        let mut c = a.channel;
        let all = Channels::from_type1(&self.p.system[0]).or(Channels::parse(&[0; 16]));
        let places = |c: &rr::Channel| all.as_ref().and_then(|all| Sequence::new(&c.hop, all)).filter(|s| known(s, c));
        let Some(mut sequence) = places(&c) else { return End::Failed };
        let name = self.me.name(self.here());
        let (mut flow, turn, mut four, asked) = match a.flow {
            Flow::Up { flow, turn, four, asked, .. } => (flow, turn, Some(four), asked),
            Flow::Down { flow, asked, .. } => (flow, 0xff, None, asked),
            Flow::Single => return End::Failed,
        };
        // SAFETY: in the job, nobody else uses it
        let receiver = unsafe { &mut *(&raw mut RECEIVER) };
        let before = carried.and_then(|c| if let Flow::Down { flow, .. } = c.down.flow { Some(flow) } else { None });
        if before.is_none() {
            *receiver = Receiver::new(flow);
        }
        let mut down = before.or(up.is_none().then_some(flow));
        *sent_all = up.is_none();
        // something came that wants an answer; leave to give it
        let mut wants = carried.is_some() && up.is_none() && self.len[0] > 0;
        // another slot to go on in, and whether the flow there is a new one
        let mut moving: Option<(Assignment, u8, bool)> = None;
        let mut new_gammas = [0xff; 8];
        // the same for both flows at once, without leaving
        let mut change: Option<Change> = None;
        // when we last asked for it: again only when T3168 is over, or the network gives it twice
        let mut begged: Option<u32> = None;
        let answer = self.si.answer_ms as u32 * 13 / 60;
        let mut granted: Option<Assignment> = None;
        // where we send, and where we listen; `c` has the first slot to send in, and answers go out where we are asked
        let mut ours_up = carried.filter(|_| up.is_some()).and_then(|k| k.sending).unwrap_or(Sending::one(c.slot, turn));
        if let Some(up) = up.as_deref_mut() {
            up.spread(ours_up.count());
        }
        let mut granted_up: Option<Sending> = None;
        let mut slots = carried.map_or(0x80 >> c.slot, |k| k.slots);
        let mut next_slots = slots;
        let mut gammas = carried.map_or([0xff; 8], |k| k.gammas);
        gammas[c.slot as usize & 7] = a.gamma;
        for (i, g) in gammas.iter_mut().enumerate().filter(|(i, _)| ours_up.slots & 0x80 >> i != 0) {
            *g = ours_up.gammas[i].unwrap_or(if *g == 0xff { a.gamma } else { *g });
        }
        turns(&ours_up.turns);
        put_sure(TIMING, c.advance as u16);
        for w in uplink::packet_power(&self.si, self.level, a.alpha.unwrap_or(self.si.alpha), &gammas) {
            self.d.trouble += !send(w) as u8;
        }
        let offset = self.cell.offset;
        let net = |ours: u32| (ours + offset) % HYPERFRAME;
        let mut gain = attach::Gain::new(self.cell.radio);
        let began = *self.number;
        self.d.stays.rotate_left(1);
        self.d.stays[3] = sc_hal::dsp::Stay { up: up.is_some(), slot: c.slot, flow, channel: (if let Hop::Fixed(a) = c.hop { a } else { 0xffff }, c.training, a.gamma, c.advance), ..Default::default() };
        // both start on a block
        let mut start = began + a.start.map_or(0, |s| slot::start(net(began), s).wrapping_sub(net(began)));
        while slot::part(net(start)) != Some(0) {
            start += 1;
        }
        let mut handed = Handed::default();
        let received = |block: bool| block.then(|| rlc::control_ack(name));
        let mut due = match carried {
            Some(c) => c.due,
            None => Dues([asked.then(|| (net(start), c.slot, received(self.si.block_ack))), None, None, None]),
        };
        let (bsic, long) = ((self.cell.sync[9] >> 10) as u8 & 63, self.si.long_access);
        let mut heard = start;
        // when the network last let us send or said something to us
        let mut noticed = start;
        let mut over: Option<u32> = None;
        let mut result = End::Done;
        // what the block being queued does; the timing and the start are told once
        let (mut what, mut fresh, mut last_answer) = (Do::Listen, true, 0);
        // the slot, as a bit, that this block goes out in
        let mut sending = 0;
        let mut moved = millis();
        let linger = self.si.linger_ms as u32 * 13 / 60;
        loop {
            feed_watchdog();
            if let Some(e) = event() {
                service::heard(e);
                note(self.p, e);
                if let Some(k) = self.d.events.iter_mut().find(|k| k.0 == 0 || k.0 == e[0]) {
                    *k = (e[0], e[1]);
                }
                if e[0] & 0xff == WENT_OUT {
                    let frame = e[2] as u32 | (e[3] as u32 & 0xff) << 16;
                    let sent = (e[1] as i8) > 0;
                    self.d.told.0 = self.d.told.0.saturating_add(1);
                    self.d.told.1 = self.d.told.1.saturating_add(sent as u16);
                    self.d.report = [e[1], (*self.number as u16).wrapping_sub(e[2]), e[4]];
                    self.d.matched = self.d.matched.saturating_add(handed.report(frame, None, sent) as u16);
                }
            }
            let mut came = false;
            if let Some(w) = burst::<36>() {
                came = true;
                let ours = w[2] as u32 | (w[3] as u32 & 0xff) << 16;
                if w[0] == PACKET {
                    let good = w[1] == 0;
                    if self.d.stays[3].good.wrapping_add(self.d.stays[3].bad) % 8 == 0 {
                        trace_block(7, &w, gain.now);
                    }
                    gain.heard(good);
                    if !good && shown().now.running {
                        shown().now.bad += 1;
                    }
                    *(if good { &mut self.d.blocks.0 } else { &mut self.d.blocks.1 }) += 1;
                    *(if good { &mut self.d.stays[3].good } else { &mut self.d.stays[3].bad }) += 1;
                    let at = slot::part(net(ours));
                    self.d.place = (at.unwrap_or(4), w[4] as u8, w[8] as u8);
                    if let (true, Flow::Down { .. }) = (good, a.flow) {
                        let ([b0, b1], [b2, _]) = (w[9].to_be_bytes(), w[10].to_be_bytes());
                        let (_, list, n) = &mut self.d.down;
                        // which of the phones may send next is of no interest
                        let new = [(self.d.stays[3].good + self.d.stays[3].bad) as u8, b0 & 0xf8, b1, b2];
                        if *n == 0 || list.get(*n as usize - 1).is_some_and(|l| l[1..] != new[1..]) {
                            if let Some(to) = list.get_mut(*n as usize) {
                                *to = new;
                                *n += 1;
                            }
                        }
                    }
                    if good {
                        heard = *self.number;
                        let bytes: [u8; 54] = core::array::from_fn(|i| w[9 + i / 2].to_be_bytes()[i % 2]);
                        let b = &bytes[..[23, 34, 40, 54][(w[4] & 3) as usize]];
                        let first = net(ours) - at.unwrap_or(4) as u32;
                        let head = rlc::header(b);
                        let place = w[8] as u8 & 7;
                        let called = up.is_some() && head.turn == ours_up.turns[place as usize];
                        self.d.turns = self.d.turns.saturating_add(called as u16);
                        let (mut for_us, mut data, mut as_block) = (false, false, self.si.block_ack);
                        if called {
                            noticed = *self.number;
                        }
                        // the turn told in one block is for the next: no other word comes of what went out
                        if let (true, Some(at)) = (called, at) {
                            let next = if first % 13 == 8 { 5 } else { 4 };
                            handed.report(ours.wrapping_sub(at as u32) + next, Some(place), true);
                        }
                        match rlc::read(b) {
                            Some(block @ Down::Data { flow: f, .. }) if down == Some(f) => {
                                (for_us, data) = (true, true);
                                self.d.data = self.d.data.saturating_add(1);
                                self.d.way.codings[(w[4] & 3) as usize] += 1;
                                receiver.take(&block, |f| {
                                    wants |= llc::answered(f);
                                    frame_down(f);
                                });
                            }
                            Some(Down::Control(k)) => {
                                let kind = match k {
                                    Control::Acks { .. } => 9,
                                    Control::Release { .. } => 8,
                                    Control::Receive(_) => 2,
                                    Control::Poll { .. } => 4,
                                    Control::Send(_) => 10,
                                    Control::Change(_) => 7,
                                    Control::Other(k) => k,
                                };
                                // 37 only fills the channel
                                if kind != 37 {
                                    trace([millis(), 9 | (kind as u32) << 8 | (c.slot as u32) << 16, self.number.wrapping_sub(began), 0]);
                                }
                                if self.d.kinds[3] != kind {
                                    self.d.kinds.rotate_left(1);
                                    self.d.kinds[3] = kind;
                                }
                                match (k, up.as_deref_mut()) {
                                    (Control::Acks { flow: f, acks, name }, Some(up)) if f == flow => {
                                        for_us = true;
                                        self.d.acks = self.d.acks.saturating_add(1);
                                        if !up.acks(&acks, name) {
                                            return End::Lost;
                                        }
                                        if (up.done() || acks.done) && !*sent_all {
                                            *sent_all = true;
                                            let len = self.len[0] as u16;
                                            if len >= self.d.way.up.0 {
                                                self.d.way.up = (len, (*self.number - began) as u16);
                                            }
                                            turns(&[0xff; 8]);
                                        }
                                    }
                                    (Control::Release { flow: f }, _) if f == flow => {
                                        for_us = true;
                                        result = End::Lost;
                                        over.get_or_insert(*self.number);
                                    }
                                    (Control::Poll { to, block }, up) if to == To::Name(name) || up.is_some() && to == To::Up(flow) || down.is_some_and(|d| to == To::Down(d)) => {
                                        (for_us, as_block) = (true, block);
                                    }
                                    (Control::Send(g), _) if g.to == To::Name(name) || down.is_some_and(|d| g.to == To::Down(d)) => {
                                        for_us = true;
                                        self.d.grants.0 = self.d.grants.0.saturating_add(1);
                                        let here = g.radio.is_none_or(|(t, a)| t == c.training && a.hop(&c.hop) == Some(c.hop));
                                        match (g.flow, g.sending(slots, most()), down) {
                                            (Some(flow), Some(s), Some(_)) if here && *sent_all => {
                                                let slot = s.first();
                                                trace([millis(), 12 | (s.slots as u32) << 8 | (slots as u32) << 16, flow as u32, 0]);
                                                granted_up = Some(s);
                                                let mut channel = c;
                                                (channel.slot, channel.advance) = (slot, g.advance.unwrap_or(c.advance));
                                                granted = Some(Assignment { channel, flow: Flow::Up { flow, turn: s.turns[slot as usize], four: g.four, coding: g.coding, asked: false }, alpha: g.alpha.or(a.alpha), gamma: s.gammas[slot as usize].unwrap_or(gammas[slot as usize & 7].min(31)), start: g.start });
                                            }
                                            // another slot or frequency: not followed
                                            _ => self.d.grants.1 = self.d.grants.1.saturating_add(1),
                                        }
                                    }
                                    (Control::Change(o), up) if up.is_some() && o.to == To::Up(flow) || down.is_some_and(|d| o.to == To::Down(d)) => {
                                        for_us = true;
                                        self.d.orders.0 = self.d.orders.0.saturating_add(1);
                                        self.d.orders.1 = o.slots;
                                        let to = o.slots(most()).filter(|_| granted.is_none() && moving.is_none() && o.radio.is_none_or(|(_, a)| a.hop(&c.hop).is_some()));
                                        trace([
                                            millis(),
                                            10 | (o.slots as u32) << 8 | (c.slot as u32) << 16 | (to.is_some() as u32) << 24 | (o.renew as u32) << 25 | (*sent_all as u32) << 26,
                                            (o.down.map_or(0xff, u32::from)) << 24 | (o.up.map_or(0xff, u32::from)) << 16 | (down.map_or(0xff, u32::from)) << 8 | flow as u32,
                                            o.turns.iter().enumerate().fold(0, |m, (i, t)| m | t.map_or(0xf, |t| t.0 as u32) << (28 - 4 * i)),
                                        ]);
                                        match to {
                                            Some(_) => change = Some(o),
                                            None => self.d.orders.2 = self.d.orders.2.saturating_add(1),
                                        }
                                    }
                                    (Control::Receive(o), up) if o.to == To::Name(name) || up.is_some() && o.to == To::Up(flow) || down.is_some_and(|d| o.to == To::Down(d)) => {
                                        for_us = true;
                                        self.d.orders.0 = self.d.orders.0.saturating_add(1);
                                        (self.d.orders.1, self.d.order) = (o.slots, o.rest);
                                        trace([
                                            millis(),
                                            4 | (o.flow.map_or(0xff, u32::from)) << 8 | (o.slots as u32) << 16 | (c.slot as u32) << 24 | (*sent_all as u32) << 28 | (receiver.done() as u32) << 29,
                                            down.map_or(0xff, u32::from) << 24 | (o.elsewhere as u32) << 17 | o.radio.map_or(0, |(t, a)| 1 << 16 | (t as u32) << 12 | match a {
                                                Radio::Fixed(a) => a as u32,
                                                Radio::Hopping { offset, .. } => 0x800 | offset as u32,
                                            }),
                                            (o.rest >> 32) as u32,
                                        ]);
                                        let hop = o.radio.map_or(Some(c.hop), |(_, a)| a.hop(&c.hop));
                                        let same = hop == Some(c.hop) && o.radio.is_none_or(|(t, _)| t == c.training);
                                        match o.flow.or(down) {
                                            // our slot is among them: from the next block on we listen in all, also while we send
                                            Some(f) if same && !o.elsewhere && o.slots & 0x80 >> c.slot != 0 && most().allows(o.slots, granted_up.map_or(if *sent_all { 0x80 >> c.slot } else { ours_up.slots }, |g| g.slots)) => {
                                                if down != Some(f) || receiver.done() {
                                                    receiver.follow(down, f, o.renew);
                                                    down = Some(f);
                                                    over = None;
                                                }
                                                if o.slots != next_slots {
                                                    next_slots = o.slots;
                                                    shown().now.moves += 1;
                                                    for (i, g) in gammas.iter_mut().enumerate().filter(|(i, _)| (ours_up.slots | 0x80 >> c.slot) & 0x80 >> i == 0) {
                                                        *g = if o.slots & 0x80 >> i != 0 { o.gammas[i].unwrap_or(a.gamma) } else { 0xff };
                                                    }
                                                    for w in uplink::packet_power(&self.si, self.level, o.alpha.or(a.alpha).unwrap_or(self.si.alpha), &gammas) {
                                                        self.d.trouble += !send(w) as u8;
                                                    }
                                                }
                                            }
                                            // first the answer here, then over there; not while we send ourselves
                                            Some(f) if hop.is_some() && !o.elsewhere && *sent_all && granted.is_none() && o.within(most().down).is_some_and(|s| s != slots || !same) => {
                                                let mut channel = c;
                                                if o.slots & 0x80 >> c.slot == 0 {
                                                    channel.slot = o.slots.leading_zeros() as u8 & 7;
                                                }
                                                channel.advance = o.advance.unwrap_or(c.advance);
                                                channel.training = o.radio.map_or(c.training, |(t, _)| t);
                                                channel.hop = hop.unwrap_or(c.hop);
                                                let gamma = o.gammas[channel.slot as usize & 7].unwrap_or(a.gamma);
                                                new_gammas = core::array::from_fn(|i| if o.slots & 0x80 >> i != 0 { o.gammas[i].unwrap_or(a.gamma) } else { 0xff });
                                                let flow = Flow::Down { name, flow: f, acknowledged: true, asked: false };
                                                moving = Some((Assignment { channel, flow, alpha: o.alpha.or(a.alpha), gamma, start: o.start }, o.slots, o.renew));
                                            }
                                            // too many or too far apart, or away from the slot we send in: not followed yet
                                            _ => self.d.orders.2 = self.d.orders.2.saturating_add(1),
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            Some(Down::Data { flow: f, .. }) => {
                                let s = &mut self.d.stays[3];
                                (s.others, s.other) = (s.others.saturating_add(1), f);
                            }
                            _ => {}
                        }
                        shown().block(for_us, data.then_some((w[4] & 3) as u8), b.len() - 3);
                        if for_us {
                            noticed = *self.number;
                            let s = &mut self.d.stays[3];
                            let when = (*self.number - began) as u16;
                            s.when = (if s.ours == 0 { when } else { s.when.0 }, when);
                            s.ours += 1;
                        }
                        if let Some(after) = head.answer.filter(|_| for_us) {
                            let say = match down.filter(|_| data) {
                                Some(f) => {
                                    // 0 = as many bytes as it takes
                                    let want = (wants && *sent_all && granted.is_none() && begged.is_none_or(|b| *self.number > b + answer)).then_some(0);
                                    if want.is_some() {
                                        begged = Some(*self.number);
                                    }
                                    self.d.grants.2 = self.d.grants.2.saturating_add(want.is_some() as u8);
                                    Some(rlc::down_ack(f, &receiver.acks(), want))
                                }
                                None => received(as_block),
                            };
                            if !due.add((slot::answer(first, after) % HYPERFRAME, place, say)) {
                                self.d.late = self.d.late.saturating_add(1);
                            }
                            self.d.stays[3].asked += 1;
                            self.d.polls = self.d.polls.saturating_add(1);
                        }
                        if *sent_all && (down.is_none() || receiver.done()) {
                            over.get_or_insert(*self.number);
                        }
                    }
                }
            }
            if queued() >= 4 {
                if millis().wrapping_sub(moved) > 1000 {
                    self.d.stopped = true;
                    return End::Failed;
                }
                // several slots bring several blocks in the time of one
                if !came {
                    rest();
                }
                continue;
            }
            moved = millis();
            let number = *self.number;
            let frame = net(number);
            let part = slot::part(frame);
            self.d.stays[3].frames = (number - began) as u16;
            if part == Some(0) {
                (what, sending, slots) = (Do::Listen, 0, next_slots);
                shown().slots(down.map_or(0, |_| slots), if up.is_some() && !*sent_all { ours_up.slots } else { 0 });
                if let Some((there, slots, renew)) = moving.filter(|_| due.none() && (last_answer == 0 || number >= last_answer + 8)) {
                    if let Flow::Down { flow, .. } = there.flow {
                        receiver.follow(down, flow, renew);
                    }
                    shown().now.moves += 1;
                    self.carried = Some(Carried { up: None, down: there, due: Dues::default(), slots, gammas: new_gammas, sending: None });
                    return End::Moved;
                }
                if let Some((o, (new_slots, new_up))) = change.and_then(|o| Some((o, o.slots(most())?))).filter(|_| due.none() && (last_answer == 0 || number >= last_answer + 8)) {
                    change = None;
                    let mut there = c;
                    (there.slot, there.advance) = (new_up.first(), o.advance.unwrap_or(c.advance));
                    if let Some((training, radio)) = o.radio {
                        (there.training, there.hop) = (training, radio.hop(&c.hop).unwrap_or(c.hop));
                    }
                    let Some(s) = places(&there) else { return End::Failed };
                    (c, sequence) = (there, s);
                    if let Some(f) = o.down.or(down) {
                        receiver.follow(down, f, o.renew);
                        down = Some(f);
                    }
                    // what waits in the ring is for the old slot: blocks not confirmed are sent again anyway
                    put_sure(SEND_IN, get(SEND_OUT));
                    handed = Handed::default();
                    if let Some(up) = up.as_deref_mut() {
                        (flow, ours_up, four) = (o.up.unwrap_or(flow), new_up, Some(o.four));
                        up.rename(flow);
                        up.spread(new_up.count());
                    }
                    turns(&if *sent_all { [0xff; 8] } else { ours_up.turns });
                    // only the slots to send in have their power told: answers in the others go with that of the first
                    let own = new_up.gammas[c.slot as usize & 7].unwrap_or(a.gamma);
                    (slots, next_slots) = (new_slots, new_slots);
                    gammas = core::array::from_fn(|i| if (slots | new_up.slots) & 0x80 >> i != 0 { new_up.gammas[i].unwrap_or(own) } else { 0xff });
                    put_sure(TIMING, c.advance as u16);
                    for w in uplink::packet_power(&self.si, self.level, o.alpha.or(a.alpha).unwrap_or(self.si.alpha), &gammas) {
                        self.d.trouble += !send(w) as u8;
                    }
                    start = number + o.start.map_or(0, |s| slot::start(frame, s).wrapping_sub(frame));
                    (over, fresh, heard, noticed) = (None, true, start, start);
                    self.d.stays[3].slot = c.slot;
                    shown().now.moves += 1;
                }
                // the last answer is out; the network may still say something for a moment after a flow down
                let wait = if down.is_none() { 0 } else { linger };
                let ended = moving.is_none() && change.is_none() && over.is_some_and(|o| due.none() && number >= last_answer + 4 && number > o + wait);
                let why = [ended, number > heard + SILENCE, number > noticed + UNNOTICED, number > began + LONGEST];
                if why.contains(&true) {
                    let s = &self.d.stays[3];
                    trace([
                        millis(),
                        5 | (why.iter().position(|w| *w).unwrap_or(0) as u32) << 8 | (*sent_all as u32) << 16 | (receiver.done() as u32) << 17 | down.map_or(0xff, u32::from) << 24,
                        (s.asked as u32) << 24 | (s.answered as u32) << 16 | self.d.acks as u32,
                        (s.when.0 as u32) << 16 | s.when.1 as u32,
                    ]);
                }
                if ended || number > heard + SILENCE || number > noticed + UNNOTICED || number > began + LONGEST || service::stopping() {
                    until(60, || queued() == 0);
                    return if ended { result } else if up.is_some() && self.d.acks > 0 { End::Lost } else { End::Failed };
                }
                if let (Some(up), Some(flow)) = (granted, down) {
                    // the last answer is on its way, nothing of it is left in the ring
                    if last_answer == 0 || number >= last_answer + 8 {
                        let down = Assignment { channel: up.channel, flow: Flow::Down { name, flow, acknowledged: true, asked: false }, start: None, ..*a };
                        self.carried = Some(Carried { up: Some(up), down, due, slots: next_slots, gammas, sending: granted_up });
                        return End::Granted;
                    }
                }
                handed.tick(number - queued() as u32);
                // entries laid into the ring, one for each slot at most
                let mut laid = 0;
                for d in due.0.iter_mut() {
                    let Some((at, slot, say)) = *d else { continue };
                    // missed, unless it is still to come within a second
                    let ahead = (at + HYPERFRAME - frame) % HYPERFRAME;
                    if ahead == 0 && number >= start && laid < most().up {
                        let entry = match &say {
                            Some(b) => uplink::packet(number, slot, true, b),
                            None => uplink::packet_bursts(number, slot, bsic, long),
                        };
                        let (waiting, oldest) = handed.pending(slot);
                        trace([millis(), 13 | (slot as u32) << 8 | (waiting as u32) << 12 | (say.is_some() as u32) << 16 | (sending as u32) << 24, at, if waiting > 0 { number.wrapping_sub(oldest) } else { 0 }]);
                        if lay_packet(&entry) {
                            (what, last_answer) = (Do::Both, number);
                            sending |= 0x80 >> slot;
                            laid += 1;
                            self.d.stays[3].answered += 1;
                            self.d.answers = self.d.answers.saturating_add(1);
                        }
                        *d = None;
                    } else if ahead == 0 || ahead > 3000 {
                        self.d.late = self.d.late.saturating_add(1);
                        *d = None;
                    }
                }
                if let Some(up) = up.as_deref_mut().filter(|_| number >= start && !*sent_all && over.is_none()) {
                    let (mut first, free) = (None, ours_up.slots & !sending);
                    for slot in (0..8u8).filter(|s| free & 0x80 >> s != 0) {
                        if laid >= most().up || handed.full(ours_up.count()) {
                            break;
                        }
                        let Some(b) = core::iter::from_fn(|| handed.again()).find(|b| up.open(b)).or_else(|| up.next()) else { break };
                        // the only open block needs no second slot
                        if first == Some(b[2]) {
                            break;
                        }
                        first = first.or(Some(b[2]));
                        // if there is no room it is given again later
                        handed.add(number, slot, b);
                        if !lay_packet(&uplink::packet(number, slot, false, &b)) {
                            self.d.trouble = self.d.trouble.saturating_add(1);
                            trace([millis(), 14 | (get(SEND_IN) as u32) << 8 | (get(SEND_OUT) as u32) << 16 | (get(SEND_FULL) as u32) << 24, laid as u32, 0]);
                            if laid == 0 {
                                put(SEND_FULL, 0);
                                put(SEND_IN, 0);
                                put(SEND_OUT, 0);
                            }
                            break;
                        }
                        if what == Do::Listen {
                            what = if self.alone && down.is_none() { Do::Send } else { Do::Both };
                        }
                        sending |= 0x80 >> slot;
                        laid += 1;
                        self.d.given = self.d.given.saturating_add(1);
                    }
                }
                if laid > 0 && !send(uplink::packet_command(laid)) {
                    self.d.trouble = self.d.trouble.saturating_add(1);
                }
            }
            match part.filter(|_| number >= start) {
                Some(part) => {
                    let radio = dsp_number(sequence.channel(&c.hop, frame)).unwrap_or(0);
                    let mut r = uplink::packet_record(what, number, frame, part, uplink::Slots { down: slots, up: sending }, c.training, radio, gain.now, four);
                    if core::mem::take(&mut fresh) {
                        // timing place 0, and that a flow begins
                        r[5] |= 0x40 | (four.is_some() as u16) << 15;
                    }
                    push(&r, &[0xffff; 3]);
                }
                None => {
                    queue(IDLE, number, 0);
                }
            }
            *self.number += 1;
        }
    }
}

/// Tell the DSP when we are called in each slot, 0xff = never: so that it does not send in one that is not ours.
fn turns(turns: &[u8; 8]) {
    turns.iter().enumerate().for_each(|(i, &t)| put(TURNS + i, t as u16));
}

/// The message in a frame of the signalling, if it is one.
fn signalling(f: &[u8], to: &mut [u8; 160]) -> Option<usize> {
    let f = llc::read(f).filter(|f| f.to == llc::SIGNALLING && !f.ciphered && f.data.len() <= to.len())?;
    to[..f.data.len()].copy_from_slice(f.data);
    Some(f.data.len())
}

/// Nothing to do: keep the DSP's frames going. It stops for good when nobody takes what it tells.
fn idle(number: &mut u32) {
    feed_watchdog();
    if let Some(e) = event() {
        service::heard(e);
    }
    let _ = burst::<9>();
    if queued() < 4 {
        queue(IDLE, *number, 0);
        *number += 1;
    } else {
        rest();
    }
}
