//! One Bluetooth Classic bond in the RAM trial. The controller runs SSP.
use super::{mailbox, millis, sound};
use sc_bluetooth::a2dp::{self, A2dp, Link};
use sc_bluetooth::hci;
use sc_bluetooth::opp::{Offer, Opp, Sink, CLIENT_CID};
use sc_bluetooth::sbc;
use sc_bluetooth::opp_client::{Client, Progress, NAME_MAX};
use sc_hal::BtPair;

const FILE_MAX: usize = 64 * 1024;
const SDU_MAX: usize = 956;

/// Hand a part to the shell when this much has come. The rest of the buffer takes the OBEX packet in progress.
const PART: usize = 32 * 1024;

/// The part of the file being received that the shell has not stored yet.
struct Inbox {
    data: [u8; FILE_MAX],
    len: usize,
    name: [u8; 48],
    name_len: usize,
    open: bool,
    ready: bool,
    /// Parts stored so far.
    parts: u32,
    /// No more parts after this one, and whether the file is whole. (An `Option<bool>` is not all zeros and would put
    /// the buffer into the load image.)
    last: bool,
    whole: bool,
    size: Option<u32>,
    /// The user has not decided yet.
    asked: bool,
}
/// Behind the firmware's copy in RAM: the ordinary RAM has no room for it.
#[link_section = ".bss.behind_image"]
static mut INBOX: Inbox = Inbox { data: [0; FILE_MAX], len: 0, name: [0; 48], name_len: 0, open: false, ready: false, parts: 0, last: false, whole: false, size: None, asked: false };

fn inbox() -> &'static mut Inbox {
    unsafe { &mut *core::ptr::addr_of_mut!(INBOX) }
}

/// Refuses files while one is being sent (`.0`): both use the same buffer.
struct Receiver(bool);
impl Sink for Receiver {
    fn begin(&mut self, name: &[u8], len: Option<u32>) -> Offer {
        let i = inbox();
        if self.0 || i.ready || i.open || name.is_empty() {
            return Offer::Refuse;
        }
        i.name[..name.len()].copy_from_slice(name);
        i.name_len = name.len();
        i.size = len;
        (i.len, i.parts, i.last) = (0, 0, false);
        i.asked = true;
        Offer::Ask
    }
    fn data(&mut self, bytes: &[u8]) -> bool {
        let i = inbox();
        if !i.open || i.len + bytes.len() > FILE_MAX {
            return false;
        }
        i.data[i.len..i.len + bytes.len()].copy_from_slice(bytes);
        i.len += bytes.len();
        i.ready = i.len >= PART;
        true
    }
    fn ready(&self) -> bool {
        !inbox().ready
    }
    fn end(&mut self, ok: bool) {
        let i = inbox();
        if i.open {
            i.ready = true;
            (i.last, i.whole) = (true, ok);
        }
        i.open = false;
    }
}

/// The next part of the received file for the card.
pub(super) fn file() -> Option<sc_hal::BtPart<'static>> {
    let i = inbox();
    i.ready.then(|| sc_hal::BtPart { name: &i.name[..i.name_len], data: &i.data[..i.len], first: i.parts == 0, end: i.last.then_some(i.whole) })
}

/// A file waiting for the user's decision: `(name, size)`.
pub(super) fn offer() -> Option<(&'static [u8], Option<u32>)> {
    let i = inbox();
    i.asked.then(|| (&i.name[..i.name_len], i.size))
}

pub(super) fn answer(accept: bool) {
    let i = inbox();
    if !core::mem::take(&mut i.asked) {
        return;
    }
    i.open = accept;
    if let Some(s) = session() {
        s.opp.answer(accept, &mut Receiver(s.sending()));
        if i.open && !s.opp.receiving() {
            // the sender gave up just before
            Receiver(false).end(false);
        }
    }
}

pub(super) fn file_done(stored: bool) {
    let i = inbox();
    i.ready = false;
    i.len = 0;
    i.parts += 1;
    // Without room on the card the next packet is refused.
    i.open &= stored;
    if let Some(s) = session() {
        s.opp.resume();
    }
}

const TIMEOUT: u8 = 0xff;
pub(super) const TRACE_LEN: usize = 32;
static mut TRACE: [u32; TRACE_LEN] = [0; TRACE_LEN];
static mut TRACE_COUNT: usize = 0;

fn trace(word: u32) {
    unsafe {
        if TRACE_COUNT < TRACE_LEN {
            TRACE[TRACE_COUNT] = word;
            TRACE_COUNT += 1;
        }
    }
}

