//! Connections with the network, frame by frame: asking for a channel, the connection on it with its clocks and
//! repeats, the move to a channel for speech, and what the result means for the next try (GSM 04.08, 3.3.1, 3.4, 4.4;
//! GSM 05.08, 5.2).
use crate::cc::{Call, Say};
use crate::lapdm::{self, FRAME, Link};
use crate::mm::{self, Message, Phone};
use crate::relay::{self, Cp, Rp};
use crate::rr::{self, Answer, Assignment, Channel};
use crate::ss::{self, Dialogue};

const HYPERFRAME: u32 = 0x29_7000;
/// A frame lasts 60/13 ms.
const fn frames(ms: u32) -> u32 {
    ms * 13 / 60
}
/// No answer to a frame of ours (T200), no result (T3210), no release after the result (T3240).
const ANSWER: u32 = frames(220) + 4;
const RESULT: u32 = frames(20_000);
const RELEASE: u32 = frames(10_000);
/// The channel after the phone said goodbye (T3220).
const FAREWELL: u32 = frames(5_000);
/// No result for a short message (TR1M, GSM 04.11, 10).
const SHORT: u32 = frames(45_000);

/// First bytes of "assignment complete".
const COMPLETE: [u8; 2] = [6, 0x29];
/// Channel modes we can do: messages only, full rate and enhanced full rate speech.
pub const CARRIED: [u8; 3] = [0, 1, 0x21];

fn since(then: u32, now: u32) -> u32 {
    (now + HYPERFRAME - then) % HYPERFRAME
}

/// What a cell demands of phones that call it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Access {
    /// Requests for one connection, and over how many request slots they spread.
    pub tries: u8,
    pub spread: u8,
    pub barred: bool,
    /// Classes of phones that have to stay quiet, a bit each.
    pub closed: u16,
    /// The common channels share their timeslot with signalling channels: fewer frames to ask in.
    pub combined: bool,
    /// The cell tells kinds of requests apart more finely (NECI).
    pub fine: bool,
    /// Strongest power level allowed for requests, and the weakest reception to use the cell with (dB above -110 dBm).
    pub power: u8,
    pub weakest: u8,
    /// Bad blocks in a row, roughly, after which a connection is lost.
    pub patience: u8,
    /// Seconds after which to report again; None = never.
    pub again: Option<u32>,
    /// It wants to know when a phone is switched off.
    pub farewell: bool,
}

