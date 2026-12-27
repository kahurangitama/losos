//! One connection to a server on the internet, between the main program, which talks through it (`net`), and the job, which carries
//! the bytes over the packet network (`packet`). The job is never interrupted; the main program masks interrupts.
use crate::{hw::millis, irq::masked, task};
use sc_gsm::tcp::{Ring, Stream};

/// The longest name of a server.
pub const HOST: usize = 64;
/// After so long without a byte from the server the main program is told that the connection broke.
const STALL_MS: u32 = 120_000;
/// So long after the main program's last word another one may follow: the end of the handshake and the request then go in one packet. Each
/// packet needs leave from the network to send.
const MORE_MS: u32 = 60;
/// Tries to reach a server before that.
const TRIES: u8 = 2;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    /// The main program wants a connection.
    Wanted,
    /// The job works on it.
    Open,
    /// Over; what came can still be read.
    Ended,
}

struct Line {
    state: State,
    host: ([u8; HOST], usize),
    port: u16,
    tries: u8,
    /// The server has answered.
    reached: bool,
    /// Bytes for the main program, more than a window, and from it.
    came: Ring<12_288>,
    goes: Ring<1024>,
    /// How many of `goes` are on their way, and how much room the server was told of.
    sent: usize,
    told: usize,
    /// When the main program last gave something to send.
    given: u32,
    /// When the server last sent something.
    since: u32,
    /// What the job listens for beside the network.
    ear: Ear,
}
#[derive(Clone, Copy, PartialEq)]
enum Ear {
    Shut,
    /// The connection stands: something to send, or the end.
    Stream,
    /// The way into the internet is open, no connection: another order.
    Order,
}

const _: () = assert!(Stream::WINDOW < 12_288);
static mut LINE: Line =
    Line { state: State::Idle, host: ([0; HOST], 0), port: 443, tries: 0, reached: false, came: Ring::new(), goes: Ring::new(), sent: 0, told: 0, given: 0, since: 0, ear: Ear::Shut };

/// Only for the job, or with interrupts masked; no reference is kept.
fn line() -> &'static mut Line {
    unsafe { &mut *(&raw mut LINE) }
}

// ---- the main program

/// When the last connections got where, in milliseconds since the start, the newest last: 0 asked for, 1 the job began, 2 in the packet
/// network, 3 the way into the internet open, 4 the server's address known, 5 connected, 6 encrypted, 7 the first of the file, 8 over;
/// then how long our own arithmetic took, and whether the stay in the packet network was an old one.
pub type Log = [u32; 11];
pub const OVER: usize = 8;
static mut LOGS: [Log; 4] = [[0; 11]; 4];

pub fn logs() -> [Log; 4] {
    // SAFETY: plain words
    unsafe { LOGS }
}
fn log() -> &'static mut Log {
    // SAFETY: plain words, each written by one side; no reference is kept
    unsafe { &mut (*(&raw mut LOGS))[3] }
}
/// The newest connection got to `step`.
pub fn mark(step: usize) {
    let l = log();
    if l[0] != 0 && l[step] == 0 && l[OVER] == 0 {
        l[step] = millis();
    }
}
pub fn worked(ms: u32) {
    log()[9] += ms;
}
/// The last step of the newest connection, from 1; 0 = none is on its way.
pub fn step() -> u32 {
    let l = log();
    if l[0] == 0 || l[OVER] != 0 { 0 } else { 1 + (0..OVER).rev().find(|&i| l[i] != 0).unwrap_or(0) as u32 }
}

