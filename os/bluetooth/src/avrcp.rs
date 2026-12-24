//! Buttons of Bluetooth headphones: AVRCP 1.0 target over AVCTP. Either side may open the channel to PSM 0x17.
//! Values as in BlueZ `profiles/audio/avctp.c` and Android `avrc_defs.h`.

pub const PSM: u16 = 0x17;
/// Local channel ids: ours, and one the headphones opened. `a2dp` has the two below.
pub const FIRST_CID: u16 = 0xa2;
const OURS: usize = 0;
const THEIRS: usize = 1;
/// Class of the remote control profile, big-endian as AVCTP carries it.
const PID: [u8; 2] = [0x11, 0x0e];
const PANEL: u8 = 0x09 << 3;
const SLOTS: usize = 6;
const PACKET: usize = 48;
const MTU: u16 = 335;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Play,
    Stop,
    Pause,
    Next,
    Previous,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Closed,
    Asked,
    /// Which configuration directions are done.
    Setup { inward: bool, outward: bool },
    Open,
}

#[derive(Clone, Copy)]
struct Chan {
    remote: u16,
    stage: Stage,
}

pub struct Avrcp {
    out: [([u8; PACKET], u8, u16); SLOTS],
    head: usize,
    count: usize,
    id: u8,
    chans: [Chan; 2],
    button: Option<Button>,
}

fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

impl Default for Avrcp {
    fn default() -> Self {
        Self::new()
    }
}

impl Avrcp {
    pub const fn new() -> Self {
        Avrcp {
            out: [([0; PACKET], 0, 0); SLOTS],
            head: 0,
            count: 0,
            id: 0x20,
            chans: [Chan { remote: 0, stage: Stage::Closed }; 2],
            button: None,
        }
    }

    pub fn open(&self) -> bool {
        self.chans.iter().any(|c| c.stage == Stage::Open)
    }

    /// Open the channel unless the headphones already did.
    pub fn begin(&mut self) {
        if self.chans.iter().all(|c| c.stage == Stage::Closed) {
            self.chans[OURS].stage = Stage::Asked;
            self.signal(2, &[PSM as u8, 0, FIRST_CID as u8, 0]);
        }
    }

    /// The last button pressed, once.
    pub fn button(&mut self) -> Option<Button> {
        self.button.take()
    }

    pub fn pop(&mut self, buf: &mut [u8]) -> Option<(u16, usize)> {
        if self.count == 0 {
            return None;
        }
        let (bytes, len, cid) = self.out[self.head];
        let n = len as usize;
        buf.get_mut(..n)?.copy_from_slice(&bytes[..n]);
        self.head = (self.head + 1) % SLOTS;
        self.count -= 1;
        Some((cid, n))
    }

    /// What does not fit is cut, and without a free slot the packet is dropped: the peer asks again.
    fn push(&mut self, cid: u16, parts: &[&[u8]]) {
        if self.count == SLOTS {
            return;
        }
        let slot = &mut self.out[(self.head + self.count) % SLOTS];
        let mut n = 0;
        for p in parts {
            let take = p.len().min(PACKET - n);
            slot.0[n..n + take].copy_from_slice(&p[..take]);
            n += take;
        }
        slot.1 = n as u8;
        slot.2 = cid;
        self.count += 1;
    }

    fn signal(&mut self, code: u8, d: &[u8]) {
        self.id = if self.id >= 0x3e { 0x21 } else { self.id + 1 };
        let id = self.id;
        self.push(1, &[&[code, id, d.len() as u8, 0], d]);
    }

    fn configure(&mut self, i: usize, remote: u16) {
        self.chans[i] = Chan { remote, stage: Stage::Setup { inward: false, outward: false } };
        let (r, m) = (remote.to_le_bytes(), MTU.to_le_bytes());
        self.signal(4, &[r[0], r[1], 0, 0, 1, 2, m[0], m[1]]);
    }

    fn find(&self, cid: u16) -> Option<usize> {
        let i = cid.checked_sub(FIRST_CID)? as usize;
        (self.chans.get(i)?.stage != Stage::Closed).then_some(i)
    }