impl Access {
    /// From a System Information type 3 block.
    pub fn from_type3(b: &[u8; 23]) -> Option<Self> {
        if b[1] != 6 || b[2] != 0x1b {
            return None;
        }
        Some(Access {
            tries: [2, 3, 5, 8][b[16] as usize >> 6],
            spread: [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 20, 25, 32, 50][b[16] as usize >> 2 & 15],
            barred: b[16] & 2 != 0,
            closed: (b[17] as u16) << 8 | b[18] as u16,
            combined: b[10] & 7 == 1,
            fine: b[15] & 0x40 != 0,
            power: b[14] & 31,
            weakest: b[15] & 63,
            patience: ((b[13] & 15) + 1) * 4,
            again: (b[12] != 0).then_some(b[12] as u32 * 360),
            farewell: b[10] & 0x40 != 0,
        })
    }
    /// Whether a phone of these classes (from the card, a bit each) may call.
    pub fn allows(&self, classes: u16) -> bool {
        // bit 10 is no class but says whether emergency calls are closed
        !self.barred && classes & !self.closed & !0x400 != 0
    }
    fn asks_in(&self, frame: u32) -> bool {
        !self.combined || matches!(frame % 51, 4 | 5 | 14..=36 | 45 | 46)
    }
    /// Slots between two requests besides the random part.
    fn gap(&self) -> u16 {
        let (plain, combined) = match self.spread {
            3 | 8 | 14 | 50 => (55, 41),
            4 | 9 | 16 => (76, 52),
            5 | 10 | 20 => (109, 58),
            6 | 11 | 25 => (163, 86),
            _ => (217, 115),
        };
        if self.combined { combined } else { plain }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Register,
    Paged,
    /// To send a short message.
    Short,
    Call,
    /// To send a code (USSD).
    Services,
    /// To say that the phone is being switched off.
    Leave,
    /// To send packet data.
    Data,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Quiet,
    /// Send this byte in an access burst in this frame.
    Send(u8),
    /// All requests went unanswered.
    Failed,
}

/// The byte of a channel request (GSM 04.08, 9.1.8).
pub fn request_byte(why: Why, fine: bool, random: u8) -> u8 {
    match why {
        Why::Register if fine => random & 0x0f,
        Why::Register => random & 0x1f,
        Why::Paged => 0x80 | random & 0x1f,
        Why::Data => crate::gprs::request(random),
        Why::Short | Why::Services | Why::Leave if fine => 0x10 | random & 0x0f,
        // for a call this asks for a full rate channel, whatever the cell tells apart
        Why::Short | Why::Services | Why::Leave | Why::Call => 0xe0 | random & 0x1f,
    }
}

/// Asking for a channel.
pub struct Request {
    access: Access,
    why: Why,
    left: u8,
    /// Request slots to let pass.
    wait: u16,
    /// The last three requests, as the network names them.
    sent: [Option<[u8; 3]>; 3],
}

impl Request {
    /// `random` is new for every request.
    pub fn new(access: Access, why: Why, random: u16) -> Self {
        Request { access, why, left: access.tries, wait: random % (access.spread as u16).max(8), sent: [None; 3] }
    }
    /// Call once for every frame.
    pub fn frame(&mut self, frame: u32, random: u16) -> Ask {
        if !self.access.asks_in(frame) {
            return Ask::Quiet;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return Ask::Quiet;
        }
        if self.left == 0 {
            return Ask::Failed;
        }
        self.left -= 1;
        let (gap, spread) = (self.access.gap(), self.access.spread as u16);
        self.wait = if self.left == 0 { spread + 2 * gap } else { gap + (random >> 8) % spread };
        let byte = request_byte(self.why, self.access.fine, random as u8);
        self.sent = [Some(rr::reference(byte, frame)), self.sent[0], self.sent[1]];
        Ask::Send(byte)
    }
    /// The answer to one of our requests in a block of the common channels.
    pub fn answer(&self, b: &[u8; 23]) -> Option<Answer> {
        self.sent.iter().flatten().find_map(|&s| rr::answer(b, s))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Registered,
    Refused(u8),
    /// No connection, or it ended without a result.
    Failed,
    /// The service centre has our short message.
    Sent,
    /// Our short message went out, but no result came: it may have arrived. Never send it again by itself.
    Unsure,
    /// A short message came and the network has our answer to it.
    Received,
    /// The network knows that the phone is gone.
    Left,
    /// There was a call; `Connection::call` says how it ended.
    Called,
    /// There was a USSD dialogue; `Connection::dialogue` says how it ended.
    Served,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Nothing,
    /// Give this to the card and its answer to `Connection::authenticated`.
    Authenticate { key: u8, random: [u8; 16] },
    /// Cipher both ways with A5/n before the next block goes out; None = stay in clear.
    Cipher(Option<u8>),
    /// A short message is in `Connection::arrived`; answer with `Connection::take`.
    Arrived,
    /// Go to this channel: `Connection::moved`, or `Connection::refuse` when it cannot be done.
    Assigned(Assignment),
    /// The new channel does not work: `Connection::channel` is the one before it again.
    Back,
    /// `Connection::mode` has changed.
    Mode,
    /// Leave the channel.
    Done(Outcome),
}

/// What waits to be sent, in order.
#[derive(Default)]
struct Queue {
    list: [Message; 8],
    count: usize,
}
impl Queue {
    fn push(&mut self, m: Message) {
        if let Some(to) = self.list.get_mut(self.count) {
            *to = m;
            self.count += 1;
        }
    }
    fn push_front(&mut self, m: Message) {
        self.count = (self.count + 1).min(self.list.len());
        self.list[..self.count].rotate_right(1);
        self.list[0] = m;
    }
    fn first(&self) -> Option<&Message> {
        self.list[..self.count].first()
    }
    fn pop(&mut self) {
        self.list.rotate_left(1);
        self.count = self.count.saturating_sub(1);
    }
}

/// The short message side of a connection: its own data link, at most one message each way (GSM 04.11).
struct Short {
    link: Link,
    /// Ours, until it is given to the link; its reference.
    out: Option<relay::Message>,
    reference: u8,
    /// The link may be opened.
    open: bool,
    /// Our message may have reached the network.
    given: bool,
    ack: Option<[u8; 2]>,
    came: Option<relay::Message>,
    /// Transaction and reference of the message that came.
    from: (u8, u8),
    sent: u32,
}

impl Short {
    fn new(out: Option<(relay::Message, u8)>) -> Self {
        Short {
            link: Link::new(3),
            reference: out.map_or(0, |o| o.1),
            out: out.map(|o| o.0),
            open: false,
            given: false,
            ack: None,
            came: None,
            from: (0, 0),
            sent: 0,
        }
    }
    fn feed(&mut self) {
        if self.open {
            self.open = !self.link.connect(&[]);
        }
        if let Some(a) = self.ack.filter(|_| self.link.is_up()) {
            if !self.link.send(&a) {
                return;
            }
            self.ack = None;
        }
        // ours, or the answer to theirs
        if self.out.is_some_and(|m| self.link.send(m.bytes())) {
            (self.out, self.given) = (None, true);
        }
    }
    /// A frame for this link; the outcome or the message it brings.
    fn receive(&mut self, b: &[u8; FRAME]) -> Result<Option<Outcome>, ()> {
        match self.link.receive(b) {
            lapdm::Event::Message => {}
            lapdm::Event::Closed | lapdm::Event::Failed => return Err(()),
            lapdm::Event::Nothing | lapdm::Event::Connected => return Ok(None),
        }
        let Some((ti, cp)) = relay::parse_cp(self.link.message()) else { return Ok(None) };
        // the flag is set in what the network says about a transaction of ours
        let ours = ti == 8;
        Ok(match cp {
            Cp::Data(rp) => {
                self.ack = Some(relay::cp_ack(ti ^ 8));
                match relay::parse_rp(rp) {
                    Some(Rp::Ack { reference }) if ours && reference == self.reference => Some(Outcome::Sent),
                    Some(Rp::Error { reference, cause }) if ours && reference == self.reference => Some(Outcome::Refused(cause)),
                    // a repeat gets the same answer from the caller
                    Some(Rp::Data { reference, .. }) if ti < 8 => {
                        self.from = (ti, reference);
                        self.came = relay::keep(self.link.message());
                        None
                    }
                    _ => None,
                }
            }
            Cp::Ack => (!ours && self.from.0 == ti && self.given).then_some(Outcome::Received),
            Cp::Error(cause) if ours && self.given => Some(Outcome::Refused(cause)),
            Cp::Error(_) => None,
        })
    }
}

/// The connection on a signalling channel, from its first message to the release.
pub struct Connection {
    /// Its timing advance follows the network's orders.
    pub channel: Channel,
    /// Power level the network orders; None = no order yet.
    pub power: Option<u8>,
    /// What the channel carries, as in `Assignment`.
    pub mode: u8,
    pub call: Option<Call>,
    pub dialogue: Option<Dialogue>,
    /// Its next message, numbered; `Message` is too small for it.
    long: Option<([u8; ss::MESSAGE], usize)>,
    /// Where we were, until the new channel works.
    before: Option<(Channel, Option<u8>, u8)>,
    link: Link,
    short: Option<Short>,
    queue: Queue,
    outcome: Option<Outcome>,
    /// Nothing more is to be said once the first message is through.
    leaving: bool,
    /// The network has taken the connection.
    agreed: bool,
    /// When the last frame that wants an answer went out, and when the current phase began.
    sent: u32,
    began: u32,
    health: u8,
    patience: u8,
    /// Why it ended, for the test page: 1 the slow channel fell silent, 2 took too long, 3 no answer, 4 closed, 5 broken.
    pub why: u8,
}

impl Connection {
    pub fn new(channel: Channel, access: &Access, first: &Message, frame: u32) -> Self {
        let mut link = Link::new(0);
        link.connect(first.bytes());
        let patience = access.patience;
        Connection { channel, power: None, mode: 0, call: None, dialogue: None, long: None, before: None, link, short: None, queue: Queue::default(), outcome: None, leaving: false, agreed: false, sent: frame, began: frame, health: patience, patience, why: 0 }
    }
    /// A connection for short messages, `first` being `Phone::short_message` or `Phone::paging_answer`. Sends `out`
    /// (from `relay::send` in transaction 0, with its reference) once the network agrees.
    pub fn short(channel: Channel, access: &Access, first: &Message, frame: u32, out: Option<(relay::Message, u8)>) -> Self {
        Connection { short: Some(Short::new(out)), ..Self::new(channel, access, first, frame) }
    }
    /// A connection for `Phone::leaving`: it ends with `Left` when the network has the message.
    pub fn leave(channel: Channel, access: &Access, first: &Message, frame: u32) -> Self {
        Connection { leaving: true, ..Self::new(channel, access, first, frame) }
    }
    /// A connection for a call, `first` being `Phone::call`.
    pub fn call(channel: Channel, access: &Access, first: &Message, frame: u32, call: Call) -> Self {
        Connection { call: Some(call), ..Self::new(channel, access, first, frame) }
    }
    /// A connection for a code, `first` being `Phone::services`.
    pub fn services(channel: Channel, access: &Access, first: &Message, frame: u32, dialogue: Dialogue) -> Self {
        Connection { dialogue: Some(dialogue), ..Self::new(channel, access, first, frame) }
    }
    fn end(&self) -> Step {
        Step::Done(self.cut())
    }
    /// The link is gone: back to the channel before this one, if we have just come from it.
    fn failed(&mut self) -> Step {
        let Some((channel, power, mode)) = self.before.take() else { return self.end() };
        (self.channel, self.power, self.mode) = (channel, power, mode);
        // not "complete", which is the first in the queue or on its way
        if self.queue.first().is_some_and(|m| m.bytes()[..2] == COMPLETE) {
            self.queue.pop();
        }
        self.refuse(1);
        self.anew();
        Step::Back
    }
    /// The channel we are on has answered.
    pub fn settled(&self) -> bool {
        self.before.is_none()
    }
    /// Too many blocks of the slow channel in a row were lost.
    pub fn deaf(&self) -> bool {
        self.health == 0
    }
    fn anew(&mut self) {
        self.link = Link::new(0);
        self.link.connect(&[]);
        self.health = self.patience;
    }
    /// We are on the channel of the order from now on.
    pub fn moved(&mut self, to: &Assignment) {
        // what the network has not acknowledged goes out again there (GSM 04.08, 3.4.3.1), but not about the old channel
        if let Some(m) = self.link.unsent().filter(|m| m[0] & 15 != 6) {
            if self.dialogue.is_some() && m[0] & 15 == 0xb {
                let mut b = [0; ss::MESSAGE];
                b[..m.len()].copy_from_slice(m);
                self.long = Some((b, m.len()));
            } else {
                self.queue.push_front(Message::new(&[m]));
            }
        }
        self.before = Some((self.channel, self.power, self.mode));
        self.channel = Channel { advance: self.channel.advance, ..to.channel };
        (self.power, self.mode) = (Some(to.power), to.mode);
        self.queue.push_front(Message::new(&[&COMPLETE, &[0]]));
        self.anew();
    }
    /// Stay here, with the cause.
    pub fn refuse(&mut self, cause: u8) {
        self.queue.push_front(Message::new(&[&[6, 0x2f, cause]]));
    }
    /// Do something with the call, which may send messages.
    pub fn with_call(&mut self, phone: &mut Phone, frame: u32, f: impl FnOnce(&mut Call, Say)) {
        let (queue, Some(c)) = (&mut self.queue, &mut self.call) else { return };
        f(c, &mut |first, kind, rest| queue.push(phone.numbered(first, kind, rest)));
        if c.over() && self.outcome != Some(Outcome::Called) {
            self.result(Outcome::Called, frame);
        }
    }
    /// Call once for every frame, before `tick`: the clocks of the call and of the dialogue, and what that has to say.
    pub fn clock(&mut self, phone: &mut Phone, frame: u32) {
        self.with_call(phone, frame, |c, say| c.clock(frame, say));
        let Some(d) = &mut self.dialogue else { return };
        d.clock(frame);
        // one at a time and in the order of the numbers
        if self.long.is_none() && self.link.unsent().is_none() && self.queue.first().is_none() {
            let mut b = [0; ss::MESSAGE];
            if let Some(n) = d.message(&mut b) {
                b[1] |= phone.number();
                self.long = Some((b, n));
            }
        }
        if d.over() && self.outcome.is_none() {
            // the network has not agreed yet: we no longer want it (GSM 04.08, 4.5.1.7)
            if !self.agreed {
                self.queue.push(phone.numbered(5, 0x23, &[]));
            }
            self.result(Outcome::Served, frame);
        }
    }
    /// What became of it if it ends now.
    pub fn cut(&self) -> Outcome {
        let unsure = self.short.as_ref().is_some_and(|s| s.given);
        if self.call.is_some() {
            return Outcome::Called;
        }
        if self.dialogue.is_some() {
            return Outcome::Served;
        }
        self.outcome.unwrap_or(if unsure { Outcome::Unsure } else { Outcome::Failed })
    }
    /// The relay message that came (`relay::parse_rp` reads it).
    pub fn arrived(&self) -> Option<Rp<'_>> {
        match relay::parse_cp(self.short.as_ref()?.came.as_ref()?.bytes())?.1 {
            Cp::Data(rp) => relay::parse_rp(rp),
            _ => None,
        }
    }
    /// Answer the message that came: taken, or refused with a cause (22 = no room, the network keeps it).
    pub fn take(&mut self, refuse: Option<u8>) {
        if let Some(s) = &mut self.short {
            let (ti, reference) = (s.from.0 ^ 8, s.from.1);
            s.out = match refuse {
                None => relay::acknowledge(ti, reference),
                Some(cause) => relay::refuse(ti, reference, cause),
            };
            s.came = None;
        }
    }
    /// Call once for every frame, before the block that starts in it is asked for.
    pub fn tick(&mut self, frame: u32) -> Step {
        let limit = match (&self.outcome, &self.short) {
            (Some(Outcome::Left), _) => FAREWELL,
            (Some(_), _) => RELEASE,
            (None, Some(_)) => SHORT,
            (None, None) => RESULT,
        };
        // a call and a dialogue have clocks of their own
        let calling = self.call.is_some_and(|c| !c.over()) || self.dialogue.as_ref().is_some_and(|d| !d.over());
        if self.health == 0 || !calling && since(self.began, frame) > limit {
            self.why = if self.health == 0 { 1 } else { 2 };
            return self.end();
        }
        if self.link.waiting() && since(self.sent, frame) >= ANSWER && self.link.timeout() == lapdm::Event::Failed {
            self.why = 3;
            return self.failed();
        }
        if let Some(s) = &mut self.short {
            if s.link.waiting() && since(s.sent, frame) >= ANSWER && s.link.timeout() == lapdm::Event::Failed {
                return self.end();
            }
        }
        Step::Nothing
    }
    /// The next block for the main channel, which starts in `frame`.
    pub fn block(&mut self, frame: u32) -> [u8; FRAME] {
        self.next(frame).unwrap_or_else(Link::idle)
    }
    /// The same; None = nothing to say, which leaves a traffic channel to the speech.
    pub fn next(&mut self, frame: u32) -> Option<[u8; FRAME]> {
        // it was numbered before whatever waits, except for the messages about the channel, which have no number
        let radio = self.queue.first().is_some_and(|m| m.bytes()[0] & 15 == 6);
        if let Some((b, n)) = self.long.as_ref().filter(|_| !radio) {
            if self.link.send(&b[..*n]) {
                self.long = None;
            }
        } else if self.queue.first().is_some_and(|m| self.link.send(m.bytes())) {
            self.queue.pop();
        }
        let waited = self.link.waiting();
        let f = self.link.next_frame();
        if self.link.waiting() && !waited {
            self.sent = frame;
        }
        // short messages wait until everything else is through; on a traffic channel they would go another way
        if f.is_none() && !self.link.waiting() && !self.channel.speech() {
            if let Some(s) = &mut self.short {
                s.feed();
                let waited = s.link.waiting();
                let f = s.link.next_frame();
                if s.link.waiting() && !waited {
                    s.sent = frame;
                }
                return f;
            }
        }
        f
    }
    /// A good block of the main channel.
    pub fn receive(&mut self, phone: &mut Phone, frame: u32, b: &[u8; FRAME]) -> Step {
        if let Some(s) = self.short.as_mut().filter(|_| b[0] >> 2 & 7 == 3) {
            return match s.receive(b) {
                Ok(Some(o)) if self.outcome.is_none() => self.result(o, frame),
                Ok(_) if s.came.is_some() => {
                    // maybe not the first on this connection: each has its own time
                    s.given = false;
                    (self.outcome, self.began) = (None, frame);
                    Step::Arrived
                }
                Ok(_) => Step::Nothing,
                // the network may close this link first and the channel after it
                Err(()) if self.outcome.is_some() => Step::Nothing,
                Err(()) => self.end(),
            };
        }
        match self.link.receive(b) {
            lapdm::Event::Message => {}
            e @ (lapdm::Event::Closed | lapdm::Event::Failed) => {
                self.why = if e == lapdm::Event::Closed { 4 } else { 5 };
                return self.failed();
            }
            // the network now releases the channel
            lapdm::Event::Connected if self.leaving => return self.result(Outcome::Left, frame),
            lapdm::Event::Connected => {
                self.before = None;
                return Step::Nothing;
            }
            lapdm::Event::Nothing => return Step::Nothing,
        }
        let m = self.link.message();
        match (m.first().map_or(0, |b| b & 15), m.get(1).copied().unwrap_or(0)) {
            (3, _) => {
                let mut m = [0; lapdm::MAX];
                let n = self.link.message().len();
                m[..n].copy_from_slice(self.link.message());
                self.about_a_call(phone, frame, &m[..n]);
                return Step::Nothing;
            }
            (0xb, _) => {
                match &mut self.dialogue {
                    Some(d) if !d.over() => d.receive(m),
                    d => {
                        if let Some(new) = Dialogue::offered(m) {
                            (*d, self.outcome, self.agreed) = (Some(new), None, true);
                        }
                    }
                }
                return Step::Nothing;
            }
            (6, 0x2e) => {
                return match rr::assignment(m) {
                    Ok(a) => Step::Assigned(a),
                    Err(cause) => {
                        self.refuse(cause);
                        Step::Nothing
                    }
                };
            }
            // to another cell: we cannot (GSM 04.08, 3.4.4.4)
            (6, 0x2b) => {
                self.queue.push(Message::new(&[&[6, 0x28, 1]]));
                return Step::Nothing;
            }
            (6, 0x10) => {
                let Some(&[a, b, c, mode]) = m.get(2..).and_then(|m| m.first_chunk()) else { return Step::Nothing };
                // the answer names the mode in use, changed or not
                if CARRIED.contains(&mode) && self.channel.speech() {
                    self.mode = mode;
                }
                self.queue.push(Message::new(&[&[6, 0x17, a, b, c, self.mode]]));
                return Step::Mode;
            }
            _ => {}
        }
        let (reply, event) = phone.receive(m);
        if let Some(m) = reply {
            self.queue.push(m);
        }
        match event {
            mm::Event::Nothing => Step::Nothing,
            mm::Event::Authenticate { key, random } => Step::Authenticate { key, random },
            mm::Event::Cipher(n) => {
                self.agreed(phone, frame);
                Step::Cipher(n)
            }
            mm::Event::Accepted => {
                self.agreed(phone, frame);
                Step::Nothing
            }
            mm::Event::Registered => self.result(Outcome::Registered, frame),
            mm::Event::Refused(cause) => {
                if let Some(c) = &mut self.call {
                    c.cut();
                }
                if let Some(d) = self.dialogue.as_mut().filter(|d| !d.over()) {
                    d.cut();
                    d.phase = ss::Phase::Refused(0);
                }
                self.result(Outcome::Refused(cause), frame)
            }
            mm::Event::Release(_) => {
                self.link.close();
                Step::Nothing
            }
        }
    }
    fn about_a_call(&mut self, phone: &mut Phone, frame: u32, m: &[u8]) {
        if self.call.is_some_and(|c| !c.over() || m[0] & 0xf0 == 0x80) {
            return self.with_call(phone, frame, |c, say| c.receive(m, say));
        }
        let queue = &mut self.queue;
        let mut say = |first: u8, kind: u8, rest: &[&[u8]]| queue.push(phone.numbered(first, kind, rest));
        match Call::offered(m, &mut say) {
            Some(c) => (self.call, self.outcome) = (Some(c), None),
            None => Call::refuse(m, &mut say),
        }
    }
    /// The network takes the connection (ciphering says so too): our number, code or short message may go.
    fn agreed(&mut self, phone: &mut Phone, frame: u32) {
        self.with_call(phone, frame, |c, say| c.start(say));
        self.agreed = true;
        if let Some(d) = &mut self.dialogue {
            d.start();
        }
        if let Some(s) = self.short.as_mut().filter(|s| s.out.is_some() && !s.link.is_up()) {
            s.open = true;
        }
    }
    fn result(&mut self, o: Outcome, frame: u32) -> Step {
        (self.outcome, self.began) = (Some(o), frame);
        Step::Nothing
    }
    /// The card's answer to `Step::Authenticate`.
    pub fn authenticated(&mut self, phone: &mut Phone, key: u8, answer: [u8; 4]) {
        self.queue.push(phone.authenticated(key, answer));
    }
    /// A block of the slow channel, None = a bad one. Its first two bytes order the power and the timing advance.
    pub fn slow(&mut self, b: Option<&[u8; 23]>) {
        match b {
            Some(b) => {
                self.health = (self.health + 2).min(self.patience);
                self.power = Some(b[0] & 31);
                if b[1] < 64 {
                    self.channel.advance = b[1];
                }
            }
            None => self.health = self.health.saturating_sub(1),
        }
    }
    /// The block we send there: power and timing in use, then how well we hear the cell (level 0-63, quality 0-7,
    /// 0 = best; None = not measured). Neighbour cells are not reported.
    pub fn report(&self, power: u8, heard: Option<(u8, u8)>) -> [u8; 23] {
        let mut b = [0; 23];
        let (level, quality) = heard.unwrap_or((0, 0));
        let level = level.min(63);
        let quality = quality & 7;
        b[..7].copy_from_slice(&[power & 31, self.channel.advance, 1, 3, 18 << 2 | 1, 6, 0x15]);
        b[7] = level;
        b[8] = (heard.is_none() as u8) << 6 | level;
        // neighbours: 7 = no information
        b[9] = quality << 4 | quality << 1 | 1;
        b[10] = 0xc0;
        b
    }
}

/// What to do after a try.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    /// Registered; report again after so many seconds.
    Rest(Option<u32>),
    /// Try again after so many seconds.
    Again(u32),
    /// Not in this area, not in this network, not with this card until the phone is switched on again.
    OtherArea,
    OtherNetwork,
    Never,
}

