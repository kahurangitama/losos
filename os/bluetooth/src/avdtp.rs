//! AVDTP initiator, single signaling packets, local audio source SEID 1.
//! SBC stereo, 16 blocks, 8 subbands, loudness, 44.1 or 48 kHz.
pub const PSM: u16 = 0x19;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Discover,
    Capabilities,
    Configure,
    Open,
    NeedMedia,
    Start,
    Streaming,
    Suspend,
    Suspended,
    Close,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    WrongState,
    Stale,
    Malformed,
    Unsupported,
    Rejected,
    Mtu,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Codec {
    pub hz: u32,
    pub bitpool: u8,
}
impl Codec {
    pub fn frame_len(self) -> usize {
        12 + 2 * self.bitpool as usize
    }
    fn frequency(self) -> u8 {
        if self.hz == 44100 {
            0x20
        } else {
            0x10
        }
    }
    fn parse(mut b: &[u8]) -> Result<Self, Error> {
        let mut transport = false;
        let mut codec = None;
        while !b.is_empty() {
            let &[id, n, ref rest @ ..] = b else {
                return Err(Error::Malformed);
            };
            let body = rest.get(..n as usize).ok_or(Error::Malformed)?;
            b = &rest[n as usize..];
            match (id, body) {
                (1, []) if !transport => transport = true,
                (1, _) => return Err(Error::Malformed),
                (7, [0, 0, mode, flags, min, max]) if codec.is_none() => {
                    if *min < 2 || min > max || *max > 250 {
                        return Err(Error::Malformed);
                    }
                    if mode & 2 == 0 || flags & 0x15 != 0x15 || *min > 53 {
                        return Err(Error::Unsupported);
                    }
                    let hz = if mode & 0x20 != 0 {
                        44100
                    } else if mode & 0x10 != 0 {
                        48000
                    } else {
                        return Err(Error::Unsupported);
                    };
                    codec = Some(Self {
                        hz,
                        bitpool: (*max).min(53),
                    });
                }
                (7, _) => return Err(Error::Unsupported),
                _ => {}
            }
        }
        codec.filter(|_| transport).ok_or(Error::Unsupported)
    }
}