    pub fn input(&mut self, cid: u16, sdu: &[u8]) {
        if cid == 1 {
            self.on_signal(sdu);
        } else if let Some(i) = self.find(cid) {
            self.on_command(self.chans[i].remote, sdu);
        }
    }

    fn on_signal(&mut self, mut b: &[u8]) {
        while b.len() >= 4 {
            let (code, id, len) = (b[0], b[1], word(b, 2) as usize);
            let Some(d) = b.get(4..4 + len) else { return };
            b = &b[4 + len..];
            match code {
                2 if len == 4 && word(d, 0) == PSM => {
                    let cid = FIRST_CID as u8 + THEIRS as u8;
                    self.push(1, &[&[3, id, 8, 0, cid, 0, d[2], d[3], 0, 0, 0, 0]]);
                    self.configure(THEIRS, word(d, 2));
                }
                3 if len == 8 => {
                    let Some(i) = self.find(word(d, 2)).filter(|&i| self.chans[i].stage == Stage::Asked) else { continue };
                    match word(d, 4) {
                        0 => self.configure(i, word(d, 0)),
                        1 => {} // a final answer follows
                        _ => self.chans[i].stage = Stage::Closed,
                    }
                }
                4 if len >= 4 => {
                    let Some(i) = self.find(word(d, 0)) else { continue };
                    let r = self.chans[i].remote.to_le_bytes();
                    self.push(1, &[&[5, id, (len + 2) as u8, 0, r[0], r[1], d[2] & 1, 0, 0, 0], &d[4..]]);
                    // Bit 0: more options follow in another request.
                    if d[2] & 1 == 0 {
                        self.configured(i, true);
                    }
                }
                5 if len >= 6 => {
                    let Some(i) = self.find(word(d, 0)) else { continue };
                    if word(d, 4) == 0 {
                        self.configured(i, false);
                    } else {
                        self.chans[i].stage = Stage::Closed;
                    }
                }
                6 if len == 4 => {
                    if let Some(i) = self.find(word(d, 0)) {
                        self.push(1, &[&[7, id, 4, 0], d]);
                        self.chans[i].stage = Stage::Closed;
                    }
                }
                _ => {}
            }
        }
    }

    fn configured(&mut self, i: usize, by_peer: bool) {
        if let Stage::Setup { inward, outward } = &mut self.chans[i].stage {
            *(if by_peer { &mut *inward } else { &mut *outward }) = true;
            if *inward && *outward {
                self.chans[i].stage = Stage::Open;
            }
        }
    }

    fn on_command(&mut self, remote: u16, b: &[u8]) {
        // Only whole commands: bits 3..2 tell a fragment, bit 1 a response.
        if b.len() < 3 || b[0] & 0x0e != 0 {
            return;
        }
        let label = b[0] & 0xf0;
        if b[1..3] != PID {
            return self.push(remote, &[&[label | 3, b[1], b[2]]]);
        }
        let [kind, unit, op, args @ ..] = &b[3..] else { return };
        let mut answer = |code: u8, args: &[&[u8]]| {
            let head = [label | 2, PID[0], PID[1], code, *unit, *op];
            match args {
                [a, rest] => self.push(remote, &[&head, a, rest]),
                _ => self.push(remote, &[&head, args[0]]),
            }
        };
        const NOT_IMPLEMENTED: u8 = 8;
        const ACCEPTED: u8 = 9;
        const STABLE: u8 = 12;
        match (kind & 15, *op) {
            // Pass through: bit 7 of the key marks its release.
            (0, 0x7c) if *unit == PANEL && !args.is_empty() => {
                let button = match args[0] & 0x7f {
                    0x44 => Button::Play,
                    0x45 => Button::Stop,
                    0x46 => Button::Pause,
                    0x4b => Button::Next,
                    0x4c => Button::Previous,
                    _ => return answer(NOT_IMPLEMENTED, &[args]),
                };
                answer(ACCEPTED, &[args]);
                if args[0] & 0x80 == 0 {
                    self.button = Some(button);
                }
            }
            // Unit and subunit info: a panel.
            (1, 0x30 | 0x31) if args.len() >= 2 => answer(STABLE, &[&[7, PANEL], &args[2..]]),
            _ => answer(NOT_IMPLEMENTED, &[args]),
        }
    }
}