static mut OTRACE: [u32; TRACE_LEN] = [0; TRACE_LEN];
static mut OCOUNT: usize = 0;

/// L2CAP signalling and the disconnect reason, in order: kind (1 in, 2 out, 3 link down), command, first parameter byte, id or reason.
fn otrace(kind: u8, a: u8, b: u8, c: u8) {
    unsafe {
        if OCOUNT < TRACE_LEN {
            OTRACE[OCOUNT] = u32::from_le_bytes([c, b, a, kind]);
            OCOUNT += 1;
        }
    }
}

pub(super) fn sample(index: usize) -> u32 {
    let last = 2 * TRACE_LEN - 8;
    unsafe {
        if index < TRACE_LEN {
            TRACE[index]
        } else if index >= last {
            mailbox::MAIL_STATS[index - last]
        } else {
            OTRACE[index - TRACE_LEN]
        }
    }
}

struct Command {
    bytes: [u8; 26],
    len: usize,
}

struct Session {
    state: BtPair,
    started: u32,
    peer: Option<[u8; 6]>,
    handle: Option<[u8; 2]>,
    command: Option<Command>,
    pending: Option<(u16, u32)>,
    confirmed: bool,
    complete: bool,
    key: Option<[u8; 16]>,
    frame: [u8; 258],
    used: usize,
    opp: Opp,
    acl: [u8; 1024],
    acl_flags: u16,
    acl_want: usize,
    acl_have: usize,
    sdu: [u8; SDU_MAX],
    sdu_cid: u16,
    sdu_len: usize,
    sdu_have: usize,
    tx: Option<([u8; SDU_MAX + 4], usize)>,
    credits: u16,
    capacity: u16,
    acl_max: usize,
    sent: usize,
    client: Client,
    outgoing: Option<([u8; NAME_MAX], usize, usize)>,
    outgoing_at: u32,
    outgoing_size: usize,
    /// Bytes of the outgoing file read into the ring so far, always whole parts except the last.
    loaded: usize,
    dialing: bool,
    /// Connect to the paired device by ourselves whenever there is no link.
    auto: bool,
    /// Link security after we dialed: 1 authenticating, 2 encrypting, 3 done; 0 when the peer set the link up.
    secure: u8,
    todo: Option<(u16, [u8; 4], usize)>,
    /// Ask for a short poll interval once the packet types are set.
    qos: bool,
    next_dial: u32,
    bond_taken: bool,
    /// The peer is a headset: no code to compare, and we open the audio channels.
    audio: bool,
    a2dp: A2dp,
    a2dp_at: u32,
    a2dp_seen: Link,
    /// While the stream to the headset runs.
    encoder: Option<sbc::Encoder>,
}

impl Session {
    fn new() -> Self {
        Self {
            state: BtPair::Waiting,
            started: millis(),
            peer: None,
            handle: None,
            command: None,
            pending: None,
            confirmed: false,
            complete: false,
            key: None,
            frame: [0; 258],
            used: 0,
            opp: Opp::new(),
            acl: [0; 1024],
            acl_flags: 0,
            acl_want: 0,
            acl_have: 0,
            sdu: [0; SDU_MAX],
            sdu_cid: 0,
            sdu_len: 0,
            sdu_have: usize::MAX,
            tx: None,
            credits: 0,
            capacity: 0,
            acl_max: 0,
            sent: 0,
            client: Client::new(),
            outgoing: None,
            outgoing_at: 0,
            outgoing_size: 0,
            loaded: 0,
            dialing: false,
            auto: false,
            secure: 0,
            todo: None,
            qos: false,
            next_dial: 0,
            bond_taken: false,
            audio: false,
            a2dp: A2dp::new(1),
            a2dp_at: 0,
            a2dp_seen: Link::Idle,
            encoder: None,
        }
    }

    fn queue(&mut self, opcode: u16, params: &[u8]) {
        if self.command.is_some() {
            self.state = BtPair::Failed(TIMEOUT);
            return;
        }
        let mut bytes = [0; 26];
        let [lo, hi] = opcode.to_le_bytes();
        let len = 4 + params.len();
        bytes[..4].copy_from_slice(&[1, lo, hi, params.len() as u8]);
        bytes[4..len].copy_from_slice(params);
        self.command = Some(Command { bytes, len });
    }

