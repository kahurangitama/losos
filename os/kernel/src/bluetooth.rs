//! The Bluetooth session: the one owner of power, pairing, sending and receiving.
//! Callers read `State`, `ask` for something, and call `step` often; pages and words are theirs.
use sc_hal::{BtPair, BtSend, BtStatus, Platform, Storage};

/// The device paired last: address, link key, name length (bit 7: a headset), name.
const BOND_FILE: &str = "/BTBOND.BIN";
const BOND_LEN: usize = 47;
const NAME: usize = 24;
const NO_LINK: u8 = 1;
/// How often to look for something new while no file is moving and an app wants the time.
const LOOK_MS: u32 = 100;
/// The start stage from which the radio works.
const STARTED: u8 = 12;
/// Every start stage once, with some to spare.
const STARTS: usize = 16;

/// Text that came from the other device.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Name<const N: usize> {
    bytes: [u8; N],
    len: u8,
}

impl<const N: usize> Name<N> {
    pub const EMPTY: Self = Self { bytes: [0; N], len: 0 };

    fn new(s: &[u8]) -> Self {
        let mut n = Self::EMPTY;
        let len = s.len().min(N);
        n.bytes[..len].copy_from_slice(&s[..len]);
        n.len = len as u8;
        n
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    /// `None` when there is no name or it is not text.
    pub fn get(&self) -> Option<&str> {
        core::str::from_utf8(self.bytes()).ok().filter(|s| !s.is_empty())
    }
}

/// A file the paired device wants to send.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Offer {
    pub name: Name<32>,
    pub size: Option<u32>,
}

/// An offered file, from the question to its end.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Incoming {
    pub offer: Offer,
    pub stage: Stage,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    /// Waits for the user's answer.
    Asked,
    /// On its way, with the bytes stored so far.
    Moving(u32),
    Received,
    NotReceived(NotReceived),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct State {
    /// The user wants Bluetooth on. A failed pairing turns the controller off: ask for `On` again.
    pub want: bool,
    /// What the controller said last; `None` = this board has no Bluetooth.
    pub status: Option<BtStatus>,
    /// Visible or connecting since this time, or why not.
    pub visible: Option<Result<u32, u16>>,
    pub pair: Option<BtPair>,
    /// The device being paired from the phone, or the one that is paired.
    pub peer: Option<[u8; 6]>,
    pub peer_name: Name<NAME>,
    /// Stays after its end until `Wish::Answer(false)`: the user has seen it.
    pub incoming: Option<Incoming>,
    /// A file is on its way to the paired device: percent done.
    pub sending: Option<u8>,
    /// How the last send ended: 0 sent, else the failure code (1 no link, 2 no service, 3 RFCOMM, 4 OBEX, 5 refused, 6 other).
    pub last: Option<u8>,
}

impl State {
    pub const OFF: Self = Self { want: false, status: None, visible: None, pair: None, peer: None, peer_name: Name::EMPTY, incoming: None, sending: None, last: None };

    /// The radio is on and works.
    pub fn ready(&self) -> bool {
        self.status.is_some_and(|s| s.error == 0 && s.stage >= STARTED && s.controller.is_some_and(|c| c.address_ok))
    }

    pub fn paired(&self) -> bool {
        self.pair == Some(BtPair::Paired)
    }

    /// Other devices can find the phone, or it is connecting to one.
    pub fn is_visible(&self) -> bool {
        matches!(self.visible, Some(Ok(_)))
    }
}

