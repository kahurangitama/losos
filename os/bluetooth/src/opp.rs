//! OBEX Object Push server over L2CAP, SDP and RFCOMM. Transport-independent:
//! feed complete L2CAP SDUs to `Opp::input`, drain frames from `Opp::pop`.
use core::cmp::min;

pub const PSM_SDP: u16 = 1;
pub const PSM_RFCOMM: u16 = 3;
const MTU: u16 = 335; // with the L2CAP header one DH5 radio packet
const FRAME: usize = 330; // RFCOMM payload we accept and send
const SERVER_CHANNEL: u8 = 1;
const OUT_SLOTS: usize = 8;
const OUT_LEN: usize = 272;
const OBEX_MAX: usize = 4096;
/// First L2CAP channel id of the sending side; the receiving side stays below it.
pub const CLIENT_CID: u16 = 0x90;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Offer {
    Accept,
    Refuse,
    /// Hold the reply until `Opp::answer`.
    Ask,
}

pub trait Sink {
    /// A file starts.
    fn begin(&mut self, name: &[u8], len: Option<u32>) -> Offer;
    /// Return false when the data cannot be kept.
    fn data(&mut self, bytes: &[u8]) -> bool;
    /// Whether more data can come now. After false the peer waits for `Opp::resume`.
    fn ready(&self) -> bool {
        true
    }
    /// The file ended; `ok` is false when it was cut short.
    fn end(&mut self, ok: bool);
}

#[derive(Clone, Copy)]
struct Chan {
    local: u16,
    remote: u16,
    psm: u16,
}

pub struct Opp {
    /// The peer is headphones: list the remote control service, `avrcp` answers on its channel.
    pub remote: bool,
    chans: [Option<Chan>; 4],
    out: [([u8; OUT_LEN], u16, u16); OUT_SLOTS], // bytes, length, cid
    head: usize,
    count: usize,
    next_cid: u16,
    // RFCOMM
    mux_open: bool,
    dlci: Option<u8>,
    frame_max: usize,
    pending: Option<([u8; 8], usize)>,
    // OBEX
    pkt: [u8; OBEX_MAX],
    used: usize,
    receiving: bool,
    refused: bool,
    owed: bool,
    held: Option<usize>, // length of the packet in `pkt` that waits for the user
    // reassembly of a fragmented L2CAP SDU is done by the caller
}

fn crc(bytes: &[u8]) -> u8 {
    let mut c = 0xffu8;
    for &b in bytes {
        c ^= b;
        for _ in 0..8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xe0 } else { c >> 1 };
        }
    }
    c
}

pub fn fcs(bytes: &[u8]) -> u8 {
    0xff - crc(bytes)
}

impl Default for Opp {
    fn default() -> Self {
        Self::new()
    }
}

impl Opp {
    pub const fn new() -> Self {
        Self {
            remote: false,
            chans: [None; 4],
            out: [([0; OUT_LEN], 0, 0); OUT_SLOTS],
            head: 0,
            count: 0,
            next_cid: 0x40,
            mux_open: false,
            dlci: None,
            frame_max: FRAME,
            pending: None,
            pkt: [0; OBEX_MAX],
            used: 0,
            receiving: false,
            refused: false,
            owed: false,
            held: None,
        }
    }

    /// Forget everything: the ACL link closed.
    pub fn reset(&mut self, sink: &mut dyn Sink) {
        if self.receiving {
            sink.end(false);
        }
        *self = Self::new();
    }

    /// Next L2CAP frame to send as `(cid, payload)`.
    pub fn pop(&mut self, buf: &mut [u8]) -> Option<(u16, usize)> {
        self.flush_pending();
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
        self.head = (self.head + 1) % OUT_SLOTS;
        self.count -= 1;
        Some((cid, n))
    }

    fn push(&mut self, cid: u16, parts: &[&[u8]]) {
        if self.count == OUT_SLOTS {
            return;
        }
        let at = (self.head + self.count) % OUT_SLOTS;
        let mut n = 0;
        for p in parts {
            if n + p.len() > OUT_LEN {
                return;
            }
            self.out[at].0[n..n + p.len()].copy_from_slice(p);
            n += p.len();
        }
        self.out[at].1 = n as u16;
        self.out[at].2 = cid;
        self.count += 1;
    }

