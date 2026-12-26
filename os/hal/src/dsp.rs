//! What starting the modem's DSP showed, for the Tests page (docs/GSM.md).

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DspState {
    /// The board has no DSP driver.
    #[default]
    Unsupported,
    /// This build has no DSP patch in it (tools/dsp_extract.py).
    NoImage,
    /// The loudspeaker amplifier is on, so nothing was tried: whatever the DSP does must stay silent.
    SpeakerOn,
    /// The shared memory does not keep what is written to it.
    NoMemory,
    /// The boot ROM never reported.
    NoBoot,
    /// The boot ROM stopped taking the patch at `DspProbe::block`.
    Stopped,
    /// The patch is in and the DSP was let go.
    Started,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DspProbe {
    pub state: DspState,
    /// Blocks of the patch taken, and how long that took.
    pub block: u8,
    pub load_ms: u32,
    /// The first two words of shared memory when the test ended or gave up.
    pub words: [u16; 2],
    /// Parts of the patch's ROM fix table sent to the started DSP and confirmed by it.
    pub fixes: (u8, u8),
    /// Calibration tables from the phone's own NV sent to it and confirmed.
    pub tables: (u8, u8),
    /// Sound of calls, tried without one: parts of the table confirmed, commands taken.
    pub voice: (u8, u8),
    /// Switches, buffer sizes, DAC gain and ADC path of the voice codec before those commands and under them.
    pub vbc: [[u16; 4]; 2],
    /// The codec's interface with the DSP at work: its registers from +0x10; then in 100 ms the changes of
    /// the buffer half and the halves the ADC and the DAC went through, and the loudest sample of both microphone channels.
    pub interface: ([u16; 32], [u16; 5]),
    /// A tone asked of the DSP (Hz, level; 0 = none) and what it played, looped back inside the VBC: eight looks at
    /// a buffer of 20 samples.
    pub played: ([u16; 2], [[i16; 20]; 8]),
    /// The voice exchange (`Net::exchange`) before and after command 0x37.
    pub exchange: [[u16; 3]; 2],
    /// The same tried on a phone in its network: frames the DSP took and blocks it read (good, bad) before the codec opens, with the
    /// codec handed over, under the sound commands, and after all that; how far the sound got.
    pub live: [(u16, u16, u16); 4],
    pub step: u8,
    /// It took the end of the set-up from the queue.
    pub ready: bool,
    /// Frame records it took after the start, and when it took the first and the last, in ms.
    pub frames: u16,
    pub frame_ms: (u32, u32),
    /// Number for the next frame record.
    pub frame_next: u32,
    /// Level measurement: supply register of the radio, answers by state (0, 1 = good, 2, 3), channels with a level.
    pub radio_power: u32,
    pub answers: [u16; 4],
    pub measured: u16,
    /// Strongest channels (DSP channel number, level * 16) and the lowest level.
    pub strongest: [(u16, u16); 6],
    pub weakest: u16,
    /// Search for cells on the strongest channels: requests, decoded bursts, the first one, cells (channel, its data).
    pub searches: u16,
    pub bursts: u16,
    pub burst: [u16; 11],
    pub found: u16,
    pub cells: [(u16, [u16; 2]); 4],
    /// Broadcast channel of the first cell that could be read: blocks asked for and read (good, bad), System Information 1-4
    /// (all zero = not seen).
    pub blocks_asked: u16,
    pub blocks: (u16, u16),
    pub system: [[u8; 23]; 4],
    /// Its common channels: blocks asked for, bad, empty pages, pages, channel assignments, others. Only counted: the
    /// pages name other people's phones.
    pub common: [u16; 6],
    /// Then only the broadcast and one phone's paging blocks: (good, bad); that phone's block (first frame, multiframe, period).
    pub stay: (u16, u16),
    pub paging: (u8, u8, u8),
    /// Broadcast blocks of that time asked for as four kinds of record (asked, good): broadcast, main and slow signalling
    /// channel, main signalling channel in a wrong timeslot.
    pub kinds: [(u16, u16); 4],
    /// Sync bursts decoded again meanwhile (answers, good), how far the timing moved by the last one.
    pub checks: (u16, u16),
    pub drift: i16,
    /// A minute on one cell, in equal parts; `follow` = its timing was checked meanwhile.
    pub watch: [Watch; 6],
    pub follow: bool,
    /// Words 5-8 of the sync burst it began with; how often the cell was lost and looked for again, and found.
    pub first_sync: [u16; 4],
    pub again: (u8, u8),
    /// What found it: the same search, with the flag in word 5, with a new gain, a restarted DSP.
    pub ways: [u8; 4],
    /// Channel requests, when asked for.
    pub asked: Asked,
    /// Its events other than confirmations, and the first ones (kind, value).
    pub events: u16,
    pub first: [(u16, u16); 4],
    /// Its last word to us outside the event queue (id, value); 0xffff = it gave up at the value.
    pub message: (u16, u16),
    /// Memory switch and boot vector, boot mode, interrupt status.
    pub regs: [u32; 3],
}

/// Reception during one part of a long stay on a cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Watch {
    pub good: u16,
    pub bad: u16,
    /// Lowest and highest level measured (0 = none).
    pub level: (u8, u8),
    /// Sync bursts decoded again (good, bad) and the last one's place in time.
    pub sync: (u8, u8),
    pub timing: i16,
    /// Gain field in use at the end; level answers by state (1 = good, 2 and 3 = another gain needed).
    pub gain: u8,
    pub states: [u8; 4],
    /// Words 5, 6 and 8 of the last good sync burst; the meaning of 6 and 8 is not known.
    pub words: [u16; 3],
}