pub struct Source {
    state: State,
    label: u8,
    sinks: u64,
    peer: u8,
    codec: Option<Codec>,
    mtu: usize,
    seq: u16,
    timestamp: u32,
    ssrc: u32,
}
use State::*;
impl Source {
    /// Supply fresh RTP identifiers for each session.
    pub fn new(ssrc: u32, seq: u16, timestamp: u32) -> Self {
        Self {
            state: Idle,
            label: 0,
            sinks: 0,
            peer: 0,
            codec: None,
            mtu: 0,
            seq,
            timestamp,
            ssrc,
        }
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn codec(&self) -> Option<Codec> {
        self.codec
    }
    pub fn begin(&mut self) -> Result<(), Error> {
        self.transition(Idle, Discover)
    }
    pub fn suspend(&mut self) -> Result<(), Error> {
        self.transition(Streaming, Suspend)
    }
    pub fn resume(&mut self) -> Result<(), Error> {
        self.transition(Suspended, Start)
    }
    pub fn close(&mut self) -> Result<(), Error> {
        if !matches!(self.state, Streaming | Suspended) {
            return Err(Error::WrongState);
        }
        self.state = Close;
        Ok(())
    }
    /// The peer started or suspended the stream.
    pub fn peer_set(&mut self, on: bool) -> Result<(), Error> {
        let (from, to) = if on { (State::Suspended, State::Streaming) } else { (State::Streaming, State::Suspended) };
        if self.state != from {
            return Err(Error::WrongState);
        }
        self.state = to;
        Ok(())
    }
    fn transition(&mut self, from: State, to: State) -> Result<(), Error> {
        if self.state != from {
            return Err(Error::WrongState);
        }
        self.state = to;
        Ok(())
    }
    /// Call after a second L2CAP channel to PSM 0x19 has opened.
    pub fn media_connected(&mut self, mtu: u16) -> Result<(), Error> {
        if self.state != NeedMedia {
            return Err(Error::WrongState);
        }
        if (mtu as usize) < 13 + self.codec.unwrap().frame_len() {
            return Err(Error::Mtu);
        }
        self.mtu = mtu as usize;
        self.state = Start;
        Ok(())
    }
    fn signal(&self) -> Result<u8, Error> {
        Ok(match self.state {
            Discover => 1,
            Capabilities => 2,
            Configure => 3,
            Open => 6,
            Start => 7,
            Close => 8,
            Suspend => 9,
            _ => return Err(Error::WrongState),
        })
    }
    /// Repeatable until the corresponding ACCEPT/REJECT arrives.
    pub fn command<'a>(&self, out: &'a mut [u8; 14]) -> Result<&'a [u8], Error> {
        out[0] = self.label << 4;
        out[1] = self.signal()?;
        out[2] = self.peer << 2;
        let len = match self.state {
            Discover => 2,
            Configure => {
                let c = self.codec.unwrap();
                out[3..].copy_from_slice(&[
                    4,
                    1,
                    0,
                    7,
                    6,
                    0,
                    0,
                    c.frequency() | 2,
                    0x15,
                    c.bitpool,
                    c.bitpool,
                ]);
                14
            }
            _ => 3,
        };
        Ok(&out[..len])
    }
    fn next_sink(&mut self) -> Result<(), Error> {
        if self.sinks == 0 {
            self.state = Idle;
            return Err(Error::Unsupported);
        }
        self.peer = self.sinks.trailing_zeros() as u8;
        self.sinks &= self.sinks - 1;
        self.state = Capabilities;
        Ok(())
    }
    pub fn response(&mut self, b: &[u8]) -> Result<(), Error> {
        let signal = self.signal()?;
        if b.len() < 2 || b[0] & 12 != 0 {
            return Err(Error::Malformed);
        }
        if b[0] >> 4 != self.label || b[1] != signal || b[0] & 3 == 0 {
            return Err(Error::Stale);
        }
        let data = &b[2..];
        if b[0] & 3 != 2 {
            self.label = (self.label + 1) & 15;
            if self.state == Capabilities {
                return self.next_sink();
            }
            self.state = Idle;
            self.codec = None;
            return Err(Error::Rejected);
        }
        let next = match self.state {
            Discover => {
                if data.len() % 2 != 0 {
                    return Err(Error::Malformed);
                }
                self.sinks = 0;
                for ep in data.chunks_exact(2) {
                    let id = ep[0] >> 2;
                    if (1..=62).contains(&id) && ep[0] & 2 == 0 && ep[1] & 0xf8 == 8 {
                        self.sinks |= 1 << id;
                    }
                }
                None
            }
            Capabilities => match Codec::parse(data) {
                Ok(c) => {
                    self.codec = Some(c);
                    Some(Configure)
                }
                Err(Error::Unsupported) => None,
                Err(e) => return Err(e),
            },
            _ if !data.is_empty() => return Err(Error::Malformed),
            Configure => Some(Open),
            Open => Some(NeedMedia),
            Start => Some(Streaming),
            Suspend => Some(Suspended),
            Close => {
                self.codec = None;
                Some(Idle)
            }
            _ => return Err(Error::WrongState),
        };
        self.label = (self.label + 1) & 15;
        if let Some(s) = next {
            self.state = s;
            Ok(())
        } else {
            self.next_sink()
        }
    }
    /// Pack complete, already encoded SBC frames in one dynamic PT 96 RTP packet.
    pub fn media(&mut self, frames: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        if self.state != Streaming {
            return Err(Error::WrongState);
        }
        let c = self.codec.unwrap();
        let n = frames.len() / c.frame_len();
        if !(1..=15).contains(&n) || frames.len() != n * c.frame_len() {
            return Err(Error::Malformed);
        }
        let size = 13 + frames.len();
        if size > self.mtu || size > out.len() {
            return Err(Error::Mtu);
        }
        let header = if c.hz == 44100 { 0xb9 } else { 0xf9 };
        for f in frames.chunks_exact(c.frame_len()) {
            if f[..3] != [0x9c, header, c.bitpool] || crc(f) != f[3] {
                return Err(Error::Malformed);
            }
        }
        out[..2].copy_from_slice(&[0x80, 96]);
        out[2..4].copy_from_slice(&self.seq.to_be_bytes());
        out[4..8].copy_from_slice(&self.timestamp.to_be_bytes());
        out[8..12].copy_from_slice(&self.ssrc.to_be_bytes());
        out[12] = n as u8;
        out[13..size].copy_from_slice(frames);
        self.seq = self.seq.wrapping_add(1);
        self.timestamp = self.timestamp.wrapping_add(128 * n as u32);
        Ok(size)
    }
}

// Stereo without joint bits: two header bytes and 16 four-bit scale factors.
pub(crate) fn crc(f: &[u8]) -> u8 {
    let mut v = 0x0fu8;
    for &b in f[1..3].iter().chain(&f[4..12]) {
        v ^= b;
        for _ in 0..8 {
            v = (v << 1) ^ if v & 0x80 != 0 { 0x1d } else { 0 };
        }
    }
    v
}