    fn remote_of(&self, psm: u16) -> Option<(u16, u16)> {
        self.chans.iter().flatten().find(|c| c.psm == psm).map(|c| (c.local, c.remote))
    }

    pub fn input(&mut self, cid: u16, sdu: &[u8], sink: &mut dyn Sink) {
        if cid == 1 {
            return self.signal(sdu, sink);
        }
        let Some(ch) = self.chans.iter().flatten().find(|c| c.local == cid).copied() else { return };
        match ch.psm {
            PSM_SDP => self.sdp(ch.remote, sdu),
            PSM_RFCOMM => self.rfcomm(ch.remote, sdu, sink),
            _ => {}
        }
    }

    fn signal(&mut self, mut b: &[u8], sink: &mut dyn Sink) {
        while b.len() >= 4 {
            let (code, id) = (b[0], b[1]);
            let len = u16::from_le_bytes([b[2], b[3]]) as usize;
            if b.len() < 4 + len {
                return;
            }
            let d = &b[4..4 + len];
            b = &b[4 + len..];
            match (code, d.len()) {
                (0x02, 4) => {
                    let psm = u16::from_le_bytes([d[0], d[1]]);
                    if self.remote && psm == crate::avrcp::PSM {
                        continue;
                    }
                    let scid = [d[2], d[3]];
                    // A new connection on a PSM replaces the older one: the peer may have dropped it silently.
                    for c in self.chans.iter_mut() {
                        if c.is_some_and(|c| c.psm == psm) {
                            *c = None;
                        }
                    }
                    if psm == PSM_RFCOMM {
                        self.close_rfcomm(sink);
                    }
                    let free = self.chans.iter().position(Option::is_none);
                    let known = matches!(psm, PSM_SDP | PSM_RFCOMM);
                    let (dcid, result) = match (known, free) {
                        (true, Some(slot)) if u16::from_le_bytes(scid) >= 0x40 => {
                            // A new connection replaces an older one on the same PSM.
                            let local = self.next_cid;
                            self.next_cid = if self.next_cid >= 0x7f { 0x40 } else { self.next_cid + 1 };
                            self.chans[slot] = Some(Chan { local, remote: u16::from_le_bytes(scid), psm });
                            (local, 0u16)
                        }
                        (true, None) => (0, 4),
                        (true, _) => (0, 6),
                        _ => (0, 2),
                    };
                    let mut r = [0u8; 8];
                    r[..2].copy_from_slice(&dcid.to_le_bytes());
                    r[2..4].copy_from_slice(&scid);
                    r[4..6].copy_from_slice(&result.to_le_bytes());
                    self.push(1, &[&[3, id, 8, 0], &r]);
                    if result == 0 {
                        let mut c = [0u8; 8];
                        c[..2].copy_from_slice(&scid);
                        c[4..8].copy_from_slice(&[1, 2, MTU as u8, (MTU >> 8) as u8]);
                        self.push(1, &[&[4, id.wrapping_add(0x80) | 1, 8, 0], &c]);
                    }
                }
                (0x04, n) if n >= 4 => {
                    let local = u16::from_le_bytes([d[0], d[1]]);
                    if local >= CLIENT_CID {
                        continue;
                    }
                    let Some(ch) = self.chans.iter().flatten().find(|c| c.local == local).copied() else {
                        let reject = [2, 0, local as u8, (local >> 8) as u8, 0, 0];
                        self.push(1, &[&[1, id, 6, 0], &reject]);
                        continue;
                    };
                    let mut r = [0u8; 6];
                    r[..2].copy_from_slice(&ch.remote.to_le_bytes());
                    self.push(1, &[&[5, id, (6 + d.len() - 4) as u8, 0], &r, &d[4..]]);
                }
                (0x06, 4) if u16::from_le_bytes([d[0], d[1]]) >= CLIENT_CID => {}
                (0x06, 4) => {
                    let local = u16::from_le_bytes([d[0], d[1]]);
                    if let Some(slot) = self.chans.iter_mut().find(|c| c.is_some_and(|c| c.local == local)) {
                        let ch = slot.take().unwrap();
                        self.push(1, &[&[7, id, 4, 0], &d[..4]]);
                        if ch.psm == PSM_RFCOMM {
                            self.close_rfcomm(sink);
                        }
                    }
                }
                (0x0a, 2) => {
                    let t = [d[0], d[1], 1, 0];
                    self.push(1, &[&[0x0b, id, 4, 0], &t]);
                }
                (0x05 | 0x03 | 0x07 | 0x01 | 0x0b, _) => {}
                _ => {
                    let reject = [0, 0];
                    self.push(1, &[&[1, id, 2, 0], &reject]);
                }
            }
        }
    }