/// Channel requests sent to the cell, and the network's answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Asked {
    /// Sent, and how many of them the DSP took the data of.
    pub sent: u8,
    pub taken: u8,
    /// Power level of each (GSM 05.05).
    pub levels: [u8; 5],
    /// The answer: which request (from 1, 0 = none came), how many frames its number is off from ours.
    pub answered: u8,
    pub off: i8,
    /// The channel given: kind, timeslot, ARFCN (0 = hopping), timing advance; or seconds to wait instead.
    pub channel: (u8, u8, u16, u8),
    pub wait: Option<u8>,
}

/// What to do in the card's network. All but `Listen` **transmit**; the driver limits how often until the phone restarts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job<'a> {
    /// Only find a cell of the network.
    Listen,
    Register,
    /// Send one short message; needs an earlier `Register`. It is never repeated.
    Send { to: &'a str, text: &'a str },
    /// Wait a minute for a short message and take it, whoever sent it. The network then no longer has it.
    Receive,
}

/// Letters of received text the result page has room for.
pub const TEXT_SHOWN: usize = 8 * 18 + 2 * 33;

/// What a connection with the card's own network showed. Holds nothing that identifies the card or the phone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Attach {
    pub card: super::sim::SimProbe,
    /// State of the DSP, channel requests, its last message.
    pub dsp: DspProbe,
    /// Channels searched, level of the last one (dB above -110 dBm), cells read.
    pub looked: u16,
    pub weakest: u8,
    pub found: u8,
    /// The strongest cell of each network: channel, level, country, network.
    pub cells: [(u16, u8, u16, u16); 6],
    /// One of them is the card's network and lets us in.
    pub home: Option<u8>,
    pub closed: bool,
    /// On the channel the network gave: how many frequencies it uses; frames spent there.
    pub hops: u8,
    pub frames: u32,
    /// Blocks read (good, bad) and given to the DSP to send, on the main and on the slow channel.
    pub main: (u16, u16),
    pub slow: (u16, u16),
    pub sent: (u16, u16),
    /// Times the frame queue had run empty.
    pub gaps: u16,
    /// Power level and timing advance at the end.
    pub power: u8,
    pub advance: u8,
    /// The card answered the network's challenge; the cipher in use (A5/n, 0 = none).
    pub proved: bool,
    pub cipher: u8,
    pub result: AttachResult,
    /// Text of the message taken (UTF-8, rows joined), bytes of data if it is no text, and which part of how many it is.
    pub text: [[u8; 32]; 15],
    pub text_len: u16,
    pub data_len: u8,
    pub part: (u8, u8),
    /// Its sender: a name, or of a number only the last three digits.
    pub sender: [u8; 24],
    pub sender_len: u8,
    /// Kinds of the first messages from the network: link control byte, protocol, message type.
    pub heard: [(u8, u8, u8); 10],
    /// The last blocks of the main channel from and to the network, a letter each: `.` idle, `x` bad, I a message,
    /// R N J its acknowledgement, S U D M the link opens, agrees, closes, is closed; small = link for short messages.
    pub talk: [[u8; 32]; 2],
    /// The first blocks from the network, as in `talk`; the channel given: kind, slot, training sequence, frequencies it goes through,
    /// sequence number, offset, frequencies of the cell, first byte of their description.
    pub start: [u8; 20],
    pub channel: [u8; 8],
    /// Blocks read just before sending: good, bad, rounds until it was good enough.
    pub air: (u16, u16, u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AttachResult {
    /// It did not come to a connection.
    #[default]
    None,
    Registered,
    /// With the network's cause.
    Refused(u8),
    Failed,
    /// The phone is not registered, or no longer in the area it registered in.
    Unknown,
    /// Reception was too bad to start; nothing was sent.
    Weak,
    /// The card names no service centre, or the number or text cannot be sent.
    BadMessage,
    /// The service centre has the message; it went out but without an answer.
    Sent,
    Unsure,
    /// Nobody called; a message was taken; one was left with the network.
    Silence,
    Received,
    Left,
}

/// The last connection that came to nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LastFailure {
    /// How many there were.
    pub count: u16,
    /// How far it came: 1 reception too bad, 2 no channel given, 3 the channel cannot be used, 4 ended on the channel.
    pub stage: u8,
    /// Requests sent; which one was answered.
    pub requests: (u8, u8),
    /// Blocks read there: good, bad.
    pub blocks: (u16, u16),
    /// As `Attach::talk`.
    pub talk: [[u8; 32]; 2],
    /// As in `Attach`.
    pub start: [u8; 20],
    pub channel: [u8; 8],
}

