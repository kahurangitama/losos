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
    /// Its events other than confirmations, and the first ones (kind, value).
    pub events: u16,
    pub first: [(u16, u16); 4],
    /// Its last word to us outside the event queue (id, value); 0xffff = it gave up at the value.
    pub message: (u16, u16),
    /// Memory switch and boot vector, boot mode, interrupt status.
    pub regs: [u32; 3],
}