    fn close_rfcomm(&mut self, sink: &mut dyn Sink) {
        if self.receiving {
            sink.end(false);
        }
        self.receiving = false;
        self.refused = false;
        self.mux_open = false;
        self.dlci = None;
        self.used = 0;
        self.pending = None;
        self.held = None;
        self.owed = false;
    }

    // ---------------------------------------------------------------- SDP

    fn sdp(&mut self, remote: u16, p: &[u8]) {
        if p.len() < 5 {
            return;
        }
        let (pdu, tid) = (p[0], [p[1], p[2]]);
        let body = &p[5..];
        let error = |s: &mut Self| {
            let r = [1, tid[0], tid[1], 0, 2, 0, 3];
            s.push(remote, &[&r]);
        };
        match pdu {
            2 => {
                let Some((pattern, _)) = des(body) else { return error(self) };
                let mut r = [3, tid[0], tid[1], 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
                let mut n = 9;
                for (i, _) in self.services().iter().enumerate().filter(|(_, s)| s.matches(pattern)) {
                    r[n..n + 4].copy_from_slice(&(HANDLE + i as u32).to_be_bytes());
                    n += 4;
                    r[4] += 4;
                    r[6] += 1;
                    r[8] += 1;
                }
                self.push(remote, &[&r[..n + 1]]);
            }
            4 => {
                if body.len() < 6 {
                    return error(self);
                }
                let handle = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                let Some(service) = self.services().get(handle.wrapping_sub(HANDLE) as usize) else {
                    let r = [1, tid[0], tid[1], 0, 2, 0, 2];
                    return self.push(remote, &[&r]);
                };
                let Some((attrs, _)) = des(&body[6..]) else { return error(self) };
                self.sdp_reply(remote, 5, tid, attrs, |s| core::ptr::eq(s, service));
            }
            6 => {
                let Some((pattern, rest)) = des(body) else { return error(self) };
                if rest.len() < 2 {
                    return error(self);
                }
                let Some((attrs, _)) = des(&rest[2..]) else { return error(self) };
                self.sdp_reply(remote, 7, tid, attrs, |s| s.matches(pattern));
            }
            _ => error(self),
        }
    }

    /// The records this peer may see, by handle from `HANDLE` on.
    fn services(&self) -> &'static [Service] {
        &SERVICES[..1 + self.remote as usize]
    }

    /// PDU 5 carries the wanted attributes of one record, PDU 7 a list of such records.
    fn sdp_reply(&mut self, remote: u16, pdu: u8, tid: [u8; 2], attrs: &[u8], pick: impl Fn(&Service) -> bool) {
        let mut out = [0u8; OUT_LEN];
        let start = if pdu == 7 { 9 } else { 7 };
        let mut n = start;
        for s in self.services().iter().filter(|s| pick(s)) {
            let list = n;
            n += 2;
            // Each attribute: 09 id_hi id_lo <value element>
            for a in s.attrs.iter().filter(|a| wanted(attrs, u16::from_be_bytes([a[1], a[2]]))) {
                out[n..n + a.len()].copy_from_slice(a);
                n += a.len();
            }
            out[list] = 0x35;
            out[list + 1] = (n - list - 2) as u8;
        }
        if pdu == 7 {
            out[7] = 0x35;
            out[8] = (n - start) as u8;
        }
        out[0] = pdu;
        out[1..3].copy_from_slice(&tid);
        out[5..7].copy_from_slice(&((n - 7) as u16).to_be_bytes());
        n += 1; // no continuation
        out[3..5].copy_from_slice(&((n - 5) as u16).to_be_bytes());
        self.push(remote, &[&out[..n]]);
    }