/// Where the phone stands with the network while it stays in it (`Platform::gsm_on`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NetState {
    #[default]
    Off,
    /// The card or the DSP is being started.
    Starting,
    /// The card is not usable; `Net::card` says why.
    NoCard,
    /// The DSP did not start.
    Broken,
    Searching,
    /// No cell of the card's network that lets us in; it looks again from time to time.
    NoNetwork,
    Registering,
    /// Not registered yet, the next try comes later.
    Waiting,
    /// Registered.
    Home,
    /// The network does not want this card or phone (its cause); given up.
    Refused(u8),
    Leaving,
}

/// What became of the last message given to `Platform::gsm_send`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sending {
    #[default]
    None,
    Waiting,
    Sent,
    /// It may have arrived. It is not sent again.
    Unsure,
    /// With the cause of the network or the service centre.
    Refused(u8),
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Net {
    pub state: NetState,
    pub card: super::sim::SimState,
    /// PIN tries left on the card.
    pub pin_tries: u8,
    /// Country and network code, channel, level in dB above -110 dBm.
    pub network: (u16, u16),
    pub channel: u16,
    pub level: u8,
    pub sending: Sending,
    /// Since it was switched on: blocks read (good, bad); times the cell was lost and found again at once; searches.
    pub blocks: (u32, u32),
    pub lost: (u16, u16),
    /// What found it: the same search, a flag in it, a new gain, a restarted DSP.
    pub ways: [u16; 4],
    pub failed: LastFailure,
    /// The network took our leave.
    pub left: bool,
    pub searches: u16,
    /// Reports of our place (tried, accepted), calls of the network answered, messages taken.
    pub reports: (u16, u16),
    pub calls: u16,
    pub messages: u16,
    /// Times the DSP ran out of frames, the longest stay in the interrupt in ms, unused stack in bytes.
    pub gaps: u16,
    pub longest: u32,
    pub stack: u32,
    /// Seconds in the network; until the next periodic report.
    pub since: u32,
    pub next: Option<u32>,
    /// The call, or the last one.
    pub call: PhoneCall,
    /// The code sent to the network and its answers.
    pub ussd: Ussd,
    /// The sound of the call: 0 none, 6 = the codec is open, 5 = it is the DSP's, 1 and 2 = it takes its settings,
    /// 10.. = the next of its commands, 4 on, 9 refused by the DSP.
    pub voice: u8,
    /// Some seconds into the last call, for the test page: maxima of the shared buffers for sound to and from the DSP, their indices.
    pub sound: [u16; 4],
    /// What the cell says of packet data: its System Information type 13, all 0 = not heard.
    pub packet: [u8; 23],
    /// The voice exchange of the call: events of the DSP asking for it, the widest swing of the microphone and of the other side in 20 ms.
    pub exchange: [u16; 3],
    /// At the same time: four looks at the microphone, then four at what the DSP plays (20 samples of 8 kHz each).
    pub heard: [[i16; 20]; 8],
    /// The last connections, newest first.
    pub trail: [Contact; 4],
    /// The last traffic channel.
    pub traffic: Traffic,
    /// The last events of the DSP, newest first, each kind once in a row; times it stopped in a connection, and how far the sound was.
    pub events: [(u16, u16); 4],
    pub stopped: (u8, u8),
    /// The way into the packet network.
    pub data: Data,
}

