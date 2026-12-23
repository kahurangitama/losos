//! Data link between phone and network on a signalling channel (GSM 04.06): frames of 23 bytes, one outstanding at a time,
//! long messages in parts. The caller moves the frames and keeps the clock.

pub const FRAME: usize = 23;
/// Bytes of a message in one frame.
const PART: usize = FRAME - 3;
/// Longest message.
pub const MAX: usize = 251;
const FILL: u8 = 0x2b;

const SABM: u8 = 0x2f;
const DM: u8 = 0x0f;
const DISC: u8 = 0x43;
const UA: u8 = 0x63;
const UI: u8 = 0x03;
/// Poll or final bit.
const POLL: u8 = 0x10;
const RR: u8 = 0x01;
const REJ: u8 = 0x09;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum State {
    #[default]
    Idle,
    Connecting,
    Up,
    Closing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Nothing,
    Connected,
    /// A whole message is in `Link::message`.
    Message,
    Closed,
    /// No answer, a refusal, another phone won the channel, or the other side broke the protocol. The link is idle.
    Failed,
}

pub struct Link {
    /// Service: 0 = signalling, 3 = short messages.
    sapi: u8,
    state: State,
    /// Next number to send and to receive.
    vs: u8,
    vr: u8,
    out: [u8; MAX],
    out_len: usize,
    /// Start of the part not yet acknowledged.
    at: usize,
    /// The current command or part has to go out (again), was sent and not answered, and how often it was repeated.
    due: bool,
    waiting: bool,
    repeats: u8,
    /// The network cannot take more now.
    busy: bool,
    /// Answer to send before anything else.
    answer: Option<[u8; FRAME]>,
    input: [u8; MAX],
    in_len: usize,
    in_done: bool,
}

fn frame(sapi: u8, command: bool, control: u8, info: &[u8], more: bool) -> [u8; FRAME] {
    let mut f = [FILL; FRAME];
    // commands of the phone have the C/R bit clear, its answers have it set
    f[0] = sapi << 2 | if command { 1 } else { 3 };
    f[1] = control;
    f[2] = (info.len() as u8) << 2 | (more as u8) << 1 | 1;
    f[3..3 + info.len()].copy_from_slice(info);
    f
}

impl Link {
    pub fn new(sapi: u8) -> Self {
        Self {
            sapi,
            state: State::Idle,
            vs: 0,
            vr: 0,
            out: [0; MAX],
            out_len: 0,
            at: 0,
            due: false,
            waiting: false,
            repeats: 0,
            busy: false,
            answer: None,
            input: [0; MAX],
            in_len: 0,
            in_done: false,
        }
    }
    fn reset(&mut self, state: State) {
        self.state = state;
        (self.vs, self.vr, self.at, self.out_len, self.in_len) = (0, 0, 0, 0, 0);
        (self.due, self.waiting, self.repeats, self.busy, self.in_done) = (false, false, 0, false, false);
    }
    fn fail(&mut self) -> Event {
        self.reset(State::Idle);
        Event::Failed
    }

    /// Open the link with its first message, which the network repeats so that only one of several phones goes on.
    /// It must fit one frame.
    pub fn connect(&mut self, message: &[u8]) -> bool {
        if self.state != State::Idle || message.len() > PART {
            return false;
        }
        self.reset(State::Connecting);
        self.out[..message.len()].copy_from_slice(message);
        self.out_len = message.len();
        self.due = true;
        true
    }
    /// Queue a message; false while another is on its way or the link is not up.
    pub fn send(&mut self, message: &[u8]) -> bool {
        if self.state != State::Up || self.out_len != 0 || message.is_empty() || message.len() > MAX {
            return false;
        }
        self.out[..message.len()].copy_from_slice(message);
        (self.out_len, self.at, self.due) = (message.len(), 0, true);
        true
    }
    pub fn close(&mut self) {
        if self.state != State::Idle {
            self.reset(State::Closing);
            self.due = true;
        }
    }
    /// The message the network has not acknowledged as a whole.
    pub fn unsent(&self) -> Option<&[u8]> {
        (self.state == State::Up && self.out_len > 0).then(|| &self.out[..self.out_len])
    }
    /// The last whole message received.
    pub fn message(&self) -> &[u8] {
        &self.input[..self.in_len]
    }
    /// Whether an answer is due; the caller runs the clock (T200) while this holds.
    pub fn waiting(&self) -> bool {
        self.waiting
    }
    pub fn is_up(&self) -> bool {
        self.state == State::Up
    }