pub enum Wish<'a> {
    /// Blocks for seconds. Waits for the device paired earlier.
    On,
    Off,
    Visible(bool),
    /// Blocks for about 10 seconds; the devices are in `State::status`.
    Search,
    /// Pair with a device found by `Search`; `name` is what to call it.
    Pair { addr: [u8; 6], name: &'a str },
    /// Both devices show the same code, or not.
    Confirm(bool),
    /// Forget the paired device and turn off.
    Unpair,
    /// Send the file at `path` as `name`.
    Send { path: &'a str, name: &'a str, size: u32 },
    /// Stop sending; there is no event for it.
    Cancel,
    /// Take the offered file, or not. `false` also stops the one on its way, and puts away the result of the last one.
    Answer(bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Refusal {
    Busy,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    /// Something in `State` is different.
    Changed,
    /// An offer came or went: `State::incoming`.
    Offer,
    Paired,
    NotPaired(NotPaired),
    Sent,
    /// With the code of `State::last`.
    NotSent(u8),
    Received,
    NotReceived(NotReceived),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NotPaired {
    /// Nobody came while the phone was visible.
    Hidden,
    /// One of the two did not confirm the code.
    Cancelled,
    TimedOut,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NotReceived {
    Interrupted,
    /// The card did not take it.
    NotStored,
}

pub struct Session {
    state: State,
    /// The file being sent.
    path: [u8; crate::BT_PATH_MAX],
    path_len: usize,
    /// An app sends it and follows it by itself: no event for the shell.
    by_app: bool,
    /// The file being received, empty = none, and how much of it is stored.
    file: Name<16>,
    stored: u32,
    /// The user stopped it: the rest is refused.
    dropped: bool,
    /// What happened while an app ran, for the shell.
    missed: Option<Event>,
    looked: u32,
}

impl Session {
    pub const fn new() -> Self {
        Self { state: State::OFF, path: [0; crate::BT_PATH_MAX], path_len: 0, by_app: false, file: Name::EMPTY, stored: 0, dropped: false, missed: None, looked: 0 }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn ask<S: Storage, P: Platform>(&mut self, wish: Wish, p: &mut P, st: &mut S) -> Result<(), Refusal> {
        let s = &mut self.state;
        let ok = match wish {
            Wish::On => return self.on(p, st),
            Wish::Off => {
                self.off(p, st);
                true
            }
            Wish::Unpair => {
                let _ = st.remove(BOND_FILE);
                self.off(p, st);
                true
            }
            Wish::Visible(on) => {
                s.pair = None;
                s.visible = match p.bt_visible(on) {
                    Some(Ok(())) if on => Some(Ok(p.millis())),
                    Some(Err(op)) => Some(Err(op)),
                    _ => None,
                };
                s.status = p.bt_status();
                if on {
                    (s.peer, s.peer_name) = (None, Name::EMPTY);
                }
                !matches!(s.visible, Some(Err(_)))
            }
            Wish::Search => {
                let r = p.bt_search();
                s.status = p.bt_status();
                r.is_some_and(|r| matches!(r[0], 0x11..=0x13))
            }
            Wish::Pair { addr, name } => {
                (s.peer, s.peer_name) = (Some(addr), Name::new(name.as_bytes()));
                s.visible = p.bt_pair_laptop(addr).map(|r| r.map(|()| p.millis()));
                s.status = p.bt_status();
                s.pair = s.is_visible().then_some(BtPair::Connecting);
                s.is_visible()
            }
            Wish::Confirm(same) => {
                p.bt_pair_confirm(same);
                true
            }
            Wish::Send { path, name, size } => return self.send(path, name, size, p),
            Wish::Cancel => {
                if s.sending.take().is_some() {
                    p.bt_send_cancel();
                }
                true
            }
            Wish::Answer(accept) => {
                match &mut s.incoming {
                    Some(Incoming { stage: stage @ Stage::Asked, .. }) => {
                        p.bt_file_answer(accept);
                        if accept {
                            *stage = Stage::Moving(0);
                            return Ok(());
                        }
                    }
                    Some(Incoming { stage: Stage::Moving(_), .. }) if accept => return Ok(()),
                    Some(Incoming { stage: Stage::Moving(_), .. }) => {
                        self.dropped = true;
                        self.discard(st);
                    }
                    _ => {}
                }
                self.state.incoming = None;
                true
            }
        };
        if ok { Ok(()) } else { Err(Refusal::Failed) }
    }

    /// Move everything on a little. At most one event a call: call again soon.
    pub fn step<S: Storage, P: Platform>(&mut self, p: &mut P, st: &mut S) -> Option<Event> {
        self.missed.take().or_else(|| self.advance(p, st))
    }

    /// `step` without what was kept for the shell.
    pub(crate) fn advance<S: Storage, P: Platform>(&mut self, p: &mut P, st: &mut S) -> Option<Event> {
        if self.state.status.is_none() {
            self.state.status = p.bt_status();
            if self.state.status.is_some() {
                return Some(Event::Changed);
            }
        }
        let paired = self.pairing(p, st);
        if paired.is_some() {
            return paired;
        }
        if self.state.sending.is_some() {
            feed(p, st, core::str::from_utf8(&self.path[..self.path_len]).unwrap_or(""));
            let (code, event) = match p.bt_send_poll() {
                BtSend::Done => (0, Event::Sent),
                BtSend::Failed(c) => (c.max(1), Event::NotSent(c.max(1))),
                BtSend::Busy(done) => {
                    self.state.sending = Some(done.min(100));
                    return self.receive(p, st);
                }
                // switched off under it
                BtSend::Idle => (NO_LINK, Event::NotSent(NO_LINK)),
            };
            (self.state.last, self.state.sending) = (Some(code), None);
            if !self.by_app {
                return Some(event);
            }
        }
        self.receive(p, st)
    }

    /// `step` for while an app runs: the shell learns about it afterwards.
    pub fn step_under_app<S: Storage, P: Platform>(&mut self, p: &mut P, st: &mut S) {
        let now = p.millis();
        let moving = self.state.sending.is_some() || matches!(self.state.incoming, Some(Incoming { stage: Stage::Moving(_), .. }));
        // A headset sends no files, and the platform keeps its sound going by itself.
        if !moving && (!self.state.paired() || now.wrapping_sub(self.looked) < LOOK_MS || p.bt_indicator() == Some(true)) {
            return;
        }
        self.looked = now;
        if let Some(event) = self.advance(p, st) {
            self.keep(event);
        }
    }

    /// Keep what happened for the shell. A received file stays: the shell has to look for new pictures.
    pub(crate) fn keep(&mut self, event: Event) {
        let small = matches!(event, Event::Changed | Event::Offer | Event::NotReceived(_));
        if self.missed.is_none() || !small && self.missed != Some(Event::Received) {
            self.missed = Some(event);
        }
    }

    /// `Wish::Send` from the running app.
    pub(crate) fn send_for_app<P: Platform>(&mut self, path: &str, size: u32, p: &mut P) -> Result<(), Refusal> {
        self.send(path, path.rsplit('/').next().unwrap_or(path), size, p)?;
        self.by_app = true;
        Ok(())
    }

    /// The running app's file: `sc_abi::bt_send`.
    pub(crate) fn app_status(&self) -> i32 {
        match (self.by_app, self.state.sending, self.state.last) {
            (true, Some(done), _) => done as i32,
            (true, None, Some(0)) => sc_abi::bt_send::DONE,
            (true, None, Some(code)) => -(code as i32),
            _ => sc_abi::bt_send::IDLE,
        }
    }

    /// The running app no longer wants its file sent, or it ended.
    pub(crate) fn app_cancel<P: Platform>(&mut self, p: &mut P) {
        if core::mem::take(&mut self.by_app) && self.state.sending.take().is_some() {
            p.bt_send_cancel();
        }
    }

    fn send<P: Platform>(&mut self, path: &str, name: &str, size: u32, p: &mut P) -> Result<(), Refusal> {
        if size == 0 || path.len() > self.path.len() {
            return Err(Refusal::Failed);
        }
        if self.state.sending.is_some() || !p.bt_send_start(name.as_bytes(), size as usize) {
            return Err(Refusal::Busy);
        }
        self.path[..path.len()].copy_from_slice(path.as_bytes());
        self.path_len = path.len();
        (self.state.sending, self.state.last, self.by_app) = (Some(0), None, false);
        Ok(())
    }

    /// The controller was used past the session: see what is left of it.
    pub(crate) fn reread<P: Platform>(&mut self, p: &mut P) {
        if !self.state.paired() {
            (self.state.visible, self.state.pair) = (None, None);
        }
        self.state.status = p.bt_status();
    }

    fn on<S: Storage, P: Platform>(&mut self, p: &mut P, st: &mut S) -> Result<(), Refusal> {
        let s = &mut self.state;
        s.want = true;
        (s.visible, s.pair) = (None, None);
        let mut last = 0;
        for _ in 0..STARTS {
            p.bt_start();
            s.status = p.bt_status();
            match s.status {
                Some(b) if b.error == 0 && b.stage < STARTED && b.stage > last => last = b.stage,
                _ => break,
            }
        }
        if s.ready() {
            self.restore_bond(p, st);
            return Ok(());
        }
        s.want = false;
        p.bt_off();
        s.status = p.bt_status();
        Err(Refusal::Failed)
    }

    fn off<S: Storage, P: Platform>(&mut self, p: &mut P, st: &mut S) {
        self.discard(st);
        self.state.incoming = None;
        let s = &mut self.state;
        s.want = false;
        p.bt_off();
        (s.visible, s.pair, s.peer, s.peer_name) = (None, None, None, Name::EMPTY);
        s.status = p.bt_status();
    }

    fn pairing<S: Storage, P: Platform>(&mut self, p: &mut P, st: &mut S) -> Option<Event> {
        let pair = p.bt_pair_poll()?;
        if self.state.pair == Some(pair) {
            return None;
        }
        let was = self.state.pair.replace(pair);
        let event = match (was, pair) {
            (_, BtPair::Paired) => {
                self.save_bond(p, st);
                Event::Paired
            }
            // the platform's own code for "nobody answered in time"
            (Some(BtPair::Waiting), BtPair::Failed(0xff)) => Event::NotPaired(NotPaired::Hidden),
            (Some(BtPair::Confirm(_)), BtPair::Failed(_)) => Event::NotPaired(NotPaired::Cancelled),
            (_, BtPair::Failed(0xff)) => Event::NotPaired(NotPaired::TimedOut),
            (_, BtPair::Failed(_)) => Event::NotPaired(NotPaired::Failed),
            _ => return Some(Event::Changed),
        };
        if event != Event::Paired {
            // the controller was switched off, and forgot the file
            self.discard(st);
            self.state.incoming = self.state.incoming.and_then(|i| match i.stage {
                Stage::Asked => None,
                Stage::Moving(_) => Some(Incoming { stage: Stage::NotReceived(NotReceived::Interrupted), ..i }),
                _ => Some(i),
            });
        }
        self.state.visible = None;
        self.state.status = p.bt_status();
        Some(event)
    }

    fn receive<S: Storage, P: Platform>(&mut self, p: &mut P, st: &mut S) -> Option<Event> {
        let offer = p.bt_file_offer().map(|(name, size)| Offer { name: Name::new(name), size });
        let asked = self.state.incoming.filter(|i| i.stage == Stage::Asked).map(|i| i.offer);
        if asked != offer {
            self.state.incoming = offer.map(|offer| Incoming { offer, stage: Stage::Asked });
            self.dropped = false;
            return Some(Event::Offer);
        }
        let part = p.bt_file()?;
        let (data, end) = (part.data, part.end);
        let stored = !self.dropped
            && end != Some(false)
            && if part.first {
                self.stored = 0;
                self.file = Name::EMPTY;
                create(st, part.name, data, &mut self.file)
            } else {
                self.file.get().is_some_and(|f| append(st, f, self.stored, data))
            };
        self.stored += data.len() as u32;
        if !stored {
            self.discard(st);
        }
        p.bt_file_done(stored);
        if self.dropped {
            return None;
        }
        let (stage, event) = match end {
            None if stored => (Stage::Moving(self.stored), None),
            Some(false) => (Stage::NotReceived(NotReceived::Interrupted), Some(Event::NotReceived(NotReceived::Interrupted))),
            _ if stored => (Stage::Received, Some(Event::Received)),
            _ => (Stage::NotReceived(NotReceived::NotStored), Some(Event::NotReceived(NotReceived::NotStored))),
        };
        if event.is_some() {
            self.file = Name::EMPTY;
        }
        if let Some(i) = &mut self.state.incoming {
            i.stage = stage;
        }
        event
    }

    /// Do not leave half a file.
    fn discard<S: Storage>(&mut self, st: &mut S) {
        if let Some(f) = self.file.get() {
            let _ = st.remove(f);
        }
        self.file = Name::EMPTY;
    }

    fn save_bond<S: Storage, P: Platform>(&self, p: &mut P, st: &mut S) {
        let Some((addr, key, audio)) = p.bt_bond() else { return };
        let mut b = [0u8; BOND_LEN];
        let name = self.state.peer_name.bytes();
        b[..6].copy_from_slice(&addr);
        b[6..22].copy_from_slice(&key);
        b[22] = name.len() as u8 | (audio as u8) << 7;
        b[23..23 + name.len()].copy_from_slice(name);
        let _ = st.write_file(BOND_FILE, &b);
    }

    /// Wait for the device paired earlier, without a code.
    fn restore_bond<S: Storage, P: Platform>(&mut self, p: &mut P, st: &mut S) {
        let mut b = [0u8; BOND_LEN];
        let len = |b: &[u8; BOND_LEN]| (b[22] & 0x7f) as usize;
        if !matches!(st.read(BOND_FILE, 0, &mut b), Ok(BOND_LEN)) || len(&b) > NAME {
            return;
        }
        let (addr, key): ([u8; 6], [u8; 16]) = (b[..6].try_into().unwrap(), b[6..22].try_into().unwrap());
        if p.bt_restore(addr, key, b[22] & 0x80 != 0) {
            let s = &mut self.state;
            (s.peer, s.peer_name, s.pair) = (Some(addr), Name::new(&b[23..23 + len(&b)]), Some(BtPair::Paired));
        }
    }
}

/// Read the next part of the file being sent, if there is room for one.
fn feed<S: Storage, P: Platform>(p: &mut P, st: &mut S, path: &str) {
    let Some((at, buf)) = p.bt_send_want() else { return };
    let mut n = 0;
    while n < buf.len() {
        match st.read(path, at + n as u32, &mut buf[n..]) {
            Ok(0) | Err(_) => break,
            Ok(r) => n += r,
        }
    }
    let ok = n == buf.len();
    p.bt_send_loaded(ok);
}

/// Store the start of a received file as `/BTnnnn.EXT` (8.3 names only); the first free number wins.
/// `file` is set once something was created.
fn create<S: Storage>(st: &mut S, name: &[u8], data: &[u8], file: &mut Name<16>) -> bool {
    let ext = name.iter().rposition(|&b| b == b'.').map_or(&[][..], |i| &name[i + 1..]);
    let ext = &ext[..ext.len().min(3)];
    let mut b = *b"/BT0000.DAT";
    let mut len = b.len();
    if !ext.is_empty() && ext.iter().all(u8::is_ascii_alphanumeric) {
        len = 8 + ext.len();
        b[8..len].copy_from_slice(ext);
        b[8..len].make_ascii_uppercase();
    }
    for n in 1..10000u32 {
        for (i, d) in [1000, 100, 10, 1].into_iter().enumerate() {
            b[3 + i] = b'0' + (n / d % 10) as u8;
        }
        let Ok(path) = core::str::from_utf8(&b[..len]) else { return false };
        if st.read(path, 0, &mut [0u8; 1]).is_ok() {
            continue;
        }
        *file = Name::new(path.as_bytes());
        return st.write_file(path, data).is_ok() && holds(st, path, 0, data);
    }
    false
}

fn append<S: Storage>(st: &mut S, path: &str, at: u32, data: &[u8]) -> bool {
    data.is_empty() || (st.append(path, data).is_ok() && holds(st, path, at, data))
}

/// Read it back: a file only counts as received when the card holds exactly these bytes, up to its end.
fn holds<S: Storage>(st: &mut S, path: &str, at: u32, data: &[u8]) -> bool {
    let mut chunk = [0u8; 512];
    let mut off = 0;
    while off < data.len() {
        let want = chunk.len().min(data.len() - off);
        match st.read(path, at + off as u32, &mut chunk[..want]) {
            Ok(n) if n > 0 && chunk[..n] == data[off..off + n] => off += n,
            _ => return false,
        }
    }
    st.read(path, at + off as u32, &mut chunk[..1]).is_ok_and(|n| n == 0)
}