/// The last try to get into the packet network, for the test page. No identity in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Data {
    pub tries: u8,
    /// How far: 1 began, 2 got a channel to send, 3 all sent, 4 a channel to receive, 5 proved itself, 6 accepted.
    pub stage: u8,
    pub attached: bool,
    /// Why it ended: 1 no channel, 2 no answer, 3 a single block given, 4 card, 5 refused with `cause`, 6 sent away,
    /// 7 ciphering wanted, 8 too many rounds. And how the last flow ended: 1 done, 2 lost, 3 failed.
    pub end: u8,
    pub last: u8,
    pub cause: u8,
    /// Requests, seconds to wait, packet channels given to others meanwhile.
    pub asked: u8,
    pub wait: Option<u8>,
    pub others: u8,
    /// Slot, timing advance, gamma, hopping; flow, turn, coding, four blocks a turn.
    pub channel: (u8, u8, u8, bool),
    pub flow: (u8, u8, u8, bool),
    /// Blocks good and bad; with our turn, with data for us, with acknowledgements for us; the last control kinds.
    pub blocks: (u16, u16),
    pub turns: u16,
    pub data: u16,
    pub acks: u16,
    pub kinds: [u8; 4],
    /// Part of the block its number means, coding, slot, of the last one received.
    pub place: (u8, u8, u8),
    /// Blocks given to the DSP; what it told of them (all, sent), those of ours; words of the last report.
    pub given: u16,
    pub told: (u16, u16),
    pub matched: u16,
    pub report: [u16; 3],
    /// Times we were asked, answered, were late.
    pub polls: u16,
    pub answers: u16,
    pub late: u8,
    /// Kinds of the last messages of the network.
    pub heard: [u8; 4],
    pub trouble: u8,
    pub stopped: bool,
    /// The last stays on a packet channel, the newest last.
    pub stays: [Stay; 4],
    /// Kinds of events the DSP sent there, with the first word of each.
    pub events: [(u16, u16); 4],
    /// Orders to receive given there: how many, slots of the last, not followed.
    pub orders: (u8, u8, u8),
    /// Leave to send given during a flow down: how often, not followed, how often asked for.
    pub grants: (u8, u8, u8),
    /// The bits of the last one after its slots.
    pub order: u64,
    /// Before the last request: the ring for sending (in, out), records queued. After it: requests, blocks good and bad,
    /// the ring, records queued.
    pub ring: (u16, u16, u16),
    /// Records queued and the DSP's message words after a stay on the packet channel and after the card's answer.
    pub halt: [(u8, u16, u16); 2],
    /// The DSP was loaded again.
    pub restarts: u8,
    pub last_ask: (u8, u16, u16, u16, u16, u16),
    pub way: Way,
    /// The latest messages after the attach: kind and, where no identity is in it, how it goes on. Zeros = none.
    pub words: [[u8; 5]; 4],
    /// The latest channel to receive given on the common channel: how the message began, the channel, the timing, and the
    /// bits from the flow on (without our name). Then the good blocks that began otherwise than the one before: which one
    /// it was and its first three bytes.
    pub down: ([u8; 10], [[u8; 4]; 12], u8),
}