    /// The frame for the next block of the channel; None = nothing to say (send `idle`).
    pub fn next_frame(&mut self) -> Option<[u8; FRAME]> {
        let ready = self.due && !(self.busy && self.state == State::Up);
        // a message carries a plain acknowledgement along
        let carried = |f: &[u8; FRAME]| ready && self.state == State::Up && f[1] & 0x1f == RR;
        if let Some(f) = self.answer.take().filter(|f| !carried(f)) {
            return Some(f);
        }
        if !ready {
            return None;
        }
        self.due = false;
        self.waiting = true;
        Some(match self.state {
            State::Idle => return None,
            State::Connecting => frame(self.sapi, true, SABM | POLL, &self.out[..self.out_len], false),
            State::Closing => frame(self.sapi, true, DISC | POLL, &[], false),
            State::Up => {
                let end = self.out_len.min(self.at + PART);
                let poll = if self.repeats > 0 { POLL } else { 0 };
                frame(self.sapi, true, self.vr << 5 | poll | self.vs << 1, &self.out[self.at..end], end < self.out_len)
            }
        })
    }
    /// What the phone sends when it has nothing to say.
    pub fn idle() -> [u8; FRAME] {
        frame(0, true, UI, &[], false)
    }

    /// The answer did not come in time.
    pub fn timeout(&mut self) -> Event {
        if !self.waiting {
            return Event::Nothing;
        }
        self.waiting = false;
        self.repeats += 1;
        if self.repeats > if self.state == State::Up { 23 } else { 5 } {
            return self.fail();
        }
        self.due = true;
        Event::Nothing
    }

    /// The network has everything before number `nr`. False if that cannot be.
    fn acknowledged(&mut self, nr: u8) -> bool {
        if nr == self.vs {
            return true;
        }
        let sent = self.waiting || self.repeats > 0;
        if self.out_len == 0 || !sent || nr != (self.vs + 1) & 7 {
            return false;
        }
        self.vs = nr;
        self.at += PART;
        (self.waiting, self.repeats) = (false, 0);
        self.due = self.at < self.out_len;
        if !self.due {
            self.out_len = 0;
        }
        true
    }

    pub fn receive(&mut self, f: &[u8; FRAME]) -> Event {
        let [address, control, length] = [f[0], f[1], f[2]];
        // first byte the only one of the address, no other use of the link, our service; length in one byte
        if address & 0xe1 != 1 || address >> 2 & 7 != self.sapi || length & 1 == 0 || (length >> 2) as usize > PART {
            return Event::Nothing;
        }
        let command = address & 2 != 0;
        let info = &f[3..3 + (length >> 2) as usize];
        let poll = control & POLL;
        if control & 3 == 3 {
            return self.unnumbered(command, control & !POLL, poll, info);
        }
        if self.state != State::Up {
            return Event::Nothing;
        }
        if !self.acknowledged(control >> 5) {
            return self.fail();
        }
        if control & 1 == 0 {
            if !command {
                return Event::Nothing;
            }
            let wanted = control >> 1 & 7 == self.vr;
            if wanted {
                if self.in_done {
                    (self.in_len, self.in_done) = (0, false);
                }
                let end = self.in_len + info.len();
                if end > MAX {
                    return self.fail();
                }
                self.input[self.in_len..end].copy_from_slice(info);
                self.in_len = end;
                self.vr = (self.vr + 1) & 7;
            }
            let kind = if wanted { RR } else { REJ };
            self.answer = Some(frame(self.sapi, false, self.vr << 5 | poll | kind, &[], false));
            if wanted && length & 2 == 0 {
                self.in_done = true;
                return Event::Message;
            }
            return Event::Nothing;
        }
        self.busy = control & 0xf == 5;
        if control & 0xf == REJ && self.out_len != 0 {
            (self.due, self.waiting) = (true, false);
        }
        if command && poll != 0 {
            self.answer = Some(frame(self.sapi, false, self.vr << 5 | POLL | RR, &[], false));
        }
        Event::Nothing
    }

