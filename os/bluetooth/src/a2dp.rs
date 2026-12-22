//! A2DP source over L2CAP: opens signalling and media channels to PSM 0x19 and drives `avdtp::Source`.
use crate::avdtp::{Error, Source, State, PSM};

/// Local channel ids; `opp` and `opp_client` use lower ones.
pub const FIRST_CID: u16 = 0xa0;
const SIGNAL_CID: u16 = 0xa0;
const MEDIA_CID: u16 = 0xa1;
const SLOTS: usize = 6;
const PACKET: usize = 32;
const MTU: u16 = 335;
const DEFAULT_MTU: u16 = 672;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Idle,
    /// Opening the signalling channel.
    Signal,
    /// Channel open, AVDTP procedure in progress.
    Setup,
    /// Opening the media channel.
    Media,
    Streaming,
    Suspended,
    /// 1x L2CAP refused (x = low result bits), 0x20 configuration, 0x21 peer closed, 0x22 queue full,
    /// 0x23 timeout, 0x3x AVDTP error.
    Failed(u8),
}

#[derive(Clone, Copy)]
struct Chan {
    remote: u16,
    cfg_in: bool,
    cfg_out: bool,
    mtu: u16,
}

const CLOSED: Chan = Chan { remote: 0, cfg_in: false, cfg_out: false, mtu: DEFAULT_MTU };

pub struct A2dp {
    out: [([u8; PACKET], u8, u16); SLOTS],
    head: usize,
    count: usize,
    link: Link,
    id: u8,
    chans: [Chan; 2],
    source: Source,
}

fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

impl A2dp {
    pub fn new(ssrc: u32) -> Self {
        A2dp {
            out: [([0; PACKET], 0, 0); SLOTS],
            head: 0,
            count: 0,
            link: Link::Idle,
            id: 0x40,
            chans: [CLOSED; 2],
            source: Source::new(ssrc, 0, 0),
        }
    }

    pub fn link(&self) -> Link {
        self.link
    }

    pub fn state(&self) -> State {
        self.source.state()
    }

    pub fn source(&mut self) -> &mut Source {
        &mut self.source
    }

    /// How many SBC frames fit one media packet of at most `space` bytes; 0 unless the stream runs.
    pub fn room(&self, space: usize) -> usize {
        match (self.link, self.source.codec()) {
            (Link::Streaming, Some(c)) => ((space.min(self.chans[1].mtu as usize)).saturating_sub(13) / c.frame_len()).min(15),
            _ => 0,
        }
    }

    /// Wrap encoded frames in a media packet for `out`: the channel to send it on and its length.
    pub fn media(&mut self, frames: &[u8], out: &mut [u8]) -> Option<(u16, usize)> {
        let n = self.source.media(frames, out).ok()?;
        Some((self.chans[1].remote, n))
    }

    /// Negotiation is under way.
    pub fn busy(&self) -> bool {
        self.count > 0 || matches!(self.link, Link::Signal | Link::Setup | Link::Media)
    }

    pub fn begin(&mut self) {
        if self.link == Link::Idle {
            self.link = Link::Signal;
            self.connect(SIGNAL_CID);
        }
    }