/// What the connection to the internet does right now, for the page that shows it. No addresses, nothing of what is said.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Online {
    pub running: bool,
    /// `Way::step` and `Way::end`.
    pub step: u8,
    pub end: u8,
    /// Milliseconds since it began; of a finished one, how long it took.
    pub ms: u32,
    /// Slots at once that the network was told of; those we receive and send in, bit 7 = slot 0.
    pub class: u8,
    pub down: u8,
    pub up: u8,
    /// Coding of the last block with data for us, 1-4; 0 = none yet.
    pub coding: u8,
    /// Blocks heard: with data or orders for us, for others, not readable.
    pub ours: u32,
    pub others: u32,
    pub bad: u32,
    /// Bytes of packets from and to us, and since the phone started.
    pub got: u32,
    pub sent: u32,
    pub total: u32,
    /// Of the file: so far, and all of it.
    pub file: (u32, u32),
    /// The network changed our slot; times without a word for us over 2 s, the longest, the one going on, in ms.
    pub moves: u16,
    pub holes: u16,
    pub longest: u32,
    pub quiet: u32,
    /// Bytes from the network in each of the last seconds, the newest last.
    pub rate: [u16; Self::SECONDS],
    /// Connections since the phone started.
    pub count: u8,
}
impl Online {
    pub const SECONDS: usize = 40;
    pub const NONE: Self = Self {
        running: false, step: 0, end: 0, ms: 0, class: 0, down: 0, up: 0, coding: 0, ours: 0, others: 0, bad: 0, got: 0, sent: 0, total: 0, file: (0, 0),
        moves: 0, holes: 0, longest: 0, quiet: 0, rate: [0; Self::SECONDS], count: 0,
    };
}

/// How the connection to the internet went, without its addresses.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Way {
    /// How far: 1 asked for, 2 open, 3 a name found, 4 an echo came back, 5 a file came, 6 closed by us.
    pub step: u8,
    /// Why it ended: 1 regular, 2 no answer, 3 refused with `cause`, 4 closed by the network with `cause`, 5 no channel,
    /// 6 too much data, 7 too long, 8 sent away from the packet network.
    pub end: u8,
    pub cause: u8,
    /// The network told a server for names; its answer: result, an address.
    pub names: bool,
    pub name: (u8, bool),
    /// Milliseconds: to open, for the name, for the short and the long echo.
    pub ms: [u32; 4],
    /// Echo failed: kind and code.
    pub failed: (u8, u8),
    /// Bytes of IP packets sent and received, frames that agreed on settings, others not understood.
    pub sent: u32,
    pub got: u32,
    pub agreed: u8,
    /// Frames damaged, only filling the channel, of another kind.
    pub other: (u16, u16, u16),
    /// Whole frames thrown away for want of room.
    pub lost: u16,
    /// How the latest of the first kind began, and its length.
    pub odd: [([u8; 4], u16); 2],
    /// The file: status, bytes, milliseconds from asking for it to the last byte. Of these the bytes that came within a
    /// flow after its first packet, and in how many milliseconds.
    pub status: u16,
    pub file: (u32, u32),
    pub flow: (u32, u32),
    /// Blocks for us in each coding; the longest frame sent, and in how many frames of the radio.
    pub codings: [u16; 4],
    pub up: (u16, u16),
}

/// One stay on a packet channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stay {
    pub up: bool,
    /// 1 done, 2 lost, 3 failed.
    pub end: u8,
    pub frames: u16,
    pub slot: u8,
    pub flow: u8,
    /// Blocks good, bad, for us; data blocks for others and the flow of the last one.
    pub good: u16,
    pub bad: u16,
    pub ours: u16,
    pub others: u16,
    pub other: u8,
    /// Frame of the first and last block for us since the start.
    pub when: (u16, u16),
    /// ARFCN (0xffff = hopping), training sequence, gamma, timing advance.
    pub channel: (u16, u8, u8, u8),
    /// Times asked and answered.
    pub asked: u8,
    pub answered: u8,
}