#[derive(Default)]
pub struct Tries(u8);

impl Tries {
    pub fn next(&mut self, o: Outcome, access: &Access) -> Next {
        let next = match o {
            Outcome::Registered | Outcome::Sent | Outcome::Unsure | Outcome::Received | Outcome::Left | Outcome::Called | Outcome::Served => Next::Rest(access.again),
            Outcome::Refused(2 | 3 | 6) => Next::Never,
            Outcome::Refused(11) => Next::OtherNetwork,
            Outcome::Refused(12 | 13 | 15) => Next::OtherArea,
            Outcome::Refused(_) | Outcome::Failed => {
                self.0 += 1;
                if self.0 < 4 {
                    return Next::Again(15);
                }
                // then as rarely as the periodic report; an hour when the cell wants none (our choice)
                Next::Again(access.again.unwrap_or(3600))
            }
        };
        self.0 = 0;
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bcd::Digits;
    use crate::channel::Use;
    use crate::mm::Reason;

    fn type3(slots: u8, rach: [u8; 3]) -> [u8; 23] {
        let mut b = [0x2b; 23];
        b[..3].copy_from_slice(&[0x49, 6, 0x1b]);
        b[10..16].copy_from_slice(&[slots, 3, 10, 0x05, 0x65, 0x48]);
        b[16..19].copy_from_slice(&rach);
        b
    }
    fn access() -> Access {
        Access::from_type3(&type3(1, [0x80 | 2 << 2, 0, 0])).unwrap()
    }
    fn phone() -> Phone {
        Phone::new(Digits::new("001010123456789").unwrap())
    }
    struct Dice(u32);
    impl Dice {
        fn roll(&mut self) -> u16 {
            self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (self.0 >> 16) as u16
        }
    }

    #[test]
    fn reads_the_demands_of_a_cell() {
        let a = access();
        assert_eq!((a.tries, a.spread, a.barred, a.closed, a.combined, a.fine), (5, 5, false, 0, true, true));
        assert_eq!((a.power, a.weakest, a.patience, a.again), (5, 8, 24, Some(3600)));
        let a = Access::from_type3(&type3(0, [2, 0, 0])).unwrap();
        assert!(!a.allows(1) && !a.combined);
        let a = Access::from_type3(&type3(0, [0, 0x04, 0x08])).unwrap();
        assert!(a.allows(1) && !a.allows(1 << 3) && a.allows(1 << 3 | 1 << 11));
    }

    #[test]
    fn requests_keep_their_distance_and_end() {
        let mut dice = Dice(1);
        let mut r = Request::new(access(), Why::Register, dice.roll());
        let mut at = std::vec::Vec::new();
        let mut f = 1000;
        loop {
            match r.frame(f, dice.roll()) {
                Ask::Send(b) => {
                    assert!(b < 16 && matches!(f % 51, 4 | 5 | 14..=36 | 45 | 46));
                    at.push(f);
                }
                Ask::Quiet => {}
                Ask::Failed => break,
            }
            f += 1;
        }
        assert_eq!(at.len(), 5);
        // 58 slots at 27 in 51 frames
        assert!(at.windows(2).all(|w| w[1] - w[0] >= 102), "{at:?}");
        assert!(f - at[4] < 1083);
    }

    #[test]
    fn says_goodbye_once() {
        let (mut p, a) = (phone(), access());
        assert!(!a.farewell && Access::from_type3(&type3(0x41, [0; 3])).unwrap().farewell);
        let c = Channel { kind: 8, ..Default::default() };
        let mut k = Connection::leave(c, &a, &p.leaving(), 0);
        let mut cell = Cell::default();
        cell.hear(&k.block(15));
        assert_eq!(cell.heard[0][..2], [5, 1]);
        assert_eq!(k.receive(&mut p, 40, &cell.say().unwrap()), Step::Nothing);
        // the network lets the channel go without a word, or closes the link
        assert_eq!(k.tick(40 + FAREWELL), Step::Nothing);
        assert_eq!(k.tick(41 + FAREWELL), Step::Done(Outcome::Left));
    }

    #[test]
    fn what_a_refusal_means() {
        let (a, mut t) = (access(), Tries::default());
        assert_eq!([Outcome::Failed, Outcome::Refused(17), Outcome::Failed, Outcome::Failed].map(|o| t.next(o, &a)), [
            Next::Again(15),
            Next::Again(15),
            Next::Again(15),
            Next::Again(3600)
        ]);
        assert_eq!([2, 11, 13].map(|c| t.next(Outcome::Refused(c), &a)), [Next::Never, Next::OtherNetwork, Next::OtherArea]);
        assert_eq!(t.next(Outcome::Registered, &a), Next::Rest(Some(3600)));
    }

    #[test]
    fn a_silent_cell_ends_the_connection() {
        let mut p = phone();
        let c = Channel { kind: 8, ..Default::default() };
        let mut k = Connection::new(c, &access(), &p.location_update(Reason::Moved), 0);
        let end = (0..9000).find(|&f| {
            let s = k.tick(f);
            if c.up(f) == Some((Use::Main, 0)) {
                k.block(f);
            }
            s == Step::Done(Outcome::Failed)
        });
        // the opening frame and five repeats
        assert_eq!(end, Some(15 + 6 * 51));
        let mut k = Connection::new(c, &access(), &p.location_update(Reason::Moved), 0);
        (0..23).for_each(|_| k.slow(None));
        assert_eq!(k.tick(1), Step::Nothing);
        k.slow(None);
        assert_eq!(k.tick(1), Step::Done(Outcome::Failed));
    }

    #[test]
    fn reports_on_the_slow_channel() {
        let c = Channel { kind: 8, advance: 3, ..Default::default() };
        let mut k = Connection::new(c, &access(), &phone().location_update(Reason::Moved), 0);
        k.slow(Some(&core::array::from_fn(|i| [7, 9].get(i).copied().unwrap_or(0))));
        assert_eq!((k.power, k.channel.advance), (Some(7), 9));
        assert_eq!(k.report(7, Some((40, 1)))[..11], [7, 9, 1, 3, 0x49, 6, 0x15, 40, 40, 0x13, 0xc0]);
        assert_eq!(k.report(7, None)[8], 0x40);
    }

    /// A cell that does its part of one registration, over blocks that may get lost.
    #[derive(Default)]
    struct Cell {
        sapi: u8,
        /// It opens the link itself.
        dial: bool,
        part: std::vec::Vec<u8>,
        script: std::vec::Vec<std::vec::Vec<u8>>,
        vs: u8,
        vr: u8,
        out: Option<[u8; FRAME]>,
        /// Our numbered frame that is not acknowledged.
        open: Option<[u8; FRAME]>,
        heard: std::vec::Vec<std::vec::Vec<u8>>,
        closed: bool,
        /// Messages to hear before it says the next one.
        due: usize,
        /// What is left of a message longer than a frame.
        rest: std::vec::Vec<u8>,
    }
    impl Cell {
        fn hear(&mut self, f: &[u8; FRAME]) {
            let (control, info) = (f[1], &f[3..3 + (f[2] >> 2) as usize]);
            let mut o = [0x2b; FRAME];
            let answer = self.sapi << 2 | 1;
            match control {
                0x73 => {
                    self.dial = false;
                    return;
                }
                0x3f => {
                    // the opening frame, also when it is repeated
                    (o[0], o[1], o[2]) = (answer, 0x73, f[2]);
                    o[3..3 + info.len()].copy_from_slice(info);
                    if self.heard.is_empty() {
                        self.heard.push(info.to_vec());
                    }
                    self.out = Some(o);
                    return;
                }
                0x53 => {
                    self.closed = true;
                    (o[0], o[1], o[2]) = (answer, 0x73, 1);
                    self.out = Some(o);
                    return;
                }
                0x03 => return,
                _ => {}
            }
            if control >> 5 == (self.vs + 1) & 7 && self.open.is_some() {
                self.vs = (self.vs + 1) & 7;
                self.open = None;
            }
            if control & 1 == 0 {
                if control >> 1 & 7 == self.vr {
                    self.vr = (self.vr + 1) & 7;
                    self.part.extend(info);
                    if f[2] & 2 == 0 {
                        self.heard.push(core::mem::take(&mut self.part));
                    }
                }
                (o[0], o[1], o[2]) = (answer, self.vr << 5 | control & 0x10 | 1, 1);

                self.out = Some(o);
            }
        }
        fn say(&mut self) -> Option<[u8; FRAME]> {
            if self.dial {
                let mut o = [0x2b; FRAME];
                (o[0], o[1], o[2]) = (self.sapi << 2 | 3, 0x3f, 1);
                return Some(o);
            }
            if let Some(o) = self.out.take() {
                return Some(o);
            }
            if let Some(o) = &mut self.open {
                o[1] = self.vr << 5 | 0x10 | self.vs << 1;
                return Some(*o);
            }
            if self.rest.is_empty() {
                if self.heard.len() < self.due || self.script.is_empty() {
                    return None;
                }
                self.rest = self.script.remove(0);
                // all but a refusal, an acknowledgement, a plain yes and the end of a code want a reply
                self.due += !matches!(self.rest[1], 4 | 0x21 | 0x2a) as usize;
                // ours comes by itself after the cipher
                self.due += (self.rest[0] == 6 && self.script.first().is_some_and(|n| n[0] & 15 == 0xb)) as usize;
            }
            let m: std::vec::Vec<u8> = self.rest.drain(..self.rest.len().min(20)).collect();
            let more = (!self.rest.is_empty() as u8) << 1;
            let mut o = [0x2b; FRAME];
            (o[0], o[1], o[2]) = (self.sapi << 2 | 3, self.vr << 5 | self.vs << 1, (m.len() as u8) << 2 | more | 1);
            o[3..3 + m.len()].copy_from_slice(&m);
            self.open = Some(o);
            Some(o)
        }
    }

    /// From the first request to the release; `lost` in 100 blocks do not arrive.
    fn run(seed: u32, kind: u8, lost: u16, last: &[&[u8]]) -> (Outcome, Phone, Cell, Option<u8>) {
        let (mut dice, mut p, a) = (Dice(seed), phone(), access());
        let mut challenge = std::vec![5, 0x12, 2];
        challenge.extend([7; 16]);
        let mut script = std::vec![challenge, std::vec![6, 0x35, 0x01]];
        script.extend(last.iter().map(|m| m.to_vec()));
        script.push(std::vec![6, 0x0d, 0]);
        let mut cell =
            Cell { script, due: 1, ..Default::default() };
        let mut ask = Request::new(a, Why::Register, dice.roll());
        // near the end of the frame numbers, so that they start again meanwhile
        let mut f = HYPERFRAME - 200;
        let channel = loop {
            if let Ask::Send(byte) = ask.frame(f, dice.roll()) {
                let [x, y, z] = rr::reference(byte, f);
                let mut b = [0x2b; 23];
                b[..12].copy_from_slice(&[0x2d, 6, 0x3f, 0, kind << 3 | 1, 0x63, 0x64, x, y, z, 5, 0]);
                match ask.answer(&b) {
                    Some(Answer::Channel(c)) => break c,
                    other => panic!("{other:?}"),
                }
            }
            f = (f + 1) % HYPERFRAME;
        };
        let mut k = Connection::new(channel, &a, &p.location_update(Reason::SwitchedOn), f);
        let mut cipher = None;
        let (mut down, mut up) = (None, None);
        loop {
            f = (f + 1) % HYPERFRAME;
            if let Step::Done(o) = k.tick(f) {
                return (o, p, cell, cipher);
            }
            if channel.up(f) == Some((Use::Main, 0)) {
                up = Some(k.block(f));
            }
            if channel.down(f) == Some((Use::Main, 0)) {
                down = cell.say();
            }
            if channel.up(f) == Some((Use::Main, 3)) {
                up.take().filter(|_| dice.roll() % 100 >= lost).iter().for_each(|b| cell.hear(b));
            }
            if channel.down(f) != Some((Use::Main, 3)) {
                continue;
            }
            let Some(b) = down.take().filter(|_| dice.roll() % 100 >= lost) else { continue };
            match k.receive(&mut p, f, &b) {
                Step::Nothing | Step::Arrived => {}
                Step::Authenticate { key, random } => {
                    assert_eq!((key, random), (2, [7; 16]));
                    k.authenticated(&mut p, key, [1, 2, 3, 4]);
                }
                Step::Cipher(n) => cipher = n,
                Step::Done(o) => return (o, p, cell, cipher),
                other => panic!("{other:?}"),
            }
        }
    }
    const ACCEPT: &[u8] = &[5, 2, 0, 0xf1, 0x10, 0, 1, 0x17, 5, 0xf4, 9, 8, 7, 6];

    #[test]
    fn registers_on_every_kind_of_channel() {
        for kind in 4..16 {
            let (o, p, cell, cipher) = run(kind as u32, kind, 0, &[ACCEPT]);
            assert_eq!((o, cipher, p.key, p.temporary), (Outcome::Registered, Some(1), 2, Some([9, 8, 7, 6])));
            assert!(cell.closed && cell.script.is_empty());
            let kinds: std::vec::Vec<_> = cell.heard.iter().map(|m| (m[0], m[1] & 0x3f)).collect();
            assert_eq!(kinds, [(5, 8), (5, 0x14), (6, 0x32), (5, 0x1b)]);
        }
    }

    #[test]
    fn registers_over_a_bad_radio_path() {
        let good = (0..200).filter(|&seed| run(seed, 8 + seed as u8 % 8, 20, &[ACCEPT]).0 == Outcome::Registered).count();
        assert!(good >= 195, "{good} of 200");
    }

    #[test]
    fn a_refusal_comes_through() {
        let (o, p, cell, _) = run(3, 9, 0, &[&[5, 4, 13]]);
        assert_eq!((o, p.temporary, p.key), (Outcome::Refused(13), None, 7));
        assert!(cell.closed);
    }

    /// A connection for short messages: `agree` is what the cell says to our first message, `short` its side of the
    /// message link, which it opens itself when we are paged. Our own message is a long one.
    fn exchange(seed: u32, lost: u16, agree: &[u8], short: &[&[u8]], paged: bool, refuse: Option<u8>) -> (Outcome, Cell, Cell) {
        let (mut dice, mut p) = (Dice(seed), phone());
        let mut cell = Cell { script: std::vec![agree.to_vec()], due: 1, ..Default::default() };
        let script = short.iter().map(|m| m.to_vec()).collect();
        let mut other = Cell { sapi: 3, dial: paged, script, due: if paged { 0 } else { 2 }, ..Default::default() };
        let first = if paged { p.paging_answer() } else { p.short_message() };
        let centre = crate::tpdu::Address::new("+10000000001").unwrap();
        let out = (!paged).then(|| (relay::send(0, 7, &centre, &[0x55; 100]).unwrap(), 7));
        let channel = Channel { kind: 8 + seed as u8 % 8, ..Default::default() };
        let mut k = Connection::short(channel, &access(), &first, 0, out);
        let (mut down, mut up, mut released) = (None, None, false);
        for f in 1.. {
            if let Step::Done(o) = k.tick(f) {
                return (o, cell, other);
            }
            if !released && other.script.is_empty() && other.open.is_none() && other.heard.len() >= other.due && !short.is_empty() {
                released = true;
                cell.script.push(std::vec![6, 0x0d, 0]);
            }
            if channel.up(f) == Some((Use::Main, 0)) {
                up = Some(k.block(f));
            }
            if channel.down(f) == Some((Use::Main, 0)) {
                // the message link only after the first messages are through
                down = cell.say().or_else(|| if cell.script.is_empty() || !paged { other.say() } else { None });
            }
            if channel.up(f) == Some((Use::Main, 3)) {
                for b in up.take().iter().filter(|_| dice.roll() % 100 >= lost) {
                    if b[0] >> 2 & 7 == 3 { other.hear(b) } else { cell.hear(b) }
                }
            }
            if channel.down(f) != Some((Use::Main, 3)) {
                continue;
            }
            let Some(b) = down.take().filter(|_| dice.roll() % 100 >= lost) else { continue };
            match k.receive(&mut p, f, &b) {
                Step::Done(o) => return (o, cell, other),
                Step::Arrived => {
                    match k.arrived() {
                        Some(Rp::Data { reference: 5, tpdu: [1, 2, 3], .. }) => {}
                        o => panic!("{o:?}"),
                    }
                    k.take(refuse);
                }
                _ => {}
            }
        }
        unreachable!()
    }
    /// The cell's side of a call out: agreed, proceeding, a traffic channel, and after the move ringing, taken, ended.
    /// `works` = the new channel does.
    fn call(seed: u32, lost: u16, works: bool) -> (Connection, Cell) {
        use crate::cc::Phase;
        let (mut dice, mut p) = (Dice(seed), phone());
        let mut cell = Cell { script: std::vec![CIPHER.to_vec(), std::vec![0x83, 2]], due: 1, ..Default::default() };
        let first = p.call();
        let to = Call::to(crate::tpdu::Address::new("100").unwrap());
        let mut k = Connection::call(Channel { kind: 9, ..Default::default() }, &access(), &first, 0, to);
        let (mut down, mut up, mut moves) = (None, None, 0);
        let order = [6, 0x2e, 0x0a, 0x63, 0x64, 7, 0x63, 1];
        for f in 1.. {
            k.clock(&mut p, f);
            match k.tick(f) {
                Step::Done(_) => return (k, cell),
                Step::Back => (down, up) = (None, None),
                _ => {}
            }
            let phase = k.call.unwrap().phase;
            // an order wants no reply on this channel, and none after a refused one
            if phase == Phase::Proceeding && moves == 0 && cell.script.is_empty() && cell.open.is_none() {
                moves = 1;
                (cell.due, cell.script) = (0, std::vec![order.to_vec()]);
            }
            if phase == Phase::Active && f % 4000 == 0 {
                k.with_call(&mut p, f, |c, say| c.hang_up(say));
            }
            let main = |u: Option<(Use, u8)>, part| u == Some((if k.channel.speech() { Use::Speech } else { Use::Main }, part));
            let (starts, ends) = (main(k.channel.up(f), 0), main(k.channel.up(f), 3));
            let (first, last) = (main(k.channel.down(f), 0), main(k.channel.down(f), 3));
            let there = works || !k.channel.speech();
            if starts {
                up = k.next(f);
            }
            if first && there {
                down = cell.say();
            }
            if ends && there {
                up.take().filter(|_| dice.roll() % 100 >= lost).iter().for_each(|b| cell.hear(b));
            }
            if last {
                let Some(b) = down.take().filter(|_| dice.roll() % 100 >= lost) else { continue };
                match k.receive(&mut p, f, &b) {
                    Step::Done(_) => return (k, cell),
                    Step::Assigned(a) => {
                        k.moved(&a);
                        (down, up) = (None, None);
                        let mut script = std::vec![std::vec![0x83, 1], std::vec![0x83, 7], std::vec![0x83, 0x2d], std::vec![6, 0x0d, 0]];
                        if !works {
                            script = std::vec![std::vec![0x83, 0x2a, 8, 2, 0xe0, 0x80 | 47], std::vec![6, 0x0d, 0]];
                        }
                        let heard = core::mem::take(&mut cell.heard);
                        // it waits for: complete; nothing more; our "taken"; our end and the last word
                        cell = Cell { script, heard, ..Default::default() };
                        cell.due = cell.heard.len() + 1;
                    }
                    _ => {}
                }
                if k.call.unwrap().phase == Phase::Ringing && cell.script.len() == 3 {
                    cell.due = cell.heard.len();
                }
                if k.call.unwrap().phase == Phase::Active && cell.script.len() == 2 {
                    cell.due = cell.due.max(cell.heard.iter().position(|m| m[1] & 0x3f == 0x25).map_or(usize::MAX, |i| i + 1));
                }
                if k.call.unwrap().phase == Phase::Ending {
                    cell.due = cell.heard.len();
                }
            }
        }
        unreachable!()
    }

    #[test]
    fn a_call_goes_to_its_own_channel_and_ends() {
        use crate::cc::NORMAL;
        let (k, cell) = call(1, 0, true);
        let kinds: std::vec::Vec<_> = cell.heard.iter().map(|m| (m[0], m[1] & 0x3f)).collect();
        assert_eq!(kinds, [(5, 0x24), (6, 0x32), (3, 5), (6, 0x29), (3, 0x0f), (3, 0x25), (3, 0x2a)]);
        assert!(cell.closed && k.channel.speech() && k.mode == 1);
        assert_eq!((k.cut(), k.call.unwrap().cause), (Outcome::Called, NORMAL));
        // numbered in turn, whatever the protocol
        let numbers: std::vec::Vec<_> = cell.heard.iter().filter(|m| m[0] != 6).map(|m| m[1] >> 6).collect();
        assert_eq!(numbers, [0, 1, 0, 1, 0]);
    }

    /// The cell's side of a code: the menu `ask`, our answer "2", the last text; `lost` in 100 blocks do not arrive.
    fn code(seed: u32, lost: u16) -> (Connection, Cell) {
        use crate::ss::Phase;
        let (mut dice, mut p) = (Dice(seed), phone());
        let ask = [0x8b, 0x3a, 0x11, 0xa1, 0x0f, 2, 1, 7, 2, 1, 60, 0x30, 7, 4, 1, 0x0f, 4, 2, 0x31, 0x1a].to_vec();
        let mut end = std::vec![0x8b, 0x2a, 0x1c, 0x49, 0xa2, 0x47, 2, 1, 1, 0x30, 0x42, 2, 1, 59, 0x30, 0x3d, 4, 1, 0x48, 4, 0x38];
        "Баланс 12.50 грн, до 24.12.26".encode_utf16().take(28).for_each(|u| end.extend(u.to_be_bytes()));
        let script = std::vec![CIPHER.to_vec(), ask, end, std::vec![6, 0x0d, 0]];
        let mut cell = Cell { script, due: 1, ..Default::default() };
        let first = p.services();
        let c = Channel { kind: 9, ..Default::default() };
        let mut k = Connection::services(c, &access(), &first, 0, Dialogue::new("*111*22222222222222222222222222#").unwrap());
        let (mut down, mut up) = (None, None);
        for f in 1.. {
            k.clock(&mut p, f);
            if let Step::Done(_) = k.tick(f) {
                return (k, cell);
            }
            let d = k.dialogue.as_mut().unwrap();
            if d.phase == Phase::Menu {
                // the user thinks longer than any clock of a connection
                assert!(f < frames(60_000) || d.answer("2"));
            }
            let main = |u: Option<(Use, u8)>, part| u == Some((Use::Main, part));
            if main(c.up(f), 0) {
                up = k.next(f);
            }
            if main(c.down(f), 0) {
                down = cell.say();
            }
            if main(c.up(f), 3) {
                up.take().filter(|_| dice.roll() % 100 >= lost).iter().for_each(|b| cell.hear(b));
            }
            if main(c.down(f), 3) {
                let Some(b) = down.take().filter(|_| dice.roll() % 100 >= lost) else { continue };
                if let Step::Done(_) = k.receive(&mut p, f, &b) {
                    return (k, cell);
                }
            }
        }
        unreachable!()
    }

    #[test]
    fn a_code_goes_out_and_a_menu_is_answered() {
        for (seed, lost) in [(1, 0), (2, 10), (3, 25)] {
            let (k, cell) = code(seed, lost);
            let kinds: std::vec::Vec<_> = cell.heard.iter().map(|m| (m[0], m[1] & 0x3f, m[1] >> 6)).collect();
            assert_eq!(kinds, [(5, 0x24, 0), (6, 0x32, 0), (0x0b, 0x3b, 1), (0x0b, 0x3a, 0)], "{seed}");
            // longer than the messages of the queue
            assert!(cell.heard[2].len() > 40 && cell.heard[2].ends_with(&[0x7f, 1, 0]));
            let mut text = std::string::String::new();
            k.dialogue.as_ref().unwrap().text(&mut |c| text.push(c));
            assert_eq!((k.cut(), k.dialogue.unwrap().phase, &text[..]), (Outcome::Served, ss::Phase::Done, "Баланс 12.50 грн, до 24.12.2"));
        }
    }

    #[test]
    fn a_code_is_given_up_or_refused() {
        let (mut p, a, c) = (phone(), access(), Channel { kind: 8, ..Default::default() });
        let mut open = |p: &mut Phone| {
            let mut k = Connection::services(c, &a, &p.services(), 0, Dialogue::new("*111#").unwrap());
            let mut cell = Cell::default();
            cell.hear(&k.block(15));
            k.receive(p, 40, &cell.say().unwrap());
            (k, cell)
        };
        let (mut k, mut cell) = open(&mut p);
        k.dialogue.as_mut().unwrap().stop();
        k.clock(&mut p, 41);
        cell.hear(&k.block(66));
        assert_eq!(cell.heard[1], [5, 0x23 | 0x40]);
        assert_eq!(k.tick(42 + RELEASE), Step::Done(Outcome::Served));
        let (mut k, mut cell) = open(&mut p);
        cell.script = std::vec![std::vec![5, 0x22, 32]];
        k.receive(&mut p, 80, &cell.say().unwrap());
        assert_eq!(k.dialogue.as_ref().unwrap().phase, ss::Phase::Refused(0));
        assert_eq!(k.cut(), Outcome::Served);
    }

    #[test]
    fn a_dead_new_channel_leads_back() {
        let (k, cell) = call(1, 0, false);
        assert!(!k.channel.speech());
        assert!(cell.heard.iter().any(|m| m[..] == [6, 0x2f, 1]) && !cell.heard.iter().any(|m| m[..2] == COMPLETE));
        assert_eq!(k.call.unwrap().cause, 47);
    }

    #[test]
    fn a_call_comes_in_and_a_mode_changes() {
        let mut p = phone();
        let mut k = Connection::short(Channel { kind: 1, ..Default::default() }, &access(), &p.paging_answer(), 0, None);
        let mut cell = Cell { due: 1, script: std::vec![std::vec![0x13, 5, 4, 1, 0xa0], std::vec![6, 0x10, 1, 2, 3, 0x21], std::vec![6, 0x2b]], ..Default::default() };
        let mut answered = false;
        for f in 1..2000 {
            k.clock(&mut p, f);
            assert_eq!(k.tick(f), Step::Nothing);
            if k.channel.up(f) == Some((Use::Speech, 0)) {
                k.next(f).iter().for_each(|b| cell.hear(b));
                if let Some(b) = cell.say() {
                    k.receive(&mut p, f, &b);
                }
                if k.call.is_some() && !answered {
                    answered = true;
                    k.with_call(&mut p, f, |c, say| c.answer(say));
                }
            }
        }
        let heard: std::vec::Vec<_> = cell.heard[1..].iter().map(|m| (m[0], m[1] & 0x3f)).collect();
        assert_eq!(heard, [(0x93, 8), (0x93, 1), (0x93, 7), (6, 0x17), (6, 0x28)]);
        assert_eq!(k.mode, 0x21);
    }

    const AGREE: &[u8] = &[5, 0x21];
    const CIPHER: &[u8] = &[6, 0x35, 1];
    const TAKEN: [&[u8]; 2] = [&[0x89, 4], &[0x89, 1, 2, 3, 7]];
    /// CP-DATA with RP-DATA 5 in the cell's transaction 1, then its CP-ACK.
    const THEIRS: [&[u8]; 2] = [&[0x19, 1, 10, 1, 5, 2, 0x91, 0x10, 0, 3, 1, 2, 3], &[0x19, 4]];

    #[test]
    fn asks_for_a_channel_for_a_short_message() {
        assert_eq!((request_byte(Why::Short, true, 0xff), request_byte(Why::Short, false, 0)), (0x1f, 0xe0));
        let m = phone().short_message();
        assert_eq!(m.bytes(), [5, 0x24, 0x74, 3, 0x33, 0x18, 0, 8, 0x09, 0x10, 0x10, 0x10, 0x32, 0x54, 0x76, 0x98]);
    }

    #[test]
    fn a_short_message_goes_out_once() {
        for agree in [AGREE, CIPHER] {
            for seed in 0..8 {
                let (o, cell, other) = exchange(seed, 0, agree, &TAKEN, false, None);
                assert_eq!(o, Outcome::Sent);
                assert!(cell.closed);
                assert_eq!(other.heard.len(), 3);
                assert_eq!((&other.heard[1][..2], other.heard[1].len(), &other.heard[2][..]), (&[9, 1][..], 3 + 3 + 8 + 1 + 100, &[9, 4][..]));
            }
        }
    }

    #[test]
    fn a_short_message_over_a_bad_radio_path() {
        let mut good = 0;
        for seed in 0..200 {
            let (o, _, other) = exchange(seed, 20, CIPHER, &TAKEN, false, None);
            assert!(other.heard.iter().filter(|m| m.get(1) == Some(&1)).count() <= 1);
            good += (o == Outcome::Sent) as u32;
        }
        assert!(good >= 190, "{good} of 200");
    }

    #[test]
    fn refused_or_unknown() {
        let no: &[u8] = &[0x89, 1, 4, 5, 7, 1, 38];
        assert_eq!(exchange(1, 0, AGREE, &[&[0x89, 4], no], false, None).0, Outcome::Refused(38));
        // the network does not take the service at all: nothing went out
        let (o, _, other) = exchange(1, 0, &[5, 0x22, 4], &[], false, None);
        assert_eq!((o, other.heard.len()), (Outcome::Refused(4), 0));
        // it takes the message and falls silent
        assert_eq!(exchange(1, 0, AGREE, &[], false, None).0, Outcome::Unsure);
    }

    #[test]
    fn several_short_messages_come_in_on_one_connection() {
        let second = [0x29, 1, 10, 1, 5, 2, 0x91, 0x10, 0, 3, 1, 2, 3];
        let (o, _, other) = exchange(2, 0, CIPHER, &[THEIRS[0], THEIRS[1], &second, &[0x29, 4]], true, None);
        assert_eq!(o, Outcome::Received);
        assert_eq!(other.heard, [&[0x99, 4][..], &[0x99, 1, 2, 2, 5], &[0xa9, 4], &[0xa9, 1, 2, 2, 5]]);
    }
    #[test]
    fn a_short_message_comes_in() {
        for (refuse, answer) in [(None, &[0x99, 1, 2, 2, 5][..]), (Some(22), &[0x99, 1, 4, 4, 5, 1, 22])] {
            let (o, _, other) = exchange(2, 0, CIPHER, &THEIRS, true, refuse);
            assert_eq!(o, Outcome::Received);
            assert_eq!(other.heard, [&[0x99, 4][..], answer]);
        }
        let good = (0..200).filter(|&s| exchange(s, 20, CIPHER, &THEIRS, true, None).0 == Outcome::Received).count();
        assert!(good >= 190, "{good} of 200");
    }
}