    fn address_command(&mut self, opcode: u16, address: [u8; 6], tail: &[u8]) {
        let mut params = [0; 22];
        params[..6].copy_from_slice(&address);
        params[6..6 + tail.len()].copy_from_slice(tail);
        self.queue(opcode, &params[..6 + tail.len()]);
    }

    fn answer(&mut self, accept: bool) {
        if let (BtPair::Confirm(_), Some(peer)) = (self.state, self.peer) {
            self.address_command(if accept { 0x042c } else { 0x042d }, peer, &[]);
            self.confirmed = accept;
            self.state = BtPair::Connecting;
        }
    }

    fn ack(&mut self, op: u16, status: u8, credits: u8) {
        if self.pending.is_some_and(|(sent, _)| sent == op) {
            mailbox::notify(15);
            self.pending = None;
            // The peer can start authentication before our own request.
            if self.state != BtPair::Paired && (credits == 0 || (status != 0 && (op != 0x0411 || status != 0x0c))) {
                self.state = BtPair::Failed(if status == 0 { TIMEOUT } else { status });
            }
        }
    }

    fn event(&mut self, code: u8, data: &[u8]) {
        let status = match (code, data) {
            (0x0e, [_, lo, hi, status, ..]) | (0x0f, [status, _, lo, hi]) => {
                u32::from_le_bytes([*lo, *hi, *status, code])
            }
            (0x03 | 0x05 | 0x06 | 0x36, [status, ..]) => u32::from_le_bytes([0, 0, *status, code]),
            (0x1b, [_, _, slots, ..]) => u32::from_le_bytes([*slots, 0, 0, code]),
            (0x1d, [status, _, _, lo, hi]) => u32::from_le_bytes([*lo, *hi, *status, code]),
            (0x0d, [status, _, _, _, kind, ..]) => u32::from_le_bytes([*kind, 0, *status, code]),
            (0x12, [status, .., role]) => u32::from_le_bytes([*role, 0, *status, code]),
            _ => u32::from(code) << 24,
        };
        // Data credits and name answers would fill the trace.
        if !matches!(code, 0x02 | 0x13) {
            trace(status);
        }
        match (code, data) {
            (0x0e, [credits, lo, hi, status, ..]) |
            (0x0f, [status, credits, lo, hi]) => {
                let op = u16::from_le_bytes([*lo, *hi]);
                self.ack(op, *status, *credits);
                self.qos |= op == 0x040f;
                if let (0x080d, Some([a, b])) = (op, self.handle) {
                    // Read Remote Supported Features; its answer goes on with the packet type.
                    self.todo = Some((0x041b, [a, b, 0, 0], 2));
                }
            }
            (0x04, [address @ .., _, _, _, link]) if address.len() == 6 => {
                let address: [u8; 6] = address.try_into().unwrap();
                if *link == 1 && (self.peer.is_none() || self.peer == Some(address)) && self.handle.is_none() {
                    self.peer = Some(address);
                    self.address_command(0x0409, address, &[1]);
                    if self.state == BtPair::Waiting {
                        self.state = BtPair::Connecting;
                    }
                } else {
                    self.address_command(0x040a, address, &[0x0f]);
                }
            }
            (0x03, [status, lo, hi, address @ .., link, _])
                if self.peer.as_ref().is_some_and(|peer| peer == address) => {
                if *status == 0 && *link == 1 {
                    self.handle = Some([*lo, *hi]);
                    self.link_reset();
                    self.secure = 0;
                    if (self.dialing || self.audio) && self.state == BtPair::Paired {
                        // The peer demands an authenticated, encrypted link for file transfer.
                        self.secure = 1;
                        self.todo = Some((0x0411, [*lo, *hi, 0, 0], 2));
                    }
                    if self.state != BtPair::Paired && !self.confirmed && !self.complete {
                        self.secure = self.audio as u8;
                        self.queue(0x0411, &[*lo, *hi]);
                    }
                } else if self.state != BtPair::Paired {
                    self.state = BtPair::Failed(*status);
                } else {
                    self.dialing = false;
                }
            }
            (0x13, [n, rest @ ..]) => {
                for c in rest.chunks_exact(4).take(*n as usize) {
                    if self.handle == Some([c[0], c[1] & 0x0f]) {
                        self.credits = (self.credits + u16::from_le_bytes([c[2], c[3]])).min(self.capacity);
                    }
                }
            }
            (0x05, [0, lo, hi, reason]) if self.handle == Some([*lo, *hi]) => {
                self.handle = None;
                self.dialing = false;
                self.secure = 0;
                otrace(3, 5, *reason, 0);
                self.client.abort();
                self.link_reset();
                if self.state != BtPair::Paired {
                    self.state = BtPair::Failed(*reason);
                }
            }
            (0x06, [0, lo, hi]) if self.secure == 1 && self.handle == Some([*lo, *hi]) => {
                self.secure = 2;
                self.todo = Some((0x0413, [*lo, *hi, 1, 0], 3));
            }
            (0x08, [0, lo, hi, 1]) if self.state == BtPair::Paired && self.handle == Some([*lo, *hi]) => {
                if self.secure == 2 || self.audio {
                    self.secure = 3;
                }
                // No sniff, hold or park: they cut the link to a few packets every 62 ms.
                // The peer may take the master role.
                self.todo = Some((0x080d, [*lo, *hi, 1, 0], 4));
            }
            (0x0b, [0, lo, hi, features @ ..]) if self.handle == Some([*lo, *hi]) && features.len() >= 8 => {
                // The fastest packets both sides have; without this answer or on refusal the link keeps its defaults.
                let types = hci::packet_types(features[..8].try_into().unwrap()).to_le_bytes();
                self.todo = Some((0x040f, [*lo, *hi, types[0], types[1]], 4));
            }
            (0x14, [0, lo, hi, 2, ..]) if self.handle == Some([*lo, *hi]) => {
                self.todo = Some((0x0804, [*lo, *hi, 0, 0], 2));
            }
            (0x06, [status, lo, hi]) if *status != 0 && self.state == BtPair::Paired && self.handle == Some([*lo, *hi]) => {
                otrace(3, 6, *status, 0);
                self.client.abort();
            }
            (0x06, [status, lo, hi]) if *status != 0 && self.handle == Some([*lo, *hi]) => {
                self.state = BtPair::Failed(*status);
            }
            (0x17, address) if address.len() == 6 => {
                let addr: [u8; 6] = address.try_into().unwrap();
                if let Some(key) = self.key.filter(|_| self.state == BtPair::Paired && self.peer == Some(addr)) {
                    self.address_command(0x040b, addr, &key);
                } else {
                    self.address_command(0x040c, addr, &[]);
                }
            }
            (0x16, address) if address.len() == 6 => {
                self.address_command(0x040e, address.try_into().unwrap(), &[]);
            }
            (0x31, address) if address.len() == 6 => {
                let addr: [u8; 6] = address.try_into().unwrap();
                if self.peer == Some(addr) && self.state == BtPair::Connecting {
                    // Headsets have neither a screen nor keys: bonding without protection against a man in the middle.
                    self.address_command(0x042b, addr, if self.audio { &[3, 0, 2] } else { &[1, 0, 3] });
                } else {
                    self.address_command(0x0434, addr, &[0x18]);
                }
            }
            (0x33, [address @ .., a, b, c, d])
                if self.peer.as_ref().is_some_and(|peer| peer == address) && self.state == BtPair::Connecting => {
                let value = u32::from_le_bytes([*a, *b, *c, *d]);
                if self.audio {
                    self.confirmed = true;
                    self.address_command(0x042c, address.try_into().unwrap(), &[]);
                } else if value <= 999_999 && !self.confirmed {
                    self.state = BtPair::Confirm(value);
                }
            }
            (0x34, address) if address.len() == 6 => {
                self.address_command(0x042f, address.try_into().unwrap(), &[]);
            }
            (0x35, address) if address.len() == 6 => {
                self.address_command(0x0433, address.try_into().unwrap(), &[]);
            }
            (0x36, [status, address @ ..]) if self.peer.as_ref().is_some_and(|peer| peer == address) => {
                if *status == 0 && self.confirmed {
                    self.complete = true;
                } else {
                    self.state = BtPair::Failed(if *status == 0 { 0x05 } else { *status });
                }
            }
            (0x18, [a, b, c, d, e, f, key @ .., kind])
                if self.peer == Some([*a, *b, *c, *d, *e, *f]) && self.confirmed && key.len() == 16 => {
                // Authenticated combination key from Numeric Comparison.
                if matches!(kind, 5 | 8) || (self.audio && matches!(kind, 4 | 7)) {
                    self.key = Some(key.try_into().unwrap());
                } else {
                    self.state = BtPair::Failed(0x05);
                }
            }
            _ => {}
        }
        if self.state == BtPair::Connecting && self.complete && self.key.is_some() {
            self.queue(0x0c1a, &[2]); // Keep only page scan for the bonded peer.
            if !matches!(self.state, BtPair::Failed(_)) {
                self.state = BtPair::Paired;
            }
        }
    }