/// How a call's connection and its own channel did, for the test page. Nothing of what was said.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Traffic {
    pub slot: u8,
    pub training: u8,
    pub hops: bool,
    /// Its first frequency.
    pub radio: u16,
    /// As in the network's order: 1 full rate, 0x21 enhanced.
    pub mode: u8,
    /// The algorithm, and whether the order named it.
    pub cipher: (u8, bool),
    /// Spent there; 0 = there was none.
    pub frames: u32,
    /// Answers of the DSP: kind, good, bad.
    pub kinds: [(u8, u16, u16); 5],
    /// Blocks given to it: messages, reports.
    pub sent: (u16, u16),
    /// The network answered there; we went back; the reports of the network stopped.
    pub linked: bool,
    pub back: bool,
    pub deaf: bool,
    pub power: u8,
    pub advance: u8,
    /// As `Attach::talk`.
    pub talk: [[u8; 32]; 2],
    /// Tenths of a second to the answer of the user, and to the end; 0 = never.
    pub answered: u16,
    pub lasted: u16,
    /// Orders to change the channel, the cause we refused the last with.
    pub orders: u8,
    pub refused: u8,
    /// `Connection::why`, and the cause in the network's release (0xff = none came).
    pub why: u8,
    pub release: u8,
    /// Good and bad blocks of the main and the slow channel, on both channels.
    pub blocks: [(u16, u16); 2],
    /// Protocol and type of the last messages, newest last.
    pub messages: [(u8, u8); 8],
    /// The slow channel's blocks, newest last: capital = good, small = bad; the letter is `Net::voice` at that time, A = 0.
    pub course: [u8; 24],
}

/// What became of one connection, for the test page. Names nobody.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Contact {
    /// Seconds since the start of the phone; 0 = none.
    pub at: u32,
    /// The network called.
    pub paged: bool,
    pub failed: bool,
    /// If it failed: where (`LastFailure::stage`), requests sent, which one was answered.
    pub stage: (u8, u8, u8),
    /// States the call went through, bit = `CallState`; and its cause.
    pub call: u8,
    pub cause: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CallState {
    #[default]
    None,
    /// Ours, on its way; it rings there.
    Dialling,
    Ringing,
    /// Somebody calls us.
    Incoming,
    Active,
    Ending,
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PhoneCall {
    pub state: CallState,
    pub incoming: bool,
    /// The other side, "+" and digits; empty = not told.
    pub number: [u8; 21],
    pub len: u8,
    /// Seconds of talk.
    pub seconds: u32,
    /// Why it ended (GSM 04.08, annex H: 16 = as usual, 17 = busy); 0 = there was no connection.
    pub cause: u8,
    /// Loudness, 1 = quietest.
    pub volume: u8,
    /// Heard from the loudspeaker instead of the earpiece.
    pub speaker: bool,
}
impl PhoneCall {
    pub fn number(&self) -> &str {
        core::str::from_utf8(&self.number[..self.len as usize]).unwrap_or("")
    }
    /// Whether there is one now.
    pub fn alive(&self) -> bool {
        !matches!(self.state, CallState::None | CallState::Over)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum UssdState {
    #[default]
    None,
    /// On its way, or the network works on it.
    Asking,
    /// The network shows a text and waits for an answer.
    Menu,
    /// The end, with a text if there is one.
    Done,
    /// The network said no; its error (GSM 04.80, 3.6.6), 0 = none given.
    Refused(u8),
    /// No answer in time.
    Silent,
    /// No connection, or it ended early.
    Broken,
}

/// A dialogue with the network about a code (USSD); `Platform::gsm_ussd_text` has the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ussd {
    pub state: UssdState,
    /// Changes with every new state or text.
    pub turn: u8,
}
impl Ussd {
    /// Longest text in bytes of UTF-8: 182 letters of two bytes.
    pub const TEXT: usize = 364;
    /// Longest code or answer.
    pub const ASK: usize = 80;
    pub fn alive(&self) -> bool {
        matches!(self.state, UssdState::Asking | UssdState::Menu)
    }
}

/// What the user wants of the call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Answer,
    HangUp,
    /// The tone of a key, 0-9, * or #.
    Tone(u8),
    /// Louder or quieter.
    Volume(bool),
    /// The loudspeaker, beginning at its quietest, or the earpiece.
    Speaker(bool),
}

/// A short message as it came (GSM 03.40, SMS-DELIVER).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tpdu {
    pub bytes: [u8; 176],
    pub len: u8,
}