    // ------------------------------------------------------------- RFCOMM

    fn send_frame(&mut self, remote: u16, addr: u8, ctrl: u8, data: &[u8], fcs_over_len: bool) {
        let head = [addr, ctrl, (data.len() << 1) as u8 | 1];
        let c = if fcs_over_len { fcs(&head) } else { fcs(&head[..2]) };
        self.push(remote, &[&head, data, &[c]]);
    }

    fn mux_reply(&mut self, remote: u16, kind: u8, data: &[u8]) {
        let mut m = [0u8; 12];
        m[0] = kind;
        m[1] = (data.len() << 1) as u8 | 1;
        m[2..2 + data.len()].copy_from_slice(data);
        self.send_frame(remote, 0x01, 0xef, &m[..2 + data.len()], false);
    }

    fn flush_pending(&mut self) {
        if let (Some((buf, len)), Some((_, remote))) = (self.pending, self.remote_of(PSM_RFCOMM)) {
            if self.dlci.is_some() {
                self.pending = None;
                self.obex_out(remote, &buf[..len]);
            }
        }
    }

    fn obex_out(&mut self, remote: u16, packet: &[u8]) {
        let Some(dlci) = self.dlci else { return };
        self.send_frame(remote, dlci << 2 | 1, 0xef, packet, false);
    }

    fn rfcomm(&mut self, remote: u16, f: &[u8], sink: &mut dyn Sink) {
        if f.len() < 4 {
            return;
        }
        let (addr, ctrl) = (f[0], f[1] & !0x10);
        let (len, hl) = if f[2] & 1 == 1 { ((f[2] >> 1) as usize, 3) } else { (((f[2] >> 1) as usize) | (f[3] as usize) << 7, 4) };
        if f.len() < hl + len + 1 {
            return;
        }
        let ok = if ctrl == 0xef { fcs(&f[..2]) == f[hl + len] } else { fcs(&f[..hl]) == f[hl + len] };
        if !ok {
            return;
        }
        let dlci = addr >> 2;
        let data = &f[hl..hl + len];
        let cr = addr & 2;
        match ctrl {
            0x2f => {
                // SABM
                if dlci == 0 {
                    self.mux_open = true;
                } else if self.mux_open && dlci >> 1 == SERVER_CHANNEL {
                    self.dlci = Some(dlci);
                } else {
                    return self.send_frame(remote, addr, 0x1f, &[], true);
                }
                self.send_frame(remote, addr | 2 | cr, 0x73, &[], true);
                if dlci != 0 {
                    // Raise our modem signals and grant credits.
                    let m = [dlci << 2 | 3, 0x8d];
                    let mut buf = [0u8; 4];
                    buf[0] = 0xe3;
                    buf[1] = 5;
                    buf[2..4].copy_from_slice(&m);
                    self.send_frame(remote, 0x01, 0xef, &buf, false);
                }
            }
            0x43 => {
                // DISC
                self.send_frame(remote, addr | 2 | cr, 0x73, &[], true);
                if dlci == 0 {
                    self.close_rfcomm(sink);
                } else if self.dlci == Some(dlci) {
                    self.dlci = None;
                    if self.receiving {
                        sink.end(false);
                    }
                    self.receiving = false;
                    self.used = 0;
                }
            }
            0xef if dlci == 0 && data.len() >= 2 => self.mux(remote, data),
            0xef if self.dlci == Some(dlci) => {
                if data.is_empty() {
                    return self.flush_pending();
                }
                self.obex_in(remote, data, sink);
            }
            _ => {}
        }
    }