    fn link_reset(&mut self) {
        self.opp.reset(&mut Receiver(self.sending()));
        self.tx = None;
        self.credits = self.capacity;
        self.sdu_have = usize::MAX;
        self.a2dp = A2dp::new(millis());
    }

    fn acl_packet(&mut self) {
        let handle = self.acl_flags & 0x0fff;
        if self.handle.map(u16::from_le_bytes) != Some(handle) || self.capacity == 0 {
            return;
        }
        let data = &self.acl[..self.acl_have];
        match self.acl_flags >> 12 & 3 {
            2 if data.len() >= 4 => {
                let len = u16::from_le_bytes([data[0], data[1]]) as usize;
                self.sdu_cid = u16::from_le_bytes([data[2], data[3]]);
                self.sdu_len = len;
                self.sdu_have = 0;
                if len > SDU_MAX {
                    self.sdu_have = usize::MAX;
                    return;
                }
                let body = &data[4..];
                let n = body.len().min(len);
                self.sdu[..n].copy_from_slice(&body[..n]);
                self.sdu_have = n;
            }
            1 if self.sdu_have < self.sdu_len => {
                let n = data.len().min(self.sdu_len - self.sdu_have);
                self.sdu[self.sdu_have..self.sdu_have + n].copy_from_slice(&data[..n]);
                self.sdu_have += n;
            }
            _ => return,
        }
        if self.sdu_have == self.sdu_len {
            self.sdu_have = usize::MAX;
            let sdu = self.sdu;
            if self.sdu_cid >= CLIENT_CID {
                self.outgoing_at = millis();
            }
            if self.sdu_cid == 1 && self.sdu_len > 4 {
                otrace(1, sdu[0], sdu[4], sdu[1]);
            }
            if self.audio && (self.sdu_cid == 1 || self.sdu_cid >= a2dp::FIRST_CID) {
                if self.sdu_cid != 1 && self.sdu_len > 1 {
                    otrace(5, sdu[0], sdu[1], sdu[2]);
                }
                self.a2dp.input(self.sdu_cid, &sdu[..self.sdu_len]);
            } else if self.sdu_cid == 1 || self.sdu_cid >= CLIENT_CID {
                self.client.input(self.sdu_cid, &sdu[..self.sdu_len]);
            }
            if self.sdu_cid < CLIENT_CID {
                self.opp.input(self.sdu_cid, &sdu[..self.sdu_len], &mut Receiver(self.sending()));
            }
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if self.acl_want > 0 {
                if self.acl_have < self.acl.len() {
                    self.acl[self.acl_have] = byte;
                    self.acl_have += 1;
                }
                self.acl_want -= 1;
                if self.acl_want == 0 {
                    self.acl_packet();
                }
                continue;
            }
            if self.used == 0 && !matches!(byte, 2 | 4) {
                continue;
            }
            self.frame[self.used] = byte;
            self.used += 1;
            if self.frame[0] == 2 && self.used == 5 {
                self.acl_flags = u16::from_le_bytes([self.frame[1], self.frame[2]]);
                self.acl_want = u16::from_le_bytes([self.frame[3], self.frame[4]]) as usize;
                self.acl_have = 0;
                self.used = 0;
            } else if self.frame[0] == 4 && self.used >= 3 && self.used == 3 + self.frame[2] as usize {
                let frame = self.frame;
                let end = self.used;
                self.used = 0;
                self.event(frame[1], &frame[3..end]);
            }
        }
    }