    pub fn timeout(&mut self) {
        self.fail(0x23);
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

    fn push(&mut self, cid: u16, parts: &[&[u8]]) {
        if self.count == SLOTS {
            return self.fail(0x22);
        }
        let slot = &mut self.out[(self.head + self.count) % SLOTS];
        let mut n = 0;
        for p in parts {
            slot.0[n..n + p.len()].copy_from_slice(p);
            n += p.len();
        }
        slot.1 = n as u8;
        slot.2 = cid;
        self.count += 1;
    }

    fn fail(&mut self, code: u8) {
        if !matches!(self.link, Link::Failed(_)) {
            self.link = Link::Failed(code);
        }
    }

    fn signal(&mut self, code: u8, d: &[u8]) {
        self.id = if self.id >= 0x7e { 0x41 } else { self.id + 1 };
        let id = self.id;
        self.push(1, &[&[code, id, d.len() as u8, 0], d]);
    }

    fn connect(&mut self, cid: u16) {
        self.signal(2, &[PSM as u8, 0, cid as u8, 0]);
    }

    fn chan(&mut self, cid: u16) -> Option<&mut Chan> {
        self.chans.get_mut(cid.checked_sub(FIRST_CID)? as usize)
    }

    pub fn input(&mut self, cid: u16, sdu: &[u8]) {
        if matches!(self.link, Link::Idle) {
            return;
        }
        match cid {
            1 => self.on_signal(sdu),
            SIGNAL_CID => self.on_avdtp(sdu),
            _ => {}
        }
    }

    fn on_signal(&mut self, mut b: &[u8]) {
        while b.len() >= 4 {
            let (code, id, len) = (b[0], b[1], word(b, 2) as usize);
            let Some(d) = b.get(4..4 + len) else { return };
            b = &b[4 + len..];
            match code {
                // Connection Response: result 1 means a final answer follows.
                3 if len == 8 => {
                    let (remote, cid, result) = (word(d, 0), word(d, 2), word(d, 4));
                    let Some(c) = self.chan(cid) else { continue };
                    match result {
                        0 => {
                            c.remote = remote;
                            let r = remote.to_le_bytes();
                            let m = MTU.to_le_bytes();
                            self.signal(4, &[r[0], r[1], 0, 0, 1, 2, m[0], m[1]]);
                        }
                        1 => {}
                        _ => self.fail(0x10 | result as u8 & 15),
                    }
                }
                4 if len >= 4 => {
                    let cid = word(d, 0);
                    let Some(c) = self.chan(cid) else { continue };
                    let mut o = &d[4..];
                    while let [kind, n, rest @ ..] = o {
                        let n = *n as usize;
                        if rest.len() < n {
                            break;
                        }
                        if kind & 0x7f == 1 && n == 2 {
                            c.mtu = word(rest, 0);
                        }
                        o = &rest[n..];
                    }
                    // Bit 0: more options follow in another request.
                    c.cfg_in = d[2] & 1 == 0;
                    let (r, m) = (c.remote.to_le_bytes(), c.mtu.to_le_bytes());
                    self.push(1, &[&[5, id, 10, 0], &[r[0], r[1], d[2] & 1, 0, 0, 0, 1, 2, m[0], m[1]]]);
                    self.maybe_open(cid);
                }
                5 if len >= 6 => {
                    let cid = word(d, 0);
                    let Some(c) = self.chan(cid) else { continue };
                    if word(d, 4) == 0 {
                        c.cfg_out = true;
                        self.maybe_open(cid);
                    } else {
                        self.fail(0x20);
                    }
                }
                6 if len == 4 && self.chan(word(d, 0)).is_some() => {
                    self.push(1, &[&[7, id, 4, 0], d]);
                    self.fail(0x21);
                }
                _ => {}
            }
        }
    }

    fn maybe_open(&mut self, cid: u16) {
        let Some(&mut c) = self.chan(cid) else { return };
        if !(c.cfg_in && c.cfg_out) {
            return;
        }
        let step = match (cid, self.link) {
            (SIGNAL_CID, Link::Signal) => self.source.begin(),
            (MEDIA_CID, Link::Media) => self.source.media_connected(c.mtu),
            _ => return,
        };
        self.advance(step);
    }

    /// Follows a finished AVDTP step with the next command or channel.
    fn advance(&mut self, step: Result<(), Error>) {
        if let Err(e) = step {
            if e != Error::Stale {
                self.fail(0x30 | e as u8);
            }
            return;
        }
        match self.source.state() {
            State::NeedMedia => {
                self.link = Link::Media;
                return self.connect(MEDIA_CID);
            }
            State::Streaming => self.link = Link::Streaming,
            State::Suspended => self.link = Link::Suspended,
            _ => self.link = Link::Setup,
        }
        let mut b = [0; 14];
        if let Ok(c) = self.source.command(&mut b) {
            let remote = self.chans[0].remote;
            self.push(remote, &[c]);
        }
    }

    fn on_avdtp(&mut self, b: &[u8]) {
        if b.len() < 2 || matches!(self.link, Link::Failed(_)) {
            return;
        }
        if b[0] & 3 != 0 {
            let step = self.source.response(b);
            return self.advance(step);
        }
        let (label, sig) = (b[0] & 0xf0, b[1] & 0x3f);
        let remote = self.chans[0].remote;
        let accept = [label | 2, sig];
        match sig {
            // Discover: one audio source, SEID 1.
            1 => {
                let used = !matches!(self.source.state(), State::Idle | State::Discover | State::Capabilities);
                self.push(remote, &[&accept, &[4 | (used as u8) << 1, 0]])
            }
            // Get (All) Capabilities: SBC stereo, as `Source` offers.
            2 | 12 => self.push(remote, &[&accept, &[1, 0, 7, 6, 0, 0, 0x32, 0x15, 2, 53]]),
            // Set Configuration: the endpoint is ours to configure.
            3 => self.push(remote, &[&[label | 3, sig, 0, 0x13]]),
            7 | 9 => match self.source.peer_set(sig == 7) {
                Ok(()) => {
                    self.link = if sig == 7 { Link::Streaming } else { Link::Suspended };
                    self.push(remote, &[&accept])
                }
                // Bad state, with the first failing SEID.
                Err(_) => self.push(remote, &[&[label | 3, sig, 4, 0x31]]),
            },
            8 | 10 => {
                self.push(remote, &[&accept]);
                self.fail(0x21);
            }
            13 => self.push(remote, &[&accept]),
            _ => self.push(remote, &[&[label | 1, sig]]),
        }
    }
}