    fn mux(&mut self, remote: u16, d: &[u8]) {
        let kind = d[0] >> 2;
        let command = d[0] & 2 != 0;
        let n = (d[1] >> 1) as usize;
        let Some(body) = d.get(2..2 + n) else { return };
        match (kind, command) {
            (0x08, true) => self.mux_reply(remote, d[0] & !2, body), // TEST
            (0x20, true) if body.len() == 8 => {
                // DLC parameter negotiation
                let mut r = [0u8; 8];
                r.copy_from_slice(body);
                // Credit-based flow control is declined: macOS then grants no credits and drops our replies.
                r[1] &= 0xf;
                r[7] = 0;
                let theirs = u16::from_le_bytes([body[4], body[5]]) as usize;
                self.frame_max = min(theirs, FRAME);
                r[4..6].copy_from_slice(&(self.frame_max as u16).to_le_bytes());
                let mut m = [0u8; 10];
                m[0] = 0x80 | 1;
                m[1] = (8 << 1) | 1;
                m[2..].copy_from_slice(&r);
                self.send_frame(remote, 0x01, 0xef, &m, false);
            }
            (0x38, true) if (2..=8).contains(&body.len()) => {
                let mut m = [0u8; 10];
                m[0] = 0xe1;
                m[1] = (body.len() << 1) as u8 | 1;
                m[2..2 + body.len()].copy_from_slice(body);
                self.send_frame(remote, 0x01, 0xef, &m[..2 + body.len()], false);
            }
            (0x28 | 0x18, true) => self.mux_reply(remote, d[0] & !2, &[]), // FCON/FCOFF
            (0x14, true) if body.len() == 2 => self.mux_reply(remote, d[0] & !2, body),
            (0x24, true) => {
                // RPN request: echo the settings we were given, or the defaults.
                let mut r = [0u8; 8];
                r[0] = body[0];
                r[1..8].copy_from_slice(&[3, 0, 0, 0x01, 0, 0, 0]);
                let echo = if body.len() == 8 { body } else { &r[..] };
                let mut m = [0u8; 10];
                m[0] = 0x24 << 2 | 1;
                m[1] = (echo.len() << 1) as u8 | 1;
                m[2..2 + echo.len()].copy_from_slice(echo);
                self.send_frame(remote, 0x01, 0xef, &m[..2 + echo.len()], false);
            }
            (_, true) => {
                let m = [0x04 << 2 | 3, 1 << 1 | 1, d[0]];
                self.mux_reply(remote, m[0], &m[1..]);
            }
            _ => {}
        }
    }

    // --------------------------------------------------------------- OBEX

    fn obex_in(&mut self, remote: u16, mut d: &[u8], sink: &mut dyn Sink) {
        if !d.is_empty() {
            self.held = None; // the peer did not wait for the answer
        }
        while !d.is_empty() {
            let want = if self.used >= 3 { u16::from_be_bytes([self.pkt[1], self.pkt[2]]) as usize } else { 3 };
            if want > OBEX_MAX || want < 3 {
                self.used = 0;
                return self.reply(remote, 0xc0);
            }
            let n = min(want - self.used, d.len());
            self.pkt[self.used..self.used + n].copy_from_slice(&d[..n]);
            self.used += n;
            d = &d[n..];
            if self.used >= 3 && self.used == u16::from_be_bytes([self.pkt[1], self.pkt[2]]) as usize {
                let pkt = self.pkt;
                let len = self.used;
                self.used = 0;
                self.packet(remote, &pkt[..len], sink);
            }
        }
    }

    fn reply(&mut self, remote: u16, code: u8) {
        let p = [code, 0, 3];
        self.queue_obex(remote, &p);
    }

    fn queue_obex(&mut self, remote: u16, p: &[u8]) {
        let mut b = [0u8; 8];
        b[..p.len()].copy_from_slice(p);
        self.pending = Some((b, p.len()));
        let _ = remote;
        self.flush_pending();
    }

    /// The user's decision on the file offered through `Offer::Ask`.
    pub fn answer(&mut self, accept: bool, sink: &mut dyn Sink) {
        let Some(len) = self.held.take() else { return };
        let pkt = self.pkt;
        let Some((_, remote)) = self.remote_of(PSM_RFCOMM) else { return };
        if accept {
            self.receiving = true;
            self.packet(remote, &pkt[..len], sink);
        } else {
            self.refused = pkt[0] != 0x82;
            self.reply(remote, 0xc3);
        }
    }