    /// Send what the file-transfer layer queued, one controller buffer at a time. `tx` holds the whole
    /// L2CAP frame (length, channel, payload); `sent` counts the bytes already handed to the controller.
    fn pump(&mut self) -> bool {
        let Some(handle) = self.handle.map(u16::from_le_bytes) else { return false };
        if self.tx.is_none() {
            let mut p = [0u8; SDU_MAX + 4];
            self.client.fill(&inbox().data, self.loaded);
            if let Some((cid, n)) = self.opp.pop(&mut p[4..]).or_else(|| self.client.pop(&mut p[4..])).or_else(|| self.a2dp.pop(&mut p[4..])) {
                p[..2].copy_from_slice(&(n as u16).to_le_bytes());
                p[2..4].copy_from_slice(&cid.to_le_bytes());
                self.tx = Some((p, 4 + n));
                self.sent = 0;
            } else if let Some((cid, n)) = self.sound_packet(&mut p[4..]) {
                p[..2].copy_from_slice(&(n as u16).to_le_bytes());
                p[2..4].copy_from_slice(&cid.to_le_bytes());
                self.tx = Some((p, 4 + n));
                self.sent = 0;
            }
        }
        if self.pending.is_some() || self.command.is_some() || self.credits == 0 {
            return false;
        }
        if let Some((frame, total)) = &self.tx {
            let n = (total - self.sent).min(self.acl_max);
            let flag = if self.sent > 0 { 0x1000 } else { 0x2000 };
            let mut p = [0u8; 520];
            p[0] = 2;
            p[1..3].copy_from_slice(&(handle | flag).to_le_bytes());
            p[3..5].copy_from_slice(&(n as u16).to_le_bytes());
            p[5..5 + n].copy_from_slice(&frame[self.sent..self.sent + n]);
            if mailbox::send(&p[..5 + n]) {
                self.credits -= 1;
                self.sent += n;
                if self.sent == *total {
                    self.tx = None;
                }
                return true;
            }
        }
        false
    }

