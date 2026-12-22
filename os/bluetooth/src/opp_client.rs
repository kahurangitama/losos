//! OBEX Object Push client: finds the peer's push channel over SDP, opens RFCOMM and puts one file.
//! Transport-independent like `opp`: feed L2CAP SDUs to `input`, drain frames with `pop`.
//! Plain (non-credit) RFCOMM flow control only.
use crate::opp::{fcs, CLIENT_CID, PSM_RFCOMM, PSM_SDP};

const SLOTS: usize = 8;
/// Two 480-byte controller buffers with the 4-byte L2CAP header; the peer may agree on less.
const FRAME_LEN: usize = 956;
const MTU: u16 = FRAME_LEN as u16;
const OBEX_MAX: usize = 16 * 1024;
const CHUNK: usize = FRAME_LEN - 5;
/// Name and size must fit the first packet of a peer with the smallest OBEX packet, 255 bytes.
pub const NAME_MAX: usize = 112;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Progress {
    /// Percent of the file handed to the link.
    Working(u8),
    Done,
    /// Where it stopped: 1 L2CAP, 2 SDP, 3 RFCOMM, 4 OBEX connect, 5 peer refused the file, 6 other.
    Failed(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Idle,
    SdpOpen,
    SdpQuery,
    RfOpen,
    Sabm0,
    Pn,
    SabmData,
    Msc,
    ObexConnect,
    Put,
    Finished,
    Failed(u8),
}

#[derive(Clone, Copy, Default)]
struct Chan {
    local: u16,
    remote: u16,
    cfg_in: bool,
    cfg_out: bool,
    mtu: u16,
}

pub struct Client {
    out: [([u8; FRAME_LEN], u16, u16); SLOTS],
    head: usize,
    count: usize,
    stage: Stage,
    id: u8,
    sdp: Chan,
    rf: Chan,
    dlci: u8,
    frame_max: usize,
    obex_max: usize,
    name: [u8; NAME_MAX],
    name_len: usize,
    size: usize,
    off: usize,
    /// End of the body of the current Put packet.
    end: usize,
    pkt: [u8; 32],
    used: usize,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    pub const fn new() -> Self {
        Self {
            out: [([0; FRAME_LEN], 0, 0); SLOTS],
            head: 0,
            count: 0,
            stage: Stage::Idle,
            id: 0,
            sdp: Chan { local: CLIENT_CID, remote: 0, cfg_in: false, cfg_out: false, mtu: 672 },
            rf: Chan { local: CLIENT_CID + 1, remote: 0, cfg_in: false, cfg_out: false, mtu: 672 },
            dlci: 2,
            frame_max: CHUNK,
            obex_max: 255,
            name: [0; NAME_MAX],
            name_len: 0,
            size: 0,
            off: 0,
            end: 0,
            pkt: [0; 32],
            used: 0,
        }
    }

    pub fn progress(&self) -> Progress {
        match self.stage {
            Stage::Finished => Progress::Done,
            Stage::Failed(c) => Progress::Failed(c),
            _ if self.size == 0 => Progress::Working(0),
            _ => Progress::Working((self.off / (self.size / 100).max(1)).min(100) as u8),
        }
    }

    /// Forget a finished transfer.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// The link never came up.
    pub fn begin_failed(&mut self) {
        self.stage = Stage::Failed(1);
    }

    /// The peer is known to take no files.
    pub fn begin_unsupported(&mut self) {
        self.stage = Stage::Failed(2);
    }

    /// Something was started since the last `reset`.
    pub fn started(&self) -> bool {
        self.stage != Stage::Idle
    }

    /// The link went away.
    pub fn abort(&mut self) {
        if self.active() {
            self.fail(14);
        }
    }

    pub fn active(&self) -> bool {
        !matches!(self.stage, Stage::Idle | Stage::Finished | Stage::Failed(_))
    }

    /// Send `size` bytes called `name` (UTF-8). Call once the ACL link is up.
    pub fn begin(&mut self, name: &[u8], size: usize) {
        *self = Self::new();
        let n = name.len().min(NAME_MAX);
        self.name[..n].copy_from_slice(&name[..n]);
        self.name_len = n;
        self.size = size;
        self.stage = Stage::SdpOpen;
        self.connect(PSM_SDP, self.sdp.local);
    }

    pub fn pop(&mut self, buf: &mut [u8]) -> Option<(u16, usize)> {
        if self.count == 0 {
            return None;
        }
        let (bytes, len, cid) = &self.out[self.head];
        let n = *len as usize;
        if buf.len() < n {
            return None;
        }
        buf[..n].copy_from_slice(&bytes[..n]);
        let cid = *cid;
        self.head = (self.head + 1) % SLOTS;
        self.count -= 1;
        Some((cid, n))
    }

    fn push(&mut self, cid: u16, parts: &[&[u8]]) {
        if self.count == SLOTS {
            return self.fail(6);
        }
        let at = (self.head + self.count) % SLOTS;
        let mut n = 0;
        for p in parts {
            if n + p.len() > FRAME_LEN {
                return self.fail(6);
            }
            self.out[at].0[n..n + p.len()].copy_from_slice(p);
            n += p.len();
        }
        self.out[at].1 = n as u16;
        self.out[at].2 = cid;
        self.count += 1;
    }

    fn fail(&mut self, code: u8) {
        if !matches!(self.stage, Stage::Failed(_) | Stage::Finished) {
            self.stage = Stage::Failed(code);
        }
    }

    fn signal(&mut self, code: u8, d: &[u8]) {
        self.id = self.id.wrapping_add(1).max(1);
        let id = self.id;
        let mut b = [0u8; 12];
        b[..d.len()].copy_from_slice(d);
        self.push(1, &[&[code, id, d.len() as u8, 0], &b[..d.len()]]);
    }

    fn connect(&mut self, psm: u16, scid: u16) {
        let mut d = [0u8; 4];
        d[..2].copy_from_slice(&psm.to_le_bytes());
        d[2..].copy_from_slice(&scid.to_le_bytes());
        self.signal(2, &d);
    }

    fn chan(&mut self, local: u16) -> Option<&mut Chan> {
        match local {
            l if l == self.sdp.local => Some(&mut self.sdp),
            l if l == self.rf.local => Some(&mut self.rf),
            _ => None,
        }
    }

    fn disconnect(&mut self, local: u16) {
        let Some(c) = self.chan(local).map(|c| *c) else { return };
        let mut d = [0u8; 4];
        d[..2].copy_from_slice(&c.remote.to_le_bytes());
        d[2..].copy_from_slice(&c.local.to_le_bytes());
        self.signal(6, &d);
    }

    pub fn input(&mut self, cid: u16, sdu: &[u8]) {
        if !self.active() {
            return;
        }
        if cid == 1 {
            return self.on_signal(sdu);
        }
        if cid == self.sdp.local && self.stage == Stage::SdpQuery {
            self.on_sdp(sdu);
        } else if cid == self.rf.local {
            self.on_rfcomm(sdu);
        }
    }

    fn on_signal(&mut self, mut b: &[u8]) {
        while b.len() >= 4 {
            let (code, id) = (b[0], b[1]);
            let len = u16::from_le_bytes([b[2], b[3]]) as usize;
            let Some(d) = b.get(4..4 + len) else { return };
            b = &b[4 + len..];
            match (code, d.len()) {
                (0x03, 8) => {
                    // Connection Response: dcid, scid, result, status
                    let (dcid, scid, result) = (u16::from_le_bytes([d[0], d[1]]), u16::from_le_bytes([d[2], d[3]]), u16::from_le_bytes([d[4], d[5]]));
                    match (self.chan(scid), result) {
                        (Some(c), 0) => {
                            c.remote = dcid;
                            let mut o = [0u8; 8];
                            o[..2].copy_from_slice(&dcid.to_le_bytes());
                            o[4..8].copy_from_slice(&[1, 2, MTU as u8, (MTU >> 8) as u8]);
                            self.signal(4, &o);
                        }
                        (Some(_), 1) => {}
                        (Some(_), _) => self.fail(11),
                        _ => {}
                    }
                }
                (0x04, n) if n >= 4 => {
                    let local = u16::from_le_bytes([d[0], d[1]]);
                    let Some(c) = self.chan(local) else { continue };
                    let remote = c.remote;
                    c.cfg_in = true;
                    for o in d[4..].chunks(4) {
                        if o.len() == 4 && o[0] == 1 && o[1] == 2 {
                            c.mtu = u16::from_le_bytes([o[2], o[3]]).max(48);
                        }
                    }
                    let mut r = [0u8; 6];
                    r[..2].copy_from_slice(&remote.to_le_bytes());
                    let hdr = [5, id, (6 + d.len() - 4) as u8, 0];
                    self.push(1, &[&hdr, &r, &d[4..]]);
                    self.maybe_open(local);
                }
                (0x05, n) if n >= 6 => {
                    let local = u16::from_le_bytes([d[0], d[1]]);
                    let ok = u16::from_le_bytes([d[4], d[5]]) == 0;
                    let Some(c) = self.chan(local) else { continue };
                    c.cfg_out = ok;
                    if ok {
                        self.maybe_open(local);
                    } else {
                        self.fail(12);
                    }
                }
                (0x06, 4) => {
                    self.push(1, &[&[7, id, 4, 0], &d[..4]]);
                    if self.stage != Stage::Finished {
                        self.fail(13);
                    }
                }
                _ => {}
            }
        }
    }

    fn maybe_open(&mut self, local: u16) {
        let Some(c) = self.chan(local).map(|c| *c) else { return };
        if !(c.cfg_in && c.cfg_out) {
            return;
        }
        if local == self.sdp.local && self.stage == Stage::SdpOpen {
            self.stage = Stage::SdpQuery;
            // ServiceSearchAttributeRequest: UUID 0x1105, protocol descriptor list.
            let r = [6, 0, 1, 0, 13, 0x35, 3, 0x19, 0x11, 5, 1, 0, 0x35, 3, 9, 0, 4, 0];
            self.push(c.remote, &[&r]);
        } else if local == self.rf.local && self.stage == Stage::RfOpen {
            self.stage = Stage::Sabm0;
            self.frame(0x03, 0x3f, &[], true);
        }
    }

    fn on_sdp(&mut self, p: &[u8]) {
        if p.len() < 9 || p[0] != 7 {
            return self.fail(2);
        }
        // The channel follows the RFCOMM UUID in the protocol descriptor list: 19 00 03 08 NN.
        let Some(i) = p.windows(4).position(|w| w == [0x19, 0, 3, 8]) else { return self.fail(2) };
        let Some(&ch) = p.get(i + 4) else { return self.fail(2) };
        if ch == 0 || ch > 30 {
            return self.fail(2);
        }
        self.dlci = ch << 1;
        self.disconnect(self.sdp.local);
        self.stage = Stage::RfOpen;
        self.connect(PSM_RFCOMM, self.rf.local);
    }

    /// One RFCOMM frame, from the initiator side: commands carry C/R = 1.
    fn frame(&mut self, addr: u8, ctrl: u8, data: &[u8], len_fcs: bool) {
        // Lengths above 127 take two bytes, the first without the EA bit.
        let n = data.len();
        let head = if n > 127 { [addr, ctrl, (n << 1) as u8 & 0xfe, (n >> 7) as u8] } else { [addr, ctrl, (n << 1) as u8 | 1, 0] };
        let hl = if n > 127 { 4 } else { 3 };
        let c = if len_fcs { fcs(&head[..hl]) } else { fcs(&head[..2]) };
        let remote = self.rf.remote;
        self.push(remote, &[&head[..hl], data, &[c]]);
    }

    fn on_rfcomm(&mut self, f: &[u8]) {
        if f.len() < 4 {
            return;
        }
        let ctrl = f[1] & !0x10;
        let (len, hl) = if f[2] & 1 == 1 { ((f[2] >> 1) as usize, 3) } else { (((f[2] >> 1) as usize) | (f[3] as usize) << 7, 4) };
        if f.len() < hl + len + 1 {
            return;
        }
        let dlci = f[0] >> 2;
        let data = &f[hl..hl + len];
        match ctrl {
            0x63 if dlci == 0 && self.stage == Stage::Sabm0 => {
                self.stage = Stage::Pn;
                let fm = (CHUNK as u16).to_le_bytes();
                let pn = [0x83, 0x11, self.dlci, 0, 0, 0, fm[0], fm[1], 0, 0];
                self.frame(0x03, 0xef, &pn, false);
            }
            0x63 if dlci == self.dlci && self.stage == Stage::SabmData => {
                // Data only after the peer answered our modem status.
                self.stage = Stage::Msc;
                let m = [0xe3, 5, self.dlci << 2 | 3, 0x8d];
                self.frame(0x03, 0xef, &m, false);
            }
            0x0f => self.fail(3),
            0xef if dlci == 0 && data.len() >= 2 => {
                let command = data[0] & 2 != 0;
                match (data[0] >> 2, command) {
                    (0x20, false) if self.stage == Stage::Pn && data.len() >= 10 => {
                        let theirs = u16::from_le_bytes([data[6], data[7]]) as usize;
                        self.frame_max = theirs.min(self.rf.mtu as usize - 5).clamp(8, CHUNK);
                        self.stage = Stage::SabmData;
                        let addr = self.dlci << 2 | 3;
                        self.frame(addr, 0x3f, &[], true);
                    }
                    (0x38, false) if self.stage == Stage::Msc => {
                        self.stage = Stage::ObexConnect;
                        self.obex(&[0x80, 0, 7, 0x10, 0, (OBEX_MAX >> 8) as u8, OBEX_MAX as u8]);
                    }
                    (0x38, true) if data.len() >= 4 => {
                        let mut m = [0u8; 10];
                        let n = (data.len() - 2).min(8);
                        m[0] = 0xe1;
                        m[1] = (n << 1) as u8 | 1;
                        m[2..2 + n].copy_from_slice(&data[2..2 + n]);
                        self.frame(0x03, 0xef, &m[..2 + n], false);
                    }
                    _ => {}
                }
            }
            0xef if dlci == self.dlci => self.on_obex(data),
            _ => {}
        }
    }

    fn on_obex(&mut self, mut d: &[u8]) {
        while !d.is_empty() {
            let want = if self.used >= 3 { u16::from_be_bytes([self.pkt[1], self.pkt[2]]) as usize } else { 3 };
            if want > self.pkt.len() || want < 3 {
                return self.fail(6);
            }
            let n = (want - self.used).min(d.len());
            self.pkt[self.used..self.used + n].copy_from_slice(&d[..n]);
            self.used += n;
            d = &d[n..];
            if self.used >= 3 && self.used == u16::from_be_bytes([self.pkt[1], self.pkt[2]]) as usize {
                let pkt = self.pkt;
                let len = self.used;
                self.used = 0;
                self.response(&pkt[..len]);
            }
        }
    }

    fn response(&mut self, p: &[u8]) {
        match self.stage {
            Stage::ObexConnect => {
                if p[0] != 0xa0 {
                    return self.fail(4);
                }
                if p.len() >= 7 {
                    self.obex_max = (u16::from_be_bytes([p[5], p[6]]) as usize).clamp(255, OBEX_MAX);
                }
                self.stage = Stage::Put;
                self.put();
            }
            Stage::Put => match p[0] {
                0x90 => {
                    if self.off < self.end {
                        return self.fail(6);
                    }
                    self.put();
                }
                0xa0 => {
                    self.off = self.size;
                    self.stage = Stage::Finished;
                    self.obex(&[0x81, 0, 3]);
                    let (dlci, rf) = (self.dlci, self.rf.local);
                    self.frame(dlci << 2 | 3, 0x53, &[], true);
                    self.frame(0x03, 0x53, &[], true);
                    self.disconnect(rf);
                }
                _ => self.fail(5),
            },
            _ => {}
        }
    }

    /// The next Put packet: the file name and size first, then the body, the last piece as End-of-Body.
    /// Only the headers are queued here; `fill` streams the body.
    fn put(&mut self) {
        let mut p = [0u8; 256];
        let mut n = 3;
        if self.off == 0 {
            let name = &self.name[..self.name_len];
            let s = core::str::from_utf8(name).unwrap_or("file");
            let start = n;
            n += 3;
            for u in s.encode_utf16().chain(Some(0)) {
                p[n..n + 2].copy_from_slice(&u.to_be_bytes());
                n += 2;
            }
            p[start] = 1;
            p[start + 1..start + 3].copy_from_slice(&((n - start) as u16).to_be_bytes());
            p[n] = 0xc3;
            p[n + 1..n + 5].copy_from_slice(&(self.size as u32).to_be_bytes());
            n += 5;
        }
        let take = (self.size - self.off).min(self.obex_max - n - 3);
        let last = self.off + take == self.size;
        p[n] = if last { 0x49 } else { 0x48 };
        p[n + 1..n + 3].copy_from_slice(&((take + 3) as u16).to_be_bytes());
        n += 3;
        p[0] = if last { 0x82 } else { 0x02 };
        p[1..3].copy_from_slice(&((n + take) as u16).to_be_bytes());
        self.end = self.off + take;
        self.obex(&p[..n]);
    }

    /// File bytes queued so far. Their place in the ring is free again.
    pub fn sent(&self) -> usize {
        self.off
    }

    /// Queue more of the current packet's body. Call before `pop`. Byte `o` of the file is at `ring[o % ring.len()]`,
    /// and the first `loaded` bytes of the file have been read; the rest waits.
    pub fn fill(&mut self, ring: &[u8], loaded: usize) {
        // Two slots stay free for answers to the peer.
        while self.stage == Stage::Put && self.off < self.end && self.count < SLOTS - 2 {
            let at = self.off % ring.len();
            let n = (self.end - self.off).min(self.frame_max).min(loaded.saturating_sub(self.off)).min(ring.len() - at);
            if n == 0 {
                return;
            }
            self.frame(self.dlci << 2 | 3, 0xef, &ring[at..at + n], false);
            self.off += n;
        }
    }

    /// An OBEX packet in as many RFCOMM frames as the peer's frame size needs.
    fn obex(&mut self, packet: &[u8]) {
        let addr = self.dlci << 2 | 3;
        for part in packet.chunks(self.frame_max) {
            self.frame(addr, 0xef, part, false);
        }
    }
}
