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