    fn sound_packet(&mut self, out: &mut [u8]) -> Option<(u16, usize)> {
        let count = self.a2dp.room(out.len()).min(5);
        let mut frames = [0u8; 5 * 118];
        let n = sound::packet(self.encoder.as_mut()?, count, &mut frames)?;
        self.a2dp.media(&frames[..n], out)
    }

    fn sending(&self) -> bool {
        self.client.active() || self.outgoing.is_some()
    }

    /// Bring the link up and start the client for a file the user wants to send.
    fn outgoing_step(&mut self, now: u32) {
        let Some((name, len, size)) = self.outgoing else {
            // A known device: reach out to it, again every 30 s while there is no link.
            if self.auto && self.handle.is_none() && !self.dialing && self.command.is_none() && self.pending.is_none() && now.wrapping_sub(self.next_dial) < 0x8000_0000 {
                if let Some(peer) = self.peer {
                    self.dialing = true;
                    self.next_dial = now.wrapping_add(30_000);
                    self.queue(0x0405, &mailbox::create_connection(peer)[4..]);
                }
            }
            if self.client.active() && now.wrapping_sub(self.outgoing_at) >= 40_000 {
                self.client.abort();
            }
            return;
        };
        if now.wrapping_sub(self.outgoing_at) >= 20_000 {
            self.outgoing = None;
            self.dialing = false;
            return self.client.begin_failed();
        }
        if self.handle.is_some() && matches!(self.secure, 0 | 3) {
            self.outgoing = None;
            self.outgoing_at = now;
            self.client.begin(&name[..len], size);
        } else if !self.dialing && self.command.is_none() && self.pending.is_none() {
            if let Some(peer) = self.peer {
                self.dialing = true;
                self.queue(0x0405, &mailbox::create_connection(peer)[4..]);
            }
        }
    }

    /// Open the audio channels once the link is encrypted.
    fn audio_step(&mut self, now: u32) {
        if self.audio && self.secure == 3 && self.handle.is_some() && self.a2dp.link() == Link::Idle {
            self.a2dp.begin();
            self.a2dp_at = now;
        }
        if self.a2dp.busy() && now.wrapping_sub(self.a2dp_at) >= 10_000 && now.wrapping_sub(self.a2dp_at) < 0x8000_0000 {
            self.a2dp.timeout();
        }
        let link = self.a2dp.link();
        if link != self.a2dp_seen {
            self.a2dp_seen = link;
            let (a, b) = match link {
                Link::Idle => (0, 0),
                Link::Signal => (1, 0),
                Link::Setup => (2, 0),
                Link::Media => (3, 0),
                Link::Streaming => (4, 0),
                Link::Suspended => (5, 0),
                Link::Failed(code) => (0xff, code),
            };
            otrace(4, a, b, 0);
            let codec = self.a2dp.source().codec().filter(|_| link == Link::Streaming);
            sound::stream(codec.map_or(0, |c| c.hz));
            self.encoder = codec.map(sbc::Encoder::new);
        }
    }

    /// While a file moves, keep going for a while: the shell's own loop only comes by every 30 ms.
    fn poll(&mut self) -> BtPair {
        let start = millis();
        loop {
            let state = self.step();
            let busy = self.client.active() || self.outgoing.is_some() || self.a2dp.busy() || (inbox().open && !inbox().ready);
            if !busy || matches!(state, BtPair::Failed(_)) || millis().wrapping_sub(start) >= 40 {
                return state;
            }
            // Time for the controller to take the last packet out of the mailbox.
            crate::hw::delay_ms(2);
        }
    }