    /// The sink has room again: let the peer go on.
    pub fn resume(&mut self) {
        if core::mem::take(&mut self.owed) {
            if let Some((_, remote)) = self.remote_of(PSM_RFCOMM) {
                self.reply(remote, 0x90);
            }
        }
    }

    pub fn receiving(&self) -> bool {
        self.receiving
    }

    pub fn asking(&self) -> bool {
        self.held.is_some()
    }

    fn packet(&mut self, remote: u16, p: &[u8], sink: &mut dyn Sink) {
        match p[0] {
            0x80 => {
                let max = (OBEX_MAX as u16).to_be_bytes();
                self.queue_obex(remote, &[0xa0, 0, 7, 0x10, 0, max[0], max[1]]);
            }
            0x81 | 0xff => {
                if self.receiving {
                    sink.end(false);
                    self.receiving = false;
                }
                self.reply(remote, 0xa0);
            }
            0x02 | 0x82 => {
                let last = p[0] == 0x82;
                let mut code = if last { 0xa0 } else { 0x90 };
                let mut h = &p[3..];
                let mut name = [0u8; 48];
                let mut nlen = None;
                let mut size = None;
                let mut body: &[u8] = &[];
                let mut end = false;
                while h.len() >= 2 {
                    let id = h[0];
                    let (v, adv) = match id >> 6 {
                        0 | 1 => {
                            let l = u16::from_be_bytes([h[1], *h.get(2).unwrap_or(&0)]) as usize;
                            if l < 3 || l > h.len() {
                                return self.reply(remote, 0xc0);
                            }
                            (&h[3..l], l)
                        }
                        2 => (&h[1..2], 2),
                        _ => {
                            if h.len() < 5 {
                                return self.reply(remote, 0xc0);
                            }
                            (&h[1..5], 5)
                        }
                    };
                    match id {
                        0x01 => nlen = Some(utf8_name(v, &mut name)),
                        0xc3 if v.len() == 4 => size = Some(u32::from_be_bytes([v[0], v[1], v[2], v[3]])),
                        0x48 => body = v,
                        0x49 => {
                            body = v;
                            end = true;
                        }
                        _ => {}
                    }
                    h = &h[adv.min(h.len())..];
                }
                if !self.receiving && !self.refused {
                    match nlen.map(|n| sink.begin(&name[..n], size)) {
                        Some(Offer::Accept) => self.receiving = true,
                        Some(Offer::Ask) => {
                            self.held = Some(p.len());
                            return;
                        }
                        _ => self.refused = true,
                    }
                }
                if self.refused {
                    code = 0xc3;
                    if last {
                        self.refused = false;
                    }
                } else if self.receiving {
                    if !body.is_empty() && !sink.data(body) {
                        sink.end(false);
                        self.receiving = false;
                        self.refused = !last;
                        code = 0xc3;
                    } else if last || end {
                        sink.end(true);
                        self.receiving = false;
                    }
                }
                if code == 0x90 && !sink.ready() {
                    self.owed = true; // answered by `resume`
                } else {
                    self.reply(remote, code);
                }
            }
            _ => self.reply(remote, 0xd1), // Not implemented
        }
    }
}

/// UTF-16BE, null terminated, to a safe 8.3-friendly UTF-8 name. Returns its length.
fn utf8_name(v: &[u8], out: &mut [u8; 48]) -> usize {
    let mut n = 0;
    let mut last_sep = 0;
    for c in v.chunks_exact(2) {
        let u = u16::from_be_bytes([c[0], c[1]]);
        if u == 0 {
            break;
        }
        let ch = char::from_u32(u as u32).unwrap_or('_');
        let ch = if matches!(ch, '/' | '\\') {
            last_sep = n + 1;
            '_'
        } else if ch.is_control() || matches!(ch, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            '_'
        } else {
            ch
        };
        let mut b = [0u8; 4];
        let s = ch.encode_utf8(&mut b);
        if n + s.len() > out.len() {
            break;
        }
        out[n..n + s.len()].copy_from_slice(s.as_bytes());
        n += s.len();
    }
    if last_sep > 0 {
        out.copy_within(last_sep..n, 0);
        n -= last_sep;
    }
    n
}