/// Ask for a connection to `host` instead of the one before.
pub fn open(host: &str, port: u16) -> bool {
    if !task::running() || host.len() > HOST {
        return false;
    }
    masked(|| {
        // SAFETY: interrupts are masked
        unsafe { (*(&raw mut LOGS)).rotate_left(1) };
        *log() = [0; 11];
        log()[0] = millis().max(1);
        let l = line();
        l.host.0[..host.len()].copy_from_slice(host.as_bytes());
        l.port = port;
        (l.host.1, l.tries, l.reached, l.since, l.state) = (host.len(), 0, false, millis(), State::Wanted);
        l.came.clear();
        l.goes.clear();
        (l.sent, l.told) = (0, 0);
    });
    true
}
pub fn close() {
    masked(|| line().state = State::Idle)
}
fn dead(l: &Line) -> bool {
    matches!(l.state, State::Idle | State::Ended) || !task::running() || millis().wrapping_sub(l.since) > STALL_MS
}
/// Bytes from the server: `None` = not yet, 0 = no more will come.
pub fn recv(to: &mut [u8]) -> Option<usize> {
    masked(|| {
        let l = line();
        let n = l.came.look(to);
        l.came.drop_first(n);
        (n > 0 || dead(l)).then_some(n)
    })
}
/// How many bytes were taken: `None` = no room yet, 0 = the connection is over.
pub fn send(data: &[u8]) -> Option<usize> {
    masked(|| {
        let l = line();
        if dead(l) {
            return Some(0);
        }
        l.given = millis();
        Some(l.goes.put(data)).filter(|&n| n > 0)
    })
}

// ---- the job

/// Somebody waits for a connection.
pub(super) fn wanted() -> bool {
    line().state == State::Wanted
}
/// Take the order; the name of the server.
pub(super) fn accept() -> Option<([u8; HOST], usize)> {
    let l = line();
    if l.state != State::Wanted {
        return None;
    }
    (l.state, l.tries, l.sent, l.told) = (State::Open, l.tries + 1, 0, 0);
    Some(l.host)
}
/// Of the server of the last order.
pub(super) fn port() -> u16 {
    line().port
}
/// The stay in the packet network was one of before.
pub(super) fn old_stay() {
    log()[10] = 1;
}
/// The network has forgotten us: once more from the beginning. That was not the server's fault and does not count.
pub(super) fn once_more() {
    let l = line();
    if l.state == State::Open {
        (l.state, l.tries) = (State::Wanted, l.tries.saturating_sub(1));
    }
}
/// The main program does not want the connection any more, or already another one.
pub(super) fn left() -> bool {
    line().state != State::Open
}
/// The connection is over: whoever did not even reach the server may try `again`.
pub(super) fn ended(again: bool) {
    let l = line();
    if l.state == State::Open {
        l.state = if again && !l.reached && l.tries < TRIES { State::Wanted } else { State::Ended };
    }
}
pub(super) fn listen_for_orders(on: bool) {
    line().ear = if on { Ear::Order } else { Ear::Shut };
}
/// The job has something to do for the main program and need not wait for the network.
pub(super) fn calls() -> bool {
    let l = line();
    match l.ear {
        Ear::Shut => false,
        Ear::Order => l.state == State::Wanted,
        // the server was told that there is hardly any room, and now there is
        Ear::Stream => l.state != State::Open || l.sent < l.goes.len() && millis().wrapping_sub(l.given) >= MORE_MS || l.told < Stream::PIECE && l.came.room() >= Stream::WINDOW / 2,
    }
}
/// The packet to send now; its length. What is on its way already goes only `again`, from the first byte that is not confirmed, when nothing
/// came for long.
pub(super) fn say(s: &Stream, again: bool, out: &mut [u8]) -> usize {
    let l = line();
    let mut piece = [0; Stream::PIECE];
    if again {
        l.sent = 0;
    }
    let before = l.sent;
    let n = if s.connected() { l.goes.look_behind(before, &mut piece) } else { 0 };
    let room = l.came.room();
    (l.sent, l.told) = (before + n, room);
    s.say_behind(before, &piece[..n], room, out)
}
/// A packet came. `None` = not of this connection, else whether the server waits for a word from us.
pub(super) fn take(s: &mut Stream, packet: &[u8]) -> Option<bool> {
    let l = line();
    let before = s.connected();
    // the buffers may already belong to the next order
    let open = l.state == State::Open;
    let c = s.take(packet, if open { l.goes.len() } else { 0 }, l.came.room())?;
    if !open {
        return Some(false);
    }
    l.goes.drop_first(c.done);
    l.sent = l.sent.saturating_sub(c.done);
    if let Some((at, data)) = c.later {
        l.came.put_ahead(at, data);
    }
    l.came.put(c.new);
    l.came.grow(c.joined);
    l.since = millis();
    if s.connected() {
        (l.reached, l.ear) = (true, Ear::Stream);
        mark(5);
    }
    // also about what came before its turn: the server learns of the gap
    Some(!before || !c.new.is_empty() || c.later.is_some() || s.over())
}