    fn step(&mut self) -> BtPair {
        let now = millis();
        if (self.state != BtPair::Paired && now.wrapping_sub(self.started) >= 60_000)
            || (self.state != BtPair::Paired && self.pending.is_some_and(|(_, at)| now.wrapping_sub(at) >= 1000))
        {
            return BtPair::Failed(TIMEOUT);
        }
        if self.state == BtPair::Paired && self.pending.is_some_and(|(_, at)| now.wrapping_sub(at) >= 1000) {
            self.pending = None;
        }
        let mut buf = [0; 500];
        for _ in 0..4 {
            let Some(n) = mailbox::receive(&mut buf, 0) else { break };
            self.feed(&buf[..n]);
        }
        if inbox().asked && !self.opp.asking() {
            inbox().asked = false;
        }
        if self.command.is_none() && self.pending.is_none() {
            if let Some((op, p, n)) = self.todo.take() {
                self.queue(op, &p[..n]);
            } else if let (true, Some([lo, hi])) = (self.qos, self.handle) {
                self.qos = false;
                // QoS Setup: guaranteed, 100 kB/s, any peak, 2.5 ms latency, any variation.
                self.queue(0x0807, &[lo, hi, 0, 2, 0xa0, 0x86, 1, 0, 0xff, 0xff, 0xff, 0xff, 0xc4, 9, 0, 0, 0xff, 0xff, 0xff, 0xff]);
            }
        }
        // Not `now`: receiving above may have set a later `outgoing_at`, and the difference would wrap.
        self.outgoing_step(millis());
        self.audio_step(millis());
        // As many packets as the controller has buffers for.
        while self.pump() {}
        if !matches!(self.state, BtPair::Failed(_)) && self.pending.is_none() {
            if let Some(cmd) = &self.command {
                if mailbox::send(&cmd.bytes[..cmd.len]) {
                    trace(u32::from_le_bytes([cmd.bytes[1], cmd.bytes[2], 0, 1]));
                    self.pending = Some((u16::from_le_bytes([cmd.bytes[1], cmd.bytes[2]]), now));
                    self.command = None;
                }
            }
        }
        self.state
    }
}

// The single-threaded shell owns the mailbox while a pairing session exists.
// Kept out of the load image (8 KiB): only `LIVE`, never zero and so always loaded, tells whether it holds one.
static mut SESSION: core::mem::MaybeUninit<Session> = core::mem::MaybeUninit::uninit();
const NO_SESSION: u32 = 0x4e4f_4e45;
static mut LIVE: u32 = NO_SESSION;

fn session() -> Option<&'static mut Session> {
    unsafe { (LIVE != NO_SESSION).then(|| (*core::ptr::addr_of_mut!(SESSION)).assume_init_mut()) }
}

pub(super) fn begin(peer: Option<[u8; 6]>, audio: bool) {
    let mut session = Session::new();
    session.audio = audio;
    if let Some(addr) = peer {
        session.state = BtPair::Connecting;
        session.peer = Some(addr);
        session.queue(0x0405, &mailbox::create_connection(addr)[4..]);
    }
    // A RAM build does not necessarily start from zeroed memory.
    let i = inbox();
    (i.open, i.ready, i.asked, i.len, i.name_len, i.size) = (false, false, false, 0, 0, None);
    unsafe {
        (*core::ptr::addr_of_mut!(SESSION)).write(session);
        LIVE = 1;
        TRACE = [0; TRACE_LEN];
        TRACE_COUNT = 0;
        OTRACE = [0; TRACE_LEN];
        OCOUNT = 0;

    }
}

/// ACL buffers of the controller. Frames are split to fit.
pub(super) fn set_acl(bytes: u16, packets: u16) {
    if let Some(s) = session() {
        s.capacity = if bytes >= 32 { packets.min(8) } else { 0 };
        s.acl_max = (bytes as usize).min(480);
        s.credits = s.capacity;
    }
}

/// Start a session for a known device: no pairing, only waiting for its connection.
pub(super) fn begin_bonded(peer: [u8; 6], key: [u8; 16], audio: bool) {
    begin(None, audio);
    if let Some(s) = session() {
        s.state = BtPair::Paired;
        s.peer = Some(peer);
        s.key = Some(key);
        s.confirmed = true;
        s.complete = true;
        s.bond_taken = true;
        s.auto = audio;
        s.next_dial = millis();
    }
}

