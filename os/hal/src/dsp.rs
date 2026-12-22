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
    /// Its events other than confirmations, and the first ones (kind, value).
    pub events: u16,
    pub first: [(u16, u16); 4],
    /// Its last word to us outside the event queue (id, value); 0xffff = it gave up at the value.
    pub message: (u16, u16),
    /// Memory switch and boot vector, boot mode, interrupt status.
    pub regs: [u32; 3],
}