    fn unnumbered(&mut self, command: bool, kind: u8, poll: u8, info: &[u8]) -> Event {
        match (kind, command) {
            // only the network opens the link for a short message to us
            (SABM, true) if self.sapi != 0 => {
                self.reset(State::Up);
                self.answer = Some(frame(self.sapi, false, UA | poll, &[], false));
                Event::Connected
            }
            (DISC, true) => {
                let was = self.state;
                self.reset(State::Idle);
                self.answer = Some(frame(self.sapi, false, if was == State::Idle { DM } else { UA } | poll, &[], false));
                if was == State::Idle { Event::Nothing } else { Event::Closed }
            }
            (UA, false) if self.state == State::Connecting => {
                if info != &self.out[..self.out_len] {
                    return self.fail();
                }
                self.reset(State::Up);
                Event::Connected
            }
            (UA | DM, false) if self.state == State::Closing => {
                self.reset(State::Idle);
                Event::Closed
            }
            (DM, false) if self.state != State::Idle => self.fail(),
            _ => Event::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of the network: commands have the C/R bit set.
    fn net(sapi: u8, command: bool, control: u8, info: &[u8], more: bool) -> [u8; FRAME] {
        let mut f = frame(sapi, command, control, info, more);
        f[0] ^= 2;
        f
    }
    fn up() -> Link {
        let mut l = Link::new(0);
        assert!(l.connect(&[5, 8, 1]));
        assert_eq!(l.next_frame().unwrap()[..7], [0x01, 0x3f, 0x0d, 5, 8, 1, FILL]);
        assert_eq!(l.receive(&net(0, false, UA | POLL, &[5, 8, 1], false)), Event::Connected);
        l
    }

    #[test]
    fn another_phone_wins_the_channel() {
        let mut l = Link::new(0);
        l.connect(&[5, 8, 1]);
        l.next_frame();
        assert_eq!(l.receive(&net(0, false, UA | POLL, &[5, 8, 2], false)), Event::Failed);
        assert!(l.next_frame().is_none());
    }

    #[test]
    fn long_message_goes_out_in_parts() {
        let mut l = up();
        let m: [u8; 45] = core::array::from_fn(|i| i as u8);
        assert!(l.send(&m) && !l.send(&m));
        let mut got = [0; 45];
        for (n, (len, more)) in [(20, 2), (20, 2), (5, 0)].into_iter().enumerate() {
            let f = l.next_frame().unwrap();
            assert_eq!((f[0], f[1], f[2]), (1, (n as u8) << 1, len << 2 | more | 1));
            got[n * 20..][..len as usize].copy_from_slice(&f[3..3 + len as usize]);
            assert!(l.next_frame().is_none());
            l.receive(&net(0, false, (n as u8 + 1) << 5 | RR, &[], false));
        }
        assert_eq!(got, m);
        assert!(!l.waiting() && l.next_frame().is_none() && l.send(&[1]));
    }

    #[test]
    fn repeats_a_lost_part_and_gives_up_in_the_end() {
        let mut l = up();
        l.send(&[1, 2]);
        l.next_frame();
        assert_eq!(l.timeout(), Event::Nothing);
        assert_eq!(l.next_frame().unwrap()[1], POLL);
        // asked again by the network
        l.receive(&net(0, false, REJ, &[], false));
        assert_eq!(l.next_frame().unwrap()[1], POLL);
        let failed = (0..30).position(|_| {
            let e = l.timeout();
            l.next_frame();
            e == Event::Failed
        });
        assert_eq!(failed, Some(22));
    }

    #[test]
    fn late_answer_counts_while_a_repeat_is_due() {
        let mut l = up();
        l.send(&[1, 2]);
        l.next_frame();
        l.timeout();
        l.receive(&net(0, false, 1 << 5 | RR, &[], false));
        assert!(l.is_up() && l.next_frame().is_none() && l.send(&[3]));
    }

    #[test]
    fn puts_a_message_together_once() {
        let mut l = up();
        let first = net(0, true, 0, &[7; 20], true);
        assert_eq!(l.receive(&first), Event::Nothing);
        assert_eq!(l.next_frame().unwrap()[..3], [0x03, 1 << 5 | RR, 1]);
        // our answer was lost: the part comes again
        assert_eq!(l.receive(&first), Event::Nothing);
        assert_eq!(l.next_frame().unwrap()[1], 1 << 5 | REJ);
        assert_eq!(l.receive(&net(0, true, 1 << 1 | POLL, &[8; 3], false)), Event::Message);
        assert_eq!((l.message().len(), l.message()[19], l.message()[22]), (23, 7, 8));
        assert_eq!(l.next_frame().unwrap()[1], 2 << 5 | POLL | RR);
        assert_eq!(l.receive(&net(0, true, 2 << 1, &[9], false)), Event::Message);
        assert_eq!(l.message(), [9]);
    }

    #[test]
    fn waits_while_the_network_is_busy() {
        let mut l = up();
        l.receive(&net(0, false, 5, &[], false));
        l.send(&[1]);
        assert!(l.next_frame().is_none());
        l.receive(&net(0, false, RR, &[], false));
        assert!(l.next_frame().is_some());
    }

    #[test]
    fn network_opens_and_closes_the_message_link() {
        let mut l = Link::new(3);
        assert_eq!(l.receive(&net(0, true, SABM | POLL, &[], false)), Event::Nothing);
        assert_eq!(l.receive(&net(3, true, SABM | POLL, &[], false)), Event::Connected);
        assert_eq!(l.next_frame().unwrap()[..3], [0x0f, UA | POLL, 1]);
        assert_eq!(l.receive(&net(3, true, DISC | POLL, &[], false)), Event::Closed);
        assert_eq!(l.next_frame().unwrap()[1], UA | POLL);
        assert_eq!(l.receive(&net(3, true, DISC | POLL, &[], false)), Event::Nothing);
        assert_eq!(l.next_frame().unwrap()[1], DM | POLL);
    }

    #[test]
    fn any_frame_is_survived() {
        let mut x = 1u32;
        let mut l = up();
        for _ in 0..200_000 {
            let mut f = [0; FRAME];
            for b in &mut f {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                *b = x as u8;
            }
            f[0] = f[0] & 2 | 1;
            f[2] |= 1;
            l.receive(&f);
            l.next_frame();
            if !l.is_up() {
                l = up();
            }
            l.send(&f);
        }
    }
}