/// The link key of the device just paired and whether it is a headset, once, to be stored.
pub(super) fn bond() -> Option<([u8; 6], [u8; 16], bool)> {
    let s = session()?;
    if s.state != BtPair::Paired || s.bond_taken {
        return None;
    }
    s.bond_taken = true;
    Some((s.peer?, s.key?, s.audio))
}

/// Where to read the next part of the file being sent, once there is room for it: file offset and RAM.
pub(super) fn send_want() -> Option<(u32, &'static mut [u8])> {
    let s = session()?;
    let size = s.outgoing_size;
    let n = PART.min(size.saturating_sub(s.loaded));
    if !s.sending() || n == 0 || s.loaded - s.client.sent() + n > FILE_MAX {
        return None;
    }
    let at = s.loaded % FILE_MAX;
    Some((s.loaded as u32, &mut inbox().data[at..at + n]))
}

/// The part asked for by `send_want` has been read, or cannot be.
pub(super) fn send_loaded(ok: bool) {
    let Some(s) = session() else { return };
    if ok {
        s.loaded += PART.min(s.outgoing_size.saturating_sub(s.loaded));
    } else if s.outgoing.take().is_some() {
        s.client.begin_failed();
    } else {
        s.client.abort();
    }
}

pub(super) fn send_cancel() {
    let Some(s) = session() else { return };
    if s.outgoing.take().is_some() {
        s.client.begin_failed();
    } else if s.client.active() {
        hang_up();
        s.client.abort();
    }
}

pub(super) fn send_start(name: &[u8], size: usize) -> bool {
    let Some(s) = session() else { return false };
    let i = inbox();
    if s.state != BtPair::Paired || s.peer.is_none() || s.sending() || i.open || i.ready || i.asked {
        return false;
    }
    if s.audio {
        // A headset takes no files, and its signalling belongs to the audio channels.
        (s.outgoing_size, s.loaded) = (0, 0);
        s.client.begin_unsupported();
        return true;
    }
    let mut n = [0u8; NAME_MAX];
    // Of a name too long keep the end, with the extension, from a whole character on.
    let mut name = &name[name.len().saturating_sub(NAME_MAX)..];
    while name.first().is_some_and(|b| b & 0xc0 == 0x80) {
        name = &name[1..];
    }
    let len = name.len();
    n[..len].copy_from_slice(name);
    s.outgoing = Some((n, len, size));
    (s.outgoing_size, s.loaded) = (size, 0);
    s.outgoing_at = millis();
    s.client.reset();
    true
}

pub(super) fn send_progress() -> Option<Progress> {
    let s = session()?;
    if s.outgoing.is_some() {
        return Some(Progress::Working(0));
    }
    s.client.started().then(|| s.client.progress())
}

/// Bluetooth is on and the paired device is a headset.
pub(super) fn headset() -> bool {
    session().is_some_and(|s| s.audio && s.state == BtPair::Paired)
}

pub(super) fn headset_connected() -> bool {
    headset() && session().is_some_and(|s| matches!(s.a2dp_seen, Link::Media | Link::Streaming | Link::Suspended))
}

/// Keep the sound going while an application runs: the shell does not poll then.
pub(super) fn sound_step() {
    if headset() {
        if let Some(s) = session() {
            s.step();
        }
    }
}

/// Close the link before the controller loses power, or the peer refuses to connect again until it times out.
pub(super) fn hang_up() {
    let Some(s) = session() else { return };
    let Some([lo, hi]) = s.handle else { return };
    let start = millis();
    // Reason: ended by the user.
    let mut sent = false;
    let mut buf = [0; 500];
    while s.handle.is_some() && millis().wrapping_sub(start) < 500 {
        sent = sent || mailbox::send(&[1, 6, 4, 3, lo, hi, 0x13]);
        if let Some(n) = mailbox::receive(&mut buf, 0) {
            s.feed(&buf[..n]);
        }
        crate::hw::delay_ms(2);
    }
}

pub(super) fn stop() {
    sound::stream(0);
    Receiver(false).end(false);
    unsafe { LIVE = NO_SESSION };
}

pub(super) fn active() -> bool {
    unsafe { LIVE != NO_SESSION }
}

pub(super) fn poll() -> Option<BtPair> {
    session().map(Session::poll)
}

pub(super) fn confirm(accept: bool) {
    if let Some(session) = session() {
        session.answer(accept);
    }
}