/// Header of a data element: `(header length, content length)`.
fn elem_head(b: &[u8]) -> Option<(usize, usize)> {
    let t = *b.first()?;
    let (h, l) = match t & 7 {
        5 => (2, *b.get(1)? as usize),
        6 => (3, u16::from_be_bytes([*b.get(1)?, *b.get(2)?]) as usize),
        0 if t >> 3 == 0 => (1, 0),
        0..=4 => (1, 1 << (t & 7)),
        _ => return None,
    };
    Some((h, l))
}

/// Content and tail of a data element sequence at the start of `b`.
fn des(b: &[u8]) -> Option<(&[u8], &[u8])> {
    if b.first()? >> 3 != 6 {
        return None;
    }
    let (h, l) = elem_head(b)?;
    Some((b.get(h..h + l)?, &b[h + l..]))
}

const HANDLE: u32 = 0x10000;

/// A record of the service directory: the UUIDs in it and its attribute pairs.
struct Service {
    uuids: &'static [u16],
    attrs: &'static [&'static [u8]],
}

impl Service {
    fn matches(&self, pattern: &[u8]) -> bool {
        pattern.chunks(3).any(|u| u.len() == 3 && u[0] == 0x19 && self.uuids.contains(&u16::from_be_bytes([u[1], u[2]])))
    }
}

static SERVICES: [Service; 2] = [
    // Object Push
    Service {
        uuids: &[0x1105, 0x0100, 0x0003, 0x0008, 0x1002],
        attrs: &[
            &[0x09, 0, 0, 0x0a, 0, 1, 0, 0],
            &[0x09, 0, 1, 0x35, 3, 0x19, 0x11, 0x05],
            &[0x09, 0, 4, 0x35, 0x11, 0x35, 3, 0x19, 1, 0, 0x35, 5, 0x19, 0, 3, 8, SERVER_CHANNEL, 0x35, 3, 0x19, 0, 8],
            &[0x09, 0, 5, 0x35, 3, 0x19, 0x10, 0x02],
            &[0x09, 0, 9, 0x35, 8, 0x35, 6, 0x19, 0x11, 0x05, 9, 1, 0],
            &[0x09, 1, 0, 0x25, 16, b'O', b'B', b'E', b'X', b' ', b'O', b'b', b'j', b'e', b'c', b't', b' ', b'P', b'u', b's', b'h'],
            &[0x09, 3, 3, 0x35, 2, 8, 0xff],
        ],
    },
    // A/V remote control target 1.0 over AVCTP 1.3, a player
    Service {
        uuids: &[0x110c, 0x110e, 0x0100, 0x0017, 0x1002],
        attrs: &[
            &[0x09, 0, 0, 0x0a, 0, 1, 0, 1],
            &[0x09, 0, 1, 0x35, 3, 0x19, 0x11, 0x0c],
            &[0x09, 0, 4, 0x35, 0x10, 0x35, 6, 0x19, 1, 0, 9, 0, 0x17, 0x35, 6, 0x19, 0, 0x17, 9, 1, 3],
            &[0x09, 0, 5, 0x35, 3, 0x19, 0x10, 0x02],
            &[0x09, 0, 9, 0x35, 8, 0x35, 6, 0x19, 0x11, 0x0e, 9, 1, 0],
            &[0x09, 3, 0x11, 9, 0, 1],
        ],
    },
];

fn wanted(list: &[u8], id: u16) -> bool {
    let mut b = list;
    while let Some(&t) = b.first() {
        match t {
            0x09 if b.len() >= 3 => {
                if u16::from_be_bytes([b[1], b[2]]) == id {
                    return true;
                }
                b = &b[3..];
            }
            0x0a if b.len() >= 5 => {
                let (lo, hi) = (u16::from_be_bytes([b[1], b[2]]), u16::from_be_bytes([b[3], b[4]]));
                if (lo..=hi).contains(&id) {
                    return true;
                }
                b = &b[5..];
            }
            _ => return false,
        }
    }
    false
}
